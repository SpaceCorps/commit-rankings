//! Keeps every location's data fresh while the site is being served.

use std::collections::HashMap;
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};
use tracing::{error, info};

use rankings_collector::Collector;
use rankings_locations::{self as locations, Location};
use rankings_store::Store;

const IDLE: std::time::Duration = std::time::Duration::from_secs(300);
const RETRY_AFTER: SignedDuration = SignedDuration::from_hours(1);

pub struct Refresher {
    pub store: Arc<Store>,
    pub collector: Collector,
    pub consider: usize,
    pub max_age: SignedDuration,
}

impl Refresher {
    pub async fn run(self) {
        let mut failed: HashMap<&str, Timestamp> = HashMap::new();
        loop {
            let now = Timestamp::now();
            failed.retain(|_, at| now.duration_since(*at) < RETRY_AFTER);
            let Some(location) = self.next(now, |slug| failed.contains_key(slug)) else {
                tokio::time::sleep(IDLE).await;
                continue;
            };
            info!("collecting {}", location.slug);
            let result = match self
                .collector
                .collect(&location.query(), self.consider)
                .await
            {
                Ok(snapshot) => {
                    info!(
                        "collected {}: {} users",
                        location.slug,
                        snapshot.users.len()
                    );
                    self.store.put(&location.slug, snapshot)
                }
                Err(error) => Err(error),
            };
            if let Err(error) = result {
                error!("could not refresh {}: {error:#}", location.slug);
                failed.insert(&location.slug, Timestamp::now());
            }
        }
    }

    /// The location to collect next: any without current data first, starting
    /// with Worldwide, and then the oldest that has expired.
    fn next(&self, now: Timestamp, skip: impl Fn(&str) -> bool) -> Option<&'static Location> {
        locations::all()
            .iter()
            .filter(|l| !skip(&l.slug))
            .filter_map(|l| {
                let generated = self
                    .store
                    .get(&l.slug)
                    .filter(|board| {
                        let s = &board.snapshot;
                        s.query == l.query() && s.consider == self.consider
                    })
                    .map(|board| board.snapshot.generated);
                match generated {
                    Some(at) if now.duration_since(at) < self.max_age => None,
                    at => Some((at, l.slug != "worldwide", l)),
                }
            })
            .min_by_key(|(at, not_worldwide, _)| (*at, *not_worldwide))
            .map(|(.., l)| l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rankings_graphql::Client;
    use rankings_model::Snapshot;

    fn snapshot(location: &Location, generated: Timestamp) -> Snapshot {
        Snapshot {
            generated,
            query: location.query(),
            consider: 10,
            total_users: 0,
            min_followers: 0,
            users: vec![],
            unavailable: vec![],
        }
    }

    #[test]
    fn missing_then_changed_then_oldest() {
        let dir = std::env::temp_dir().join(format!("refresh-test-{}", std::process::id()));
        let store = Arc::new(Store::open(dir.clone()).unwrap());
        let refresher = Refresher {
            store: store.clone(),
            collector: Collector::new(Client::new(String::new()).unwrap()),
            consider: 10,
            max_age: SignedDuration::from_hours(24),
        };
        let now = Timestamp::from_second(1_000_000_000).unwrap();
        let hours_ago = |h| now - SignedDuration::from_hours(h);
        let next = || refresher.next(now, |_| false).map(|l| l.slug.as_str());

        assert_eq!(next(), Some("worldwide"));
        for l in locations::all() {
            store.put(&l.slug, snapshot(l, hours_ago(1))).unwrap();
        }
        assert_eq!(next(), None);

        let sweden = locations::find("sweden").unwrap();
        let norway = locations::find("norway").unwrap();
        store
            .put("sweden", snapshot(sweden, hours_ago(30)))
            .unwrap();
        store
            .put("norway", snapshot(norway, hours_ago(40)))
            .unwrap();
        assert_eq!(next(), Some("norway"));

        let mut changed = snapshot(sweden, hours_ago(1));
        changed.query = "type:user location:elsewhere".into();
        store.put("sweden", changed).unwrap();
        assert_eq!(next(), Some("sweden"));
        assert_eq!(
            refresher.next(now, |slug| slug == "sweden").unwrap().slug,
            "norway"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
