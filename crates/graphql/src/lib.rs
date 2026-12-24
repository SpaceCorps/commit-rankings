//! A small client for GitHub's GraphQL API that knows how GitHub fails:
//! rate limits are waited out and server errors are retried.

use std::time::Duration;

use anyhow::{Result, anyhow};
use jiff::Timestamp;
use reqwest::{StatusCode, header::HeaderMap};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tracing::info;

const ENDPOINT: &str = "https://api.github.com/graphql";

pub struct Client {
    http: reqwest::Client,
    url: String,
    token: String,
    retry_delay: Duration,
}

impl Client {
    pub fn new(token: String) -> Result<Self> {
        Self::with_url(token, ENDPOINT.into(), Duration::from_secs(10))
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

    /// Runs a query and returns its `data`, trying at most `attempts` times.
    pub async fn query<T: DeserializeOwned>(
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
}
