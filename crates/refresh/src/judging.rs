//! Judges every listed developer, the busiest first, and again once the
//! verdict is old.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use jiff::{SignedDuration, Timestamp};
use rankings_graphql::Client;
use rankings_llm::Llm;
use rankings_locations as locations;
use rankings_ranking::{LISTED, Metric};
use rankings_store::Store;
use tracing::{error, info};

const IDLE: std::time::Duration = std::time::Duration::from_secs(300);
/// The wait after a failure, so a spent budget or an outage isn't hammered.
const BACK_OFF: std::time::Duration = std::time::Duration::from_secs(120);
const RETRY_AFTER: SignedDuration = SignedDuration::from_hours(6);

pub struct Judge {
    pub store: Arc<Store>,
    pub github: Client,
    pub llm: Llm,
    pub max_age: SignedDuration,
}

impl Judge {
    pub async fn run(self) {
        let mut failed: HashMap<String, Timestamp> = HashMap::new();
        loop {
            let now = Timestamp::now();
            failed.retain(|_, at| now.duration_since(*at) < RETRY_AFTER);
            let queue: Vec<String> = self
                .queue(now)
                .into_iter()
                .filter(|login| !failed.contains_key(login))
                .collect();
            if queue.is_empty() {
                tokio::time::sleep(IDLE).await;
                continue;
            }
            info!("{} developers to judge", queue.len());
            // The queue is rebuilt now and then, to pick up new locations.
            for login in queue.into_iter().take(100) {
                if let Err(error) = self.one(&login).await {
                    error!("could not judge {login}: {error:#}");
                    failed.insert(login, Timestamp::now());
                    tokio::time::sleep(BACK_OFF).await;
                }
            }
        }
    }

    /// Judges one developer and saves the verdict.
    pub async fn one(&self, login: &str) -> Result<()> {
        let now = Timestamp::now();
        let evidence = rankings_evidence::sample(&self.github, login, now).await?;
        let verdict = rankings_judge::judge(&self.llm, login, &evidence, now).await?;
        info!(
            "judged {login}: {:.0}% automated, {} features",
            verdict.automated_share * 100.0,
            verdict.features
        );
        self.store.put_verdict(verdict)
    }

    /// Listed developers without a current verdict, most commits first.
    pub fn queue(&self, now: Timestamp) -> Vec<String> {
        let mut commits: HashMap<String, u64> = HashMap::new();
        for location in locations::all() {
            let Some(board) = self.store.board(&location.slug) else {
                continue;
            };
            let mut listed = HashSet::new();
            for metric in Metric::ALL {
                for row in board.ranked(metric).take(LISTED) {
                    if listed.insert(&row.user.login) {
                        commits.insert(row.user.login.clone(), row.user.commits);
                    }
                }
            }
        }
        let mut queue: Vec<(String, u64)> = commits
            .into_iter()
            .filter(|(login, _)| {
                self.store
                    .verdict(login)
                    .is_none_or(|v| now.duration_since(v.judged_at) >= self.max_age)
            })
            .collect();
        queue.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        queue.into_iter().map(|(login, _)| login).collect()
    }
}
