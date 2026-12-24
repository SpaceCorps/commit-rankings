//! Developers ask for a new judgement by opening an issue whose title starts
//! with "Recheck". The issue's author is the only account it can ask for.

use anyhow::Result;
use jiff::Timestamp;
use rankings_graphql::Client;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub login: String,
    pub asked_at: Timestamp,
}

/// The newest open requests in `repository`, written as `owner/name`.
pub async fn open(client: &Client, repository: &str) -> Result<Vec<Request>> {
    let data: Value = client
        .query(
            "query($q: String!) {
                search(type: ISSUE, query: $q, first: 100) {
                    nodes { ... on Issue { title createdAt author { login } } }
                }
            }",
            json!({ "q": format!(
                "repo:{repository} is:issue is:open in:title Recheck sort:created-desc"
            ) }),
            3,
        )
        .await?;
    Ok(data["search"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(request)
        .collect())
}

fn request(issue: &Value) -> Option<Request> {
    let title = issue["title"].as_str()?.trim_start().to_lowercase();
    title.starts_with("recheck").then_some(())?;
    Some(Request {
        login: issue["author"]["login"].as_str()?.to_string(),
        asked_at: issue["createdAt"].as_str()?.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_author_is_asked_for() {
        let issue = json!({ "title": "Recheck: @someone-else",
            "createdAt": "2026-12-01T10:00:00Z", "author": { "login": "me" } });
        assert_eq!(request(&issue).unwrap().login, "me");
        let other = json!({ "title": "Fix the recheck button",
            "createdAt": "2026-12-01T10:00:00Z", "author": { "login": "me" } });
        assert_eq!(request(&other), None);
    }
}
