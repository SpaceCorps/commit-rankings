//! The collected data on disk: a JSON file per location and per verdict.

use std::collections::HashMap;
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
    pub fn board(&self, slug: &str) -> Option<Board> {
        let snapshot = self.snapshot(slug)?;
        Some(Board::new((*snapshot).clone(), |login| self.verdict(login)))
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
