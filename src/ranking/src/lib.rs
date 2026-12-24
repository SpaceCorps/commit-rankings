//! Turns collected users into rankings.
//!
//! Counts are ranked exactly as GitHub reports them. There is no upper limit
//! and no judgement about how a commit was made, so nobody is dropped for
//! having too many.

use std::collections::{HashMap, HashSet};

use rankings_model::{Snapshot, User, Verdict};
use serde::Serialize;

/// How many users a page lists. Badges rank everyone who was collected.
pub const LISTED: usize = 256;
const LISTED_ORGS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    Real,
    Features,
    Commits,
    Public,
    All,
}

impl Metric {
    pub const ALL: [Metric; 5] = [
        Metric::Real,
        Metric::Features,
        Metric::Commits,
        Metric::Public,
        Metric::All,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Metric::Real => "real",
            Metric::Features => "features",
            Metric::Commits => "commits",
            Metric::Public => "public",
            Metric::All => "all",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Metric::Real => "Real commits",
            Metric::Features => "Features shipped",
            Metric::Commits => "All commits",
            Metric::Public => "Public contributions",
            Metric::All => "All contributions",
        }
    }

    /// What a user is ranked by. A user who hasn't been judged yet keeps all
    /// their commits as real, and has no features to show.
    pub fn count(self, user: &User, verdict: Option<&Verdict>) -> Option<u64> {
        match self {
            Metric::Real => Some(verdict.map_or(user.commits, |v| v.real_commits(user.commits))),
            Metric::Features => verdict.map(|v| v.features),
            Metric::Commits => Some(user.commits),
            Metric::Public => Some(
                user.all_contributions
                    .saturating_sub(user.private_contributions),
            ),
            Metric::All => Some(user.all_contributions),
        }
    }
}

/// One user's place in a ranking.
pub struct Row<'a> {
    pub user: &'a User,
    pub verdict: Option<&'a Verdict>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Org {
    pub login: String,
    pub members: usize,
}

/// A snapshot with its users ordered by each metric.
pub struct Board {
    pub snapshot: Snapshot,
    verdicts: Vec<Option<Verdict>>,
    orders: HashMap<Metric, Vec<usize>>,
}

impl Board {
    /// `verdict` gives what is known about a login.
    pub fn new(snapshot: Snapshot, verdict: impl Fn(&str) -> Option<Verdict>) -> Self {
        let users = &snapshot.users;
        let verdicts: Vec<_> = users.iter().map(|u| verdict(&u.login)).collect();
        let orders = Metric::ALL
            .into_iter()
            .map(|metric| {
                let mut order: Vec<usize> = (0..users.len()).collect();
                order.sort_by_cached_key(|&i| {
                    let u = &users[i];
                    (
                        // None sorts after every count.
                        std::cmp::Reverse(metric.count(u, verdicts[i].as_ref())),
                        std::cmp::Reverse(u.followers),
                        u.login.to_lowercase(),
                    )
                });
                (metric, order)
            })
            .collect();
        Self {
            snapshot,
            verdicts,
            orders,
        }
    }

    /// Everyone collected, highest count first.
    pub fn ranked(&self, metric: Metric) -> impl Iterator<Item = Row<'_>> {
        self.orders[&metric].iter().map(|&i| Row {
            user: &self.snapshot.users[i],
            verdict: self.verdicts[i].as_ref(),
        })
    }

    /// The organizations with the most members among the listed users.
    pub fn orgs(&self, metric: Metric) -> Vec<Org> {
        let mut members: HashMap<String, usize> = HashMap::new();
        for Row { user, .. } in self.ranked(metric).take(LISTED) {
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
    use jiff::Timestamp;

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

    fn verdict(login: &str, automated_share: f64, features: u64) -> Verdict {
        Verdict {
            login: login.into(),
            judged_at: Timestamp::UNIX_EPOCH,
            model: "m".into(),
            automated_share,
            patterns: vec![],
            requested_at: None,
            features,
            sampled_commits: 1,
            sampled_pull_requests: 0,
        }
    }

    fn board(users: Vec<User>, verdicts: &[Verdict]) -> Board {
        let snapshot = Snapshot {
            generated: Timestamp::UNIX_EPOCH,
            query: String::new(),
            consider: 1000,
            total_users: users.len() as u64,
            min_followers: 0,
            users,
            unavailable: vec![],
        };
        Board::new(snapshot, |login| {
            verdicts.iter().find(|v| v.login == login).cloned()
        })
    }

    fn logins(board: &Board, metric: Metric) -> Vec<&str> {
        board
            .ranked(metric)
            .map(|r| r.user.login.as_str())
            .collect()
    }

    #[test]
    fn huge_counts_are_ranked_not_removed() {
        let b = board(
            vec![
                user("steady", 2_000, 2_500, 0, 900),
                user("enormous", 1_250_000, 1_300_000, 0, 5),
            ],
            &[],
        );
        assert_eq!(logins(&b, Metric::Real), ["enormous", "steady"]);
        assert_eq!(logins(&b, Metric::Commits), ["enormous", "steady"]);
    }

    #[test]
    fn automated_commits_lower_the_real_rank_but_remove_nobody() {
        let b = board(
            vec![
                user("bot", 100_000, 0, 0, 1),
                user("dev", 3_000, 0, 0, 1),
                user("new", 10, 0, 0, 1),
            ],
            &[verdict("bot", 0.999, 0), verdict("dev", 0.0, 40)],
        );
        assert_eq!(logins(&b, Metric::Commits), ["bot", "dev", "new"]);
        assert_eq!(logins(&b, Metric::Real), ["dev", "bot", "new"]);
        // Not judged yet goes below every judged count, even zero.
        assert_eq!(logins(&b, Metric::Features), ["dev", "bot", "new"]);
    }

    #[test]
    fn orgs_count_each_member_once() {
        let mut a = user("a", 2, 2, 0, 0);
        a.organizations = vec!["Rust".into(), "rust".into(), "acme".into()];
        let mut b = user("b", 1, 1, 0, 0);
        b.organizations = vec!["rust".into()];
        assert_eq!(
            board(vec![a, b], &[]).orgs(Metric::Commits),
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
