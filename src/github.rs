//! Collects users and their contribution counts from GitHub's GraphQL API.
//!
//! GitHub can't sort a user search by contributions, so a location's
//! most-followed users are listed first and their counts loaded after. Heavy
//! users can exceed GitHub's query time limit. Those are retried in smaller and
//! smaller pieces rather than skipped, because they belong at the top.

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use jiff::{Span, Timestamp, tz::TimeZone};
use reqwest::{StatusCode, header::HeaderMap};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tracing::{info, warn};

use crate::ranking::{Snapshot, User};

const SEARCH_PAGE: usize = 100;
/// GitHub returns at most this many results for one search.
const SEARCH_WINDOW: usize = 1000;
/// Users whose counts are loaded in one query. GitHub times out on more.
const BATCH: usize = 5;
const ATTEMPTS: u32 = 4;
/// A location losing more users than this points at GitHub, not at the users.
const MAX_UNAVAILABLE: usize = 20;

/// People who asked not to be listed, as the SHA-256 of
/// `committers.top-<lowercase login>`. The first was carried over from
/// committers.top, whose format this keeps.
const OPTED_OUT: &[&str] = &["9984dd7c5d6b3be97694607b3532b8e0b561c35dafb2fef28e7e815e57a0466a"];

fn opted_out(login: &str) -> bool {
    let digest = Sha256::digest(format!("committers.top-{}", login.to_lowercase()));
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    OPTED_OUT.contains(&hex.as_str())
}

pub struct Client {
    http: reqwest::Client,
    url: String,
    token: String,
    retry_delay: Duration,
}

#[derive(Debug, Clone, Deserialize)]
struct Candidate {
    login: String,
    followers: Total,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Total {
    total_count: u64,
}

#[derive(Deserialize)]
struct SearchData {
    search: Search,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    user_count: u64,
    page_info: PageInfo,
    /// Organizations come back as empty objects.
    nodes: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    login: String,
    name: Option<String>,
    avatar_url: String,
    followers: Total,
    organizations: Nodes,
}

#[derive(Deserialize)]
struct Nodes {
    nodes: Vec<Option<OrgNode>>,
}

#[derive(Deserialize)]
struct OrgNode {
    login: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Counts {
    total_commit_contributions: u64,
    restricted_contributions_count: u64,
    contribution_calendar: Calendar,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Calendar {
    total_contributions: u64,
}

const PROFILE: &str = "login name avatarUrl followers { totalCount } \
                       organizations(first: 100) { nodes { login } }";
const COUNTS: &str = "totalCommitContributions restrictedContributionsCount \
                      contributionCalendar { totalContributions }";

/// What loading one user came to.
enum Loaded {
    User(Box<User>),
    /// The account was deleted or renamed since the search.
    Gone,
}

impl Client {
    pub fn new(token: String) -> Result<Self> {
        Self::with_url(
            token,
            "https://api.github.com/graphql".into(),
            Duration::from_secs(10),
        )
    }

    /// A client for another endpoint, for tests.
    pub fn with_url(token: String, url: String, retry_delay: Duration) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("github-rankings")
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            http,
            url,
            token,
            retry_delay,
        })
    }

