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
