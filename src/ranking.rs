//! Turns collected users into rankings.
//!
//! Counts are ranked exactly as GitHub reports them. There is no upper limit
//! and no judgement about how a commit was made, so nobody is dropped for
//! having too many.

use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// How many users a page lists. Badges rank everyone who was collected.
pub const LISTED: usize = 256;
const LISTED_ORGS: usize = 10;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    Commits,
    Public,
    All,
}

impl Metric {
    pub const ALL: [Metric; 3] = [Metric::Commits, Metric::Public, Metric::All];

    pub fn key(self) -> &'static str {
        match self {
            Metric::Commits => "commits",
            Metric::Public => "public",
            Metric::All => "all",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Metric::Commits => "Commits",
            Metric::Public => "Public contributions",
            Metric::All => "All contributions",
        }
    }

    pub fn count(self, user: &User) -> u64 {
        match self {
            Metric::Commits => user.commits,
            Metric::Public => user
                .all_contributions
                .saturating_sub(user.private_contributions),
            Metric::All => user.all_contributions,
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Org {
    pub login: String,
    pub members: usize,
}

/// A snapshot with its users ordered by each metric.
pub struct Board {
    pub snapshot: Snapshot,
    orders: HashMap<Metric, Vec<usize>>,
}

impl Board {
    pub fn new(snapshot: Snapshot) -> Self {
        let orders = Metric::ALL
            .into_iter()
            .map(|metric| {
                let users = &snapshot.users;
                let mut order: Vec<usize> = (0..users.len()).collect();
                order.sort_by_cached_key(|&i| {
                    let u = &users[i];
                    (
                        std::cmp::Reverse(metric.count(u)),
                        std::cmp::Reverse(u.followers),
                        u.login.to_lowercase(),
                    )
                });
                (metric, order)
            })
            .collect();
        Self { snapshot, orders }
    }

    /// Everyone collected, highest count first.
    pub fn ranked(&self, metric: Metric) -> impl Iterator<Item = &User> {
        self.orders[&metric]
            .iter()
            .map(|&i| &self.snapshot.users[i])
    }

    pub fn rank_of(&self, metric: Metric, login: &str) -> Option<usize> {
        self.ranked(metric)
            .position(|u| u.login.eq_ignore_ascii_case(login))
            .map(|i| i + 1)
    }

    /// The organizations with the most members among the listed users.
    pub fn orgs(&self, metric: Metric) -> Vec<Org> {
        let mut members: HashMap<String, usize> = HashMap::new();
        for user in self.ranked(metric).take(LISTED) {
            let orgs: HashSet<String> = user
                .organizations
                .iter()
                .map(|o| o.to_lowercase())
                .collect();
            for org in orgs {
                *members.entry(org).or_default() += 1;
            }
        }
        let mut orgs: Vec<Org> = members
            .into_iter()
            .map(|(login, members)| Org { login, members })
            .collect();
        orgs.sort_by(|a, b| b.members.cmp(&a.members).then(a.login.cmp(&b.login)));
        orgs.truncate(LISTED_ORGS);
        orgs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(login: &str, commits: u64, all: u64, private: u64, followers: u64) -> User {
        User {
            login: login.into(),
            name: None,
            avatar_url: String::new(),
            followers,
            organizations: vec![],
            commits,
            all_contributions: all,
            private_contributions: private,
        }
    }

    fn board(users: Vec<User>) -> Board {
        Board::new(Snapshot {
            generated: Timestamp::UNIX_EPOCH,
            query: String::new(),
            consider: 1000,
            total_users: users.len() as u64,
            min_followers: 0,
            users,
            unavailable: vec![],
        })
    }

    fn logins(board: &Board, metric: Metric) -> Vec<&str> {
        board.ranked(metric).map(|u| u.login.as_str()).collect()
    }

    #[test]
    fn huge_counts_are_ranked_not_removed() {
        let b = board(vec![
            user("steady", 2_000, 2_500, 0, 900),
            user("prolific", 7_501, 10_001, 0, 10),
            user("enormous", 1_250_000, 1_300_000, 0, 5),
        ]);
        for metric in Metric::ALL {
            assert_eq!(logins(&b, metric), ["enormous", "prolific", "steady"]);
        }
    }

    #[test]
    fn metrics_rank_independently() {
        let b = board(vec![
            user("committer", 500, 600, 0, 1),
            user("reviewer", 10, 900, 0, 1),
            user("private", 5, 5_000, 4_900, 1),
        ]);
        assert_eq!(
            logins(&b, Metric::Commits),
            ["committer", "reviewer", "private"]
        );
        assert_eq!(
            logins(&b, Metric::Public),
            ["reviewer", "committer", "private"]
        );
        assert_eq!(
            logins(&b, Metric::All),
            ["private", "reviewer", "committer"]
        );
    }

    #[test]
    fn ties_go_to_followers_then_login() {
        let b = board(vec![
            user("zed", 5, 5, 0, 1),
            user("Amy", 5, 5, 0, 1),
            user("known", 5, 5, 0, 9),
        ]);
        assert_eq!(logins(&b, Metric::Commits), ["known", "Amy", "zed"]);
        assert_eq!(b.rank_of(Metric::Commits, "AMY"), Some(2));
        assert_eq!(b.rank_of(Metric::Commits, "nobody"), None);
    }

    #[test]
    fn orgs_count_each_member_once() {
        let mut a = user("a", 2, 2, 0, 0);
        a.organizations = vec!["Rust".into(), "rust".into(), "acme".into()];
        let mut b = user("b", 1, 1, 0, 0);
        b.organizations = vec!["rust".into()];
        assert_eq!(
            board(vec![a, b]).orgs(Metric::Commits),
            [
                Org {
                    login: "rust".into(),
                    members: 2
                },
                Org {
                    login: "acme".into(),
                    members: 1
                },
            ]
        );
    }
}
