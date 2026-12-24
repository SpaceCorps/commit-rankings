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
use rankings_rechecks::Request;
use rankings_store::Store;
use tracing::{error, info, warn};

const IDLE: std::time::Duration = std::time::Duration::from_secs(300);
/// The wait after a failure, so a spent budget or an outage isn't hammered.
const BACK_OFF: std::time::Duration = std::time::Duration::from_secs(120);
const RETRY_AFTER: SignedDuration = SignedDuration::from_hours(6);

/// A developer can have a judgement on request this often.
const REQUEST_EVERY: SignedDuration = SignedDuration::from_hours(24 * 30);
/// How long a queue is worked through before requests are looked up again.
const REQUEUE_AFTER: SignedDuration = SignedDuration::from_mins(10);

pub struct Judge {
    pub store: Arc<Store>,
    pub github: Client,
    pub llm: Llm,
    pub max_age: SignedDuration,
    /// How certain, from 0 to 100, a pattern must be to be taken out.
    pub threshold: u8,
    /// The repository whose issues are re-check requests.
    pub requests: Option<String>,
}

/// One developer waiting to be judged.
#[derive(Debug, PartialEq)]
pub struct Waiting {
    pub login: String,
    /// The developer asked for it, so they are judged first and on more.
    pub requested: bool,
}

impl Judge {
    pub async fn run(self) {
        let mut failed: HashMap<String, Timestamp> = HashMap::new();
        loop {
            let now = Timestamp::now();
            failed.retain(|_, at| now.duration_since(*at) < RETRY_AFTER);
            let requests = match &self.requests {
                Some(repository) => rankings_rechecks::open(&self.github, repository)
                    .await
                    .unwrap_or_else(|error| {
                        warn!("could not read re-check requests: {error:#}");
                        Vec::new()
                    }),
                None => Vec::new(),
            };
            let queue: Vec<Waiting> = self
                .queue(now, &requests)
                .into_iter()
                .filter(|w| !failed.contains_key(&w.login))
                .collect();
            if queue.is_empty() {
                tokio::time::sleep(IDLE).await;
                continue;
            }
            info!("{} developers to judge", queue.len());
            for waiting in queue {
                if Timestamp::now().duration_since(now) >= REQUEUE_AFTER {
                    break;
                }
                if let Err(error) = self.one(&waiting).await {
                    error!("could not judge {}: {error:#}", waiting.login);
                    failed.insert(waiting.login, Timestamp::now());
                    tokio::time::sleep(BACK_OFF).await;
                }
            }
        }
    }

    /// Judges one developer and saves the verdict.
    pub async fn one(&self, waiting: &Waiting) -> Result<()> {
        let now = Timestamp::now();
        let login = waiting.login.as_str();
        let evidence =
            rankings_evidence::sample(&self.github, login, now, waiting.requested).await?;
        let mut verdict =
            rankings_judge::judge(&self.llm, login, &evidence, self.threshold, now).await?;
        verdict.requested_at = if waiting.requested {
            Some(now)
        } else {
            self.store.verdict(login).and_then(|v| v.requested_at)
        };
        info!(
            "judged {login}: {:.0}% automated, {} features",
            verdict.automated_share * 100.0,
            verdict.features
        );
        self.store.put_verdict(verdict)
    }

    /// Listed developers who asked for a new judgement, and then those without
    /// a current verdict, most commits first. Only listed developers are ever
    /// judged, so a request can't spend money on an arbitrary account.
    pub fn queue(&self, now: Timestamp, requests: &[Request]) -> Vec<Waiting> {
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
        let mut queue: Vec<(bool, u64, String)> = commits
            .into_iter()
            .filter_map(|(login, commits)| {
                let verdict = self.store.verdict(&login);
                let requested = requests.iter().any(|r| {
                    r.login.eq_ignore_ascii_case(&login)
                        && verdict.as_ref().is_none_or(|v| {
                            r.asked_at > v.judged_at
                                && v.requested_at
                                    .is_none_or(|at| now.duration_since(at) >= REQUEST_EVERY)
                        })
                });
                let due = verdict.is_none_or(|v| now.duration_since(v.judged_at) >= self.max_age);
                (requested || due).then_some((requested, commits, login))
            })
            .collect();
        queue.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        queue
            .into_iter()
            .map(|(requested, _, login)| Waiting { login, requested })
            .collect()
    }
}
