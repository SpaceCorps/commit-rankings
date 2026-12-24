//! The collected data on disk: a JSON file per location and per verdict.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use rankings_locations as locations;
use rankings_model::{Snapshot, Verdict};
use rankings_ranking::Board;
use serde::{Serialize, de::DeserializeOwned};
use tracing::warn;

pub struct Store {
    dir: PathBuf,
    snapshots: RwLock<HashMap<&'static str, Arc<Snapshot>>>,
    /// By lowercase login.
    verdicts: RwLock<HashMap<String, Verdict>>,
}

impl Store {
    /// Opens `dir` and loads what earlier runs saved. A file that can't be
    /// read is collected again.
    pub fn open(dir: PathBuf) -> Result<Self> {
        let verdict_dir = dir.join("verdicts");
        fs::create_dir_all(&verdict_dir)
            .with_context(|| format!("creating {}", verdict_dir.display()))?;
        let mut snapshots = HashMap::new();
        for location in locations::all() {
            let path = dir.join(format!("{}.json", location.slug));
            if let Some(snapshot) = read::<Snapshot>(&path)? {
                snapshots.insert(location.slug.as_str(), Arc::new(snapshot));
            }
        }
        let mut verdicts = HashMap::new();
        for entry in fs::read_dir(&verdict_dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json")
                && let Some(verdict) = read::<Verdict>(&path)?
            {
                verdicts.insert(verdict.login.to_lowercase(), verdict);
            }
        }
        Ok(Self {
            dir,
            snapshots: RwLock::new(snapshots),
            verdicts: RwLock::new(verdicts),
        })
    }

    pub fn snapshot(&self, slug: &str) -> Option<Arc<Snapshot>> {
        self.snapshots.read().unwrap().get(slug).cloned()
    }

    pub fn verdict(&self, login: &str) -> Option<Verdict> {
        self.verdicts
            .read()
            .unwrap()
            .get(&login.to_lowercase())
            .cloned()
    }

    /// A location's users, ranked with what is known about them now.
    /// The worldwide board ranks everyone collected anywhere.
    pub fn board(&self, slug: &str) -> Option<Board> {
        let snapshot = if slug == locations::WORLDWIDE {
            self.everyone()?
        } else {
            (*self.snapshot(slug)?).clone()
        };
        Some(Board::new(snapshot, |login| self.verdict(login)))
    }

    /// The worldwide search only reaches the most-followed users on GitHub, so
    /// developers who lead a country are added from the other snapshots. Each
    /// is taken from the newest snapshot that has them.
    fn everyone(&self) -> Option<Snapshot> {
        let snapshots = self.snapshots.read().unwrap();
        let mut newest: Vec<(&str, &Arc<Snapshot>)> =
            snapshots.iter().map(|(slug, s)| (*slug, s)).collect();
        newest.sort_by(|a, b| b.1.generated.cmp(&a.1.generated).then(a.0.cmp(b.0)));
        let worldwide = snapshots.get(locations::WORLDWIDE);
        let base = worldwide.or_else(|| newest.first().map(|(_, s)| *s))?;

        let mut seen = HashSet::new();
        let users: Vec<_> = newest
            .iter()
            .flat_map(|(_, s)| &s.users)
            .filter(|u| seen.insert(u.login.to_lowercase()))
            .cloned()
            .collect();
        let unavailable = worldwide
            .map(|w| w.unavailable.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|login| !seen.contains(&login.to_lowercase()))
            .collect();
        Some(Snapshot {
            generated: newest[0].1.generated,
            query: base.query.clone(),
            consider: base.consider,
            // Unknown until the worldwide search has run.
            total_users: worldwide.map_or(0, |w| w.total_users),
            min_followers: 0,
            users,
            unavailable,
        })
    }

    pub fn put(&self, slug: &'static str, snapshot: Snapshot) -> Result<()> {
        write(&self.dir.join(format!("{slug}.json")), &snapshot)?;
        let mut snapshots = self.snapshots.write().unwrap();
        snapshots.insert(slug, Arc::new(snapshot));
        Ok(())
    }

    pub fn put_verdict(&self, verdict: Verdict) -> Result<()> {
        let key = verdict.login.to_lowercase();
        write(
            &self.dir.join("verdicts").join(format!("{key}.json")),
            &verdict,
        )?;
        self.verdicts.write().unwrap().insert(key, verdict);
        Ok(())
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
    };
    Ok(serde_json::from_str(&text)
        .inspect_err(|error| warn!("ignoring {}: {error}", path.display()))
        .ok())
}

/// Writes beside the file and renames, so a crash can't leave half of it.
fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let partial = path.with_extension("partial");
    fs::write(&partial, serde_json::to_vec(value)?)
        .and_then(|()| fs::rename(&partial, path))
        .with_context(|| format!("saving {}", path.display()))
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use rankings_model::User;
    use rankings_ranking::Metric;

    use super::*;

    fn snapshot(hour: i64, users: &[(&str, u64)]) -> Snapshot {
        Snapshot {
            generated: Timestamp::from_second(hour * 3600).unwrap(),
            query: String::new(),
            consider: 10,
            total_users: 500,
            min_followers: 7,
            users: users
                .iter()
                .map(|(login, commits)| User {
                    login: login.to_string(),
                    name: None,
                    avatar_url: String::new(),
                    followers: 0,
                    organizations: vec![],
                    commits: *commits,
                    all_contributions: *commits,
                    private_contributions: 0,
                })
                .collect(),
            unavailable: vec![],
        }
    }

    #[test]
    fn worldwide_includes_every_country_once() {
        let dir = std::env::temp_dir().join(format!("store-test-{}", std::process::id()));
        let store = Store::open(dir.clone()).unwrap();
        assert!(store.board("worldwide").is_none());
        store
            .put("sweden", snapshot(1, &[("local", 900), ("Famous", 10)]))
            .unwrap();
        store
            .put("worldwide", snapshot(2, &[("famous", 50), ("nowhere", 70)]))
            .unwrap();
        let board = store.board("worldwide").unwrap();
        let ranked: Vec<_> = board
            .ranked(Metric::Commits)
            .map(|r| (r.user.login.as_str(), r.user.commits))
            .collect();
        // The newer count wins for someone in both.
        assert_eq!(ranked, [("local", 900), ("nowhere", 70), ("famous", 50)]);
        assert_eq!(board.snapshot.total_users, 500);
        assert_eq!(store.board("sweden").unwrap().snapshot.users.len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
}
