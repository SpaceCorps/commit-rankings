//! The collected data: one JSON file per location, ranked in memory.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use tracing::warn;

use rankings_locations as locations;
use rankings_model::Snapshot;
use rankings_ranking::Board;

pub struct Store {
    dir: PathBuf,
    boards: RwLock<HashMap<&'static str, Arc<Board>>>,
}

impl Store {
    /// Opens `dir` and loads what earlier runs saved. A file that can't be read
    /// is collected again.
    pub fn open(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let mut boards = HashMap::new();
        for location in locations::all() {
            let path = dir.join(format!("{}.json", location.slug));
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(error).with_context(|| format!("reading {}", path.display()));
                }
            };
            match serde_json::from_str::<Snapshot>(&text) {
                Ok(snapshot) => {
                    boards.insert(location.slug.as_str(), Arc::new(Board::new(snapshot)));
                }
                Err(error) => warn!("ignoring {}: {error}", path.display()),
            }
        }
        Ok(Self {
            dir,
            boards: RwLock::new(boards),
        })
    }

    pub fn get(&self, slug: &str) -> Option<Arc<Board>> {
        self.boards.read().unwrap().get(slug).cloned()
    }

    /// Saves a snapshot and starts serving it.
    pub fn put(&self, slug: &'static str, snapshot: Snapshot) -> Result<()> {
        // Write beside the file and rename, so a crash can't leave half of it.
        let path = self.dir.join(format!("{slug}.json"));
        let partial = self.dir.join(format!("{slug}.json.partial"));
        fs::write(&partial, serde_json::to_vec(&snapshot)?)
            .and_then(|()| fs::rename(&partial, &path))
            .with_context(|| format!("saving {}", path.display()))?;
        let board = Arc::new(Board::new(snapshot));
        self.boards.write().unwrap().insert(slug, board);
        Ok(())
    }
}
