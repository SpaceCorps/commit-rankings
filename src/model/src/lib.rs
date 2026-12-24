//! The collected data, as it moves between crates and is stored on disk.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: String,
    pub followers: u64,
    pub organizations: Vec<String>,
    /// Commits to public repositories over the last year.
    pub commits: u64,
    /// Everything on the contribution calendar, private included.
    pub all_contributions: u64,
    /// The private part of `all_contributions`, for users who show it.
    pub private_contributions: u64,
}

/// One location's collected data, as stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub generated: Timestamp,
    /// The search the data came from. A changed query makes it out of date.
    pub query: String,
    pub consider: usize,
    /// Everyone GitHub matches to the location, collected or not.
    pub total_users: u64,
    /// Followers of the least-followed user that was collected.
    pub min_followers: u64,
    pub users: Vec<User>,
    /// Users GitHub returned no counts for, even one month at a time.
    pub unavailable: Vec<String>,
}

/// What the model made of one developer's last year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub login: String,
    pub judged_at: Timestamp,
    pub model: String,
    /// Share of the developer's public commits taken out as automated, from 0
    /// to 1: the sum of the applied patterns.
    pub automated_share: f64,
    /// Every pattern of automation found, applied or not.
    pub patterns: Vec<Pattern>,
    /// When the developer last asked for a new judgement and got it.
    #[serde(default)]
    pub requested_at: Option<Timestamp>,
    /// Features shipped, estimated from merged pull requests and direct commits.
    pub features: u64,
    /// How many commits and pull requests the estimate was made from.
    pub sampled_commits: u64,
    pub sampled_pull_requests: u64,
}

impl Verdict {
    /// The commits left after taking out the automated share.
    pub fn real_commits(&self, commits: u64) -> u64 {
        (commits as f64 * (1.0 - self.automated_share.clamp(0.0, 1.0))).round() as u64
    }
}

/// The ways a commit can turn out to be automated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternKind {
    ScheduledJob,
    Bot,
    DataDump,
    // Models sometimes swap the two words.
    #[serde(alias = "mirrored_or_generated")]
    GeneratedOrMirrored,
    StreakFilling,
    ScriptedRepeat,
}

/// Automated commits of one kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub kind: PatternKind,
    /// How sure the model is, from 0 to 100.
    pub certainty: u8,
    /// Share of all the developer's commits, from 0 to 1.
    pub share: f64,
    /// Whether it was certain enough to be taken out.
    pub applied: bool,
}

/// A sample of one developer's public work over the last year.
#[derive(Debug, Clone, Default)]
pub struct Evidence {
    pub repositories: Vec<Repository>,
    /// All merged public pull requests, of which `pull_requests` is a sample.
    pub merged_pull_requests: u64,
    pub pull_requests: Vec<PullRequest>,
}

#[derive(Debug, Clone, Default)]
pub struct Repository {
    pub name: String,
    /// The developer's commits here over the year, as GitHub counts them.
    pub commits: u64,
    pub sample: Vec<Commit>,
}

#[derive(Debug, Clone)]
pub struct Commit {
    pub headline: String,
    pub files: u64,
    pub lines: u64,
}

#[derive(Debug, Clone)]
pub struct PullRequest {
    pub repository: String,
    pub title: String,
}
