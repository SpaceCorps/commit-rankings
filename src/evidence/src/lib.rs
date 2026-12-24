//! Samples what a developer did over the last year: commits in the repositories
//! they committed to most, spread across the year, and merged pull requests.
//! Only public repositories are read, whatever the token can see.

use anyhow::{Context, Result};
use jiff::{SignedDuration, Timestamp};
use rankings_graphql::Client;
use rankings_model::{Commit, Evidence, PullRequest, Repository};
use serde_json::{Value, json};
use tracing::warn;

/// Repositories sampled, by the developer's commit count.
const REPOSITORIES: usize = 8;
/// The year is sampled in this many equal parts.
const PERIODS: i64 = 4;
/// Commits read from each part of the year, and twice that on request.
const COMMITS_PER_PERIOD: usize = 20;
const PULL_REQUESTS: usize = 100;
const ATTEMPTS: u32 = 3;

pub async fn sample(
    client: &Client,
    login: &str,
    now: Timestamp,
    thorough: bool,
) -> Result<Evidence> {
    let per_period = COMMITS_PER_PERIOD * if thorough { 2 } else { 1 };
    let year_ago = now.checked_sub(SignedDuration::from_hours(24 * 365))?;
    let data: Value = client
        .query(
            "query($login: String!, $prs: String!) {
                user(login: $login) {
                    id
                    contributionsCollection {
                        commitContributionsByRepository(maxRepositories: 100) {
                            repository { nameWithOwner isPrivate }
                            contributions { totalCount }
                        }
                    }
                }
                search(type: ISSUE, query: $prs, first: 100) {
                    issueCount
                    nodes { ... on PullRequest { title repository { nameWithOwner isPrivate } } }
                }
            }",
            json!({
                "login": login,
                "prs": format!(
                    "is:pr is:merged is:public author:{login} merged:>={}",
                    year_ago.strftime("%Y-%m-%d")
                ),
            }),
            ATTEMPTS,
        )
        .await
        .with_context(|| format!("listing {login}'s work"))?;

    let user = &data["user"];
    let id = user["id"].as_str().context("no such user")?;
    let mut repositories: Vec<(String, u64)> =
        user["contributionsCollection"]["commitContributionsByRepository"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["repository"]["isPrivate"] == false)
            .filter_map(|r| {
                Some((
                    r["repository"]["nameWithOwner"].as_str()?.to_string(),
                    r["contributions"]["totalCount"].as_u64()?,
                ))
            })
            .collect();
    repositories.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    repositories.truncate(REPOSITORIES);

    let mut sampled = Vec::with_capacity(repositories.len());
    for (name, commits) in repositories {
        let sample = match history(client, &name, id, year_ago, now, per_period).await {
            Ok(sample) => sample,
            // One huge repository shouldn't cost the developer their verdict.
            Err(error) => {
                warn!("no commits from {name} for {login}: {error:#}");
                Vec::new()
            }
        };
        sampled.push(Repository {
            name,
            commits,
            sample,
        });
    }

    let pull_requests = data["search"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["repository"]["isPrivate"] == false)
        .filter_map(|n| {
            Some(PullRequest {
                repository: n["repository"]["nameWithOwner"].as_str()?.to_string(),
                title: n["title"].as_str()?.to_string(),
            })
        })
        .take(PULL_REQUESTS)
        .collect();

    Ok(Evidence {
        repositories: sampled,
        merged_pull_requests: data["search"]["issueCount"].as_u64().unwrap_or(0),
        pull_requests,
    })
}

async fn history(
    client: &Client,
    repository: &str,
    author: &str,
    from: Timestamp,
    to: Timestamp,
    per_period: usize,
) -> Result<Vec<Commit>> {
    let (owner, name) = repository.split_once('/').context("a repository name")?;
    let step = to.duration_since(from) / PERIODS as i32;
    let periods: String = (0..PERIODS)
        .map(|i| {
            let since = from + step * i as i32;
            let until = since + step;
            format!(
                "p{i}: history(first: {per_period}, author: {{id: $author}}, \
                 since: \"{since}\", until: \"{until}\") \
                 {{ nodes {{ messageHeadline additions deletions changedFilesIfAvailable }} }}\n"
            )
        })
        .collect();
    let data: Value = client
        .query(
            &format!(
                "query($owner: String!, $name: String!, $author: ID!) {{
                    repository(owner: $owner, name: $name) {{
                        defaultBranchRef {{ target {{ ... on Commit {{ {periods} }} }} }}
                    }}
                }}"
            ),
            json!({ "owner": owner, "name": name, "author": author }),
            ATTEMPTS,
        )
        .await?;
    let target = &data["repository"]["defaultBranchRef"]["target"];
    Ok((0..PERIODS)
        .filter_map(|i| target[format!("p{i}")]["nodes"].as_array())
        .flatten()
        .filter_map(|c| {
            Some(Commit {
                headline: c["messageHeadline"].as_str()?.to_string(),
                files: c["changedFilesIfAvailable"].as_u64().unwrap_or(0),
                lines: c["additions"].as_u64().unwrap_or(0) + c["deletions"].as_u64().unwrap_or(0),
            })
        })
        .collect())
}