    /// Collects the `consider` most-followed users that match `query`.
    pub async fn collect(&self, query: &str, consider: usize) -> Result<Snapshot> {
        let (candidates, total_users) = self.candidates(query, consider).await?;
        if candidates.is_empty() {
            // Keep the data from the last run rather than publish an empty page.
            bail!("GitHub matched no users to {query:?}");
        }
        let min_followers = candidates
            .iter()
            .map(|c| c.followers.total_count)
            .min()
            .unwrap_or(0);
        let logins: Vec<String> = candidates
            .into_iter()
            .map(|c| c.login)
            .filter(|login| !opted_out(login))
            .collect();

        let mut users = Vec::with_capacity(logins.len());
        let mut unavailable = Vec::new();
        for batch in logins.chunks(BATCH) {
            match self.batch(batch).await {
                Ok(loaded) => users.extend(loaded),
                Err(error) => {
                    warn!("loading {} one at a time: {error:#}", batch.join(", "));
                    for login in batch {
                        match self.single(login).await {
                            Ok(Loaded::User(user)) => users.push(*user),
                            Ok(Loaded::Gone) => {}
                            Err(error) => {
                                warn!("no counts for {login}: {error:#}");
                                unavailable.push(login.clone());
                                if unavailable.len() > MAX_UNAVAILABLE {
                                    bail!("GitHub returned no counts for too many users");
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(Snapshot {
            generated: Timestamp::now(),
            query: query.into(),
            consider,
            total_users,
            min_followers,
            users,
            unavailable,
        })
    }

    /// Lists the most-followed matches. A search stops at 1,000 results, so
    /// further ones search again from the follower count the last one reached.
    async fn candidates(&self, query: &str, consider: usize) -> Result<(Vec<Candidate>, u64)> {
        let mut found: Vec<Candidate> = Vec::new();
        let mut seen = HashSet::new();
        let mut total = None;
        let mut limit = String::new();
        loop {
            let q = format!("{query}{limit} sort:followers-desc");
            let before = found.len();
            let mut cursor: Option<String> = None;
            let mut consumed = 0;
            let done = loop {
                let search = self.search(&q, cursor.as_deref()).await?;
                total.get_or_insert(search.user_count);
                consumed += search.nodes.len();
                for node in search.nodes {
                    let Ok(candidate) = serde_json::from_value::<Candidate>(node) else {
                        continue;
                    };
                    if seen.insert(candidate.login.clone()) {
                        found.push(candidate);
                    }
                }
                if found.len() >= consider {
                    break true;
                }
                if !search.page_info.has_next_page {
                    break consumed < SEARCH_WINDOW;
                }
                cursor = search.page_info.end_cursor;
            };
            if done {
                break;
            }
            let Some(last) = found.last() else { break };
            let followers = last.followers.total_count;
            // Include the last count again, as others may share it. When that
            // finds nobody new, everyone reachable at that count has been seen.
            limit = if found.len() > before {
                format!(" followers:<={followers}")
            } else if followers > 0 {
                format!(" followers:<{followers}")
            } else {
                break;
            };
        }
        found.truncate(consider);
        Ok((found, total.unwrap_or(0)))
    }

    async fn search(&self, q: &str, after: Option<&str>) -> Result<Search> {
        let query = "query($q: String!, $first: Int!, $after: String) {
            search(type: USER, query: $q, first: $first, after: $after) {
                userCount
                pageInfo { hasNextPage endCursor }
                nodes { ... on User { login followers { totalCount } } }
            }
        }";
        let data: SearchData = self
            .query(
                query,
                json!({ "q": q, "first": SEARCH_PAGE, "after": after }),
                ATTEMPTS,
            )
            .await
            .with_context(|| format!("searching {q:?}"))?;
        Ok(data.search)
    }

    /// Loads several users in one query, without retrying: when it fails, the
    /// caller loads them one at a time.
    async fn batch(&self, logins: &[String]) -> Result<Vec<User>> {
        let fields: String = logins
            .iter()
            .enumerate()
            .map(|(i, login)| {
                let login = Value::from(login.as_str());
                format!(
                    "u{i}: user(login: {login}) {{ {PROFILE} \
                     contributionsCollection {{ {COUNTS} }} }}\n"
                )
            })
            .collect();
        let mut data: Value = self
            .query(&format!("query {{ {fields} }}"), Value::Null, 1)
            .await?;
        let mut users = Vec::with_capacity(logins.len());
        for i in 0..logins.len() {
            let mut node = data[format!("u{i}")].take();
            if node.is_null() {
                continue; // deleted or renamed since the search
            }
            let counts: Counts = serde_json::from_value(node["contributionsCollection"].take())?;
            users.push(user(serde_json::from_value(node)?, counts));
        }
        Ok(users)
    }

    /// Loads one user. When a whole year is too much for GitHub, it's added up
    /// from single months.
    async fn single(&self, login: &str) -> Result<Loaded> {
        let profile: Value = self
            .query(
                &format!("query($login: String!) {{ user(login: $login) {{ {PROFILE} }} }}"),
                json!({ "login": login }),
                ATTEMPTS,
            )
            .await?;
        if profile["user"].is_null() {
            return Ok(Loaded::Gone);
        }
        let profile: Profile = serde_json::from_value(profile["user"].clone())?;
        let counts = match self.counts(login, None, 2).await {
            Ok(counts) => counts,
            Err(error) => {
                info!("adding up {login} month by month: {error:#}");
                let mut sum = Counts::default();
                for month in last_twelve_months(Timestamp::now())? {
                    let part = self.counts(login, Some(month), ATTEMPTS).await?;
                    sum.total_commit_contributions += part.total_commit_contributions;
                    sum.restricted_contributions_count += part.restricted_contributions_count;
                    sum.contribution_calendar.total_contributions +=
                        part.contribution_calendar.total_contributions;
                }
                sum
            }
        };
        Ok(Loaded::User(Box::new(user(profile, counts))))
    }

    async fn counts(
        &self,
        login: &str,
        range: Option<(Timestamp, Timestamp)>,
        attempts: u32,
    ) -> Result<Counts> {
        let query = format!(
            "query($login: String!, $from: DateTime, $to: DateTime) {{
                user(login: $login) {{
                    contributionsCollection(from: $from, to: $to) {{ {COUNTS} }}
                }}
            }}"
        );
        let (from, to) = range.unzip();
        let mut data: Value = self
            .query(
                &query,
                json!({ "login": login, "from": from, "to": to }),
                attempts,
            )
            .await?;
        Ok(serde_json::from_value(
            data["user"]["contributionsCollection"].take(),
        )?)
    }

    async fn query<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: Value,
        attempts: u32,
    ) -> Result<T> {
        let body = json!({ "query": query, "variables": variables });
        let mut failures = 0;
        loop {
            match self.request(&body).await {
                Ok(data) => return Ok(serde_json::from_value(data)?),
                Err(Failure::Fatal(error)) => return Err(error),
                // Waiting out a rate limit isn't a failed attempt.
                Err(Failure::RateLimited(wait)) => {
                    info!("rate limited, waiting {}s", wait.as_secs());
                    tokio::time::sleep(wait).await;
                }
                Err(Failure::Retry(error)) => {
                    failures += 1;
                    if failures >= attempts {
                        return Err(error);
                    }
                    tokio::time::sleep(self.retry_delay).await;
                }
            }
        }
    }

    async fn request(&self, body: &Value) -> Result<Value, Failure> {
        let response = self
            .http
            .post(&self.url)
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .map_err(|e| Failure::Retry(e.into()))?;
        let status = response.status();
        let headers = response.headers().clone();
        if status == StatusCode::UNAUTHORIZED {
            return Err(Failure::Fatal(anyhow!("GitHub rejected the token")));
        }
        if status.is_server_error() {
            return Err(Failure::Retry(anyhow!("GitHub answered {status}")));
        }
        let text = response
            .text()
            .await
            .map_err(|e| Failure::Retry(e.into()))?;
        let reply: Value = serde_json::from_str(&text).unwrap_or_default();
        let errors = reply["errors"].as_array().cloned().unwrap_or_default();
        let limited = status == StatusCode::TOO_MANY_REQUESTS
            || (status == StatusCode::FORBIDDEN
                && (headers.contains_key("retry-after")
                    || header(&headers, "x-ratelimit-remaining") == Some(0)
                    || text.contains("rate limit")))
            || errors.iter().any(|e| e["type"] == "RATE_LIMITED");
        if limited {
            return Err(Failure::RateLimited(rate_limit_wait(
                &headers,
                Timestamp::now(),
            )));
        }
        if !status.is_success() {
            return Err(Failure::Fatal(anyhow!(
                "GitHub answered {status}: {text:.300}"
            )));
        }
        // A user that no longer exists comes back as null beside this error.
        if let Some(error) = errors.iter().find(|e| e["type"] != "NOT_FOUND") {
            return Err(Failure::Retry(anyhow!("GitHub reported {error}")));
        }
        match reply {
            Value::Object(mut reply) if reply.get("data").is_some_and(Value::is_object) => {
                Ok(reply.remove("data").unwrap_or_default())
            }
            _ => Err(Failure::Retry(anyhow!("no data in {text:.300}"))),
        }
    }
}

enum Failure {
    Retry(anyhow::Error),
    RateLimited(Duration),
    Fatal(anyhow::Error),
}

fn header(headers: &HeaderMap, name: &str) -> Option<i64> {
    headers.get(name)?.to_str().ok()?.parse().ok()
}

/// How long GitHub asks to wait: `Retry-After`, else until the limit resets,
/// else a minute.
/// <https://docs.github.com/en/graphql/overview/rate-limits-and-query-limits-for-the-graphql-api>
fn rate_limit_wait(headers: &HeaderMap, now: Timestamp) -> Duration {
    let seconds = if let Some(seconds) = header(headers, "retry-after") {
        seconds
    } else if header(headers, "x-ratelimit-remaining") == Some(0) {
        header(headers, "x-ratelimit-reset").map_or(60, |reset| reset - now.as_second() + 1)
    } else {
        60
    };
    Duration::from_secs(seconds.clamp(1, 3700) as u64)
}

/// The year up to `now` as twelve ranges of whole UTC days. GitHub counts
/// contributions by day, so a day split between two ranges would count twice.
fn last_twelve_months(now: Timestamp) -> Result<Vec<(Timestamp, Timestamp)>> {
    let today = now.to_zoned_datetime(TimeZone::UTC).date();
    (0..12)
        .rev()
        .map(|back| {
            let from = today
                .checked_sub(Span::new().months(back + 1))?
                .to_zoned_datetime(TimeZone::UTC)?
                .timestamp();
            let to = if back == 0 {
                now
            } else {
                today
                    .checked_sub(Span::new().months(back))?
                    .to_zoned_datetime(TimeZone::UTC)?
                    .timestamp()
                    .checked_sub(Span::new().seconds(1))?
            };
            Ok((from, to))
        })
        .collect()
}

fn user(profile: Profile, counts: Counts) -> User {
    User {
        login: profile.login,
        name: profile.name.filter(|n| !n.trim().is_empty()),
        avatar_url: profile.avatar_url,
        followers: profile.followers.total_count,
        organizations: profile
            .organizations
            .nodes
            .into_iter()
            .flatten()
            .map(|o| o.login)
            .collect(),
        commits: counts.total_commit_contributions,
        all_contributions: counts.contribution_calendar.total_contributions,
        private_contributions: counts.restricted_contributions_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_as_github_asks() {
        let now = Timestamp::from_second(1_000).unwrap();
        let wait = |pairs: &[(&'static str, &str)]| {
            let headers = pairs
                .iter()
                .map(|(k, v)| (k.parse().unwrap(), v.parse().unwrap()))
                .collect();
            rate_limit_wait(&headers, now).as_secs()
        };
        assert_eq!(wait(&[("retry-after", "30")]), 30);
        assert_eq!(
            wait(&[
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", "1100")
            ]),
            101
        );
        assert_eq!(wait(&[]), 60);
    }

    #[test]
    fn months_cover_the_year_without_overlap() {
        let now: Timestamp = "2026-03-31T12:00:00Z".parse().unwrap();
        let months = last_twelve_months(now).unwrap();
        assert_eq!(months.len(), 12);
        assert_eq!(months[0].0, "2025-03-31T00:00:00Z".parse().unwrap());
        assert_eq!(months[11].1, now);
        for pair in months.windows(2) {
            assert!(pair[0].0 < pair[0].1);
            assert_eq!(pair[1].0.as_second() - pair[0].1.as_second(), 1);
            assert_eq!(pair[1].0.as_second() % 86_400, 0);
        }
    }
}
