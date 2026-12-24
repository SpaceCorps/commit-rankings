//! Talks to a LiteLLM proxy, or anything else that speaks the OpenAI chat
//! completions API.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// Models that think count it here too, so this must leave room for the answer.
const MAX_TOKENS: u32 = 12_000;
/// Labelling needs little thought, and more of it runs into the proxy's time limit.
const EFFORT: &str = "low";

pub struct Llm {
    http: reqwest::Client,
    url: String,
    key: String,
    pub model: String,
}

impl Llm {
    pub fn new(base_url: &str, key: String, model: String) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("github-rankings")
            .timeout(Duration::from_secs(120))
            .build()?;
        Ok(Self {
            http,
            url: format!("{}/v1/chat/completions", base_url.trim_end_matches('/')),
            key,
            model,
        })
    }

    /// The model's reply to one system and one user message.
    pub async fn complete(&self, system: &str, user: &str) -> Result<String> {
        let response = self
            .http
            .post(&self.url)
            .bearer_auth(&self.key)
            .json(&json!({
                "model": self.model,
                "max_tokens": MAX_TOKENS,
                "reasoning_effort": EFFORT,
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": user },
                ],
            }))
            .send()
            .await
            .context("calling the model proxy")?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            bail!("the model proxy answered {status}: {text:.300}");
        }
        let reply: Value = serde_json::from_str(&text)?;
        let choice = &reply["choices"][0];
        if choice["finish_reason"] == "length" {
            bail!("the model's answer was cut off");
        }
        choice["message"]["content"]
            .as_str()
            .map(str::to_string)
            .context("the model sent no text")
    }
}
