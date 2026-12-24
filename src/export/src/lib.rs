//! Writes what the static site is built from, which is also its public API:
//!
//! - `api/locations.json`: every place, and whether it has data yet
//! - `api/<location>.json`: that place's rankings
//! - `badge/<location>/<metric>/<login>.svg`: badges of listed developers

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use rankings_locations as locations;
use rankings_ranking::{LISTED, Metric, Row};
use rankings_store::Store;
use serde_json::{Value, json};

pub fn export(store: &Store, out: &Path) -> Result<()> {
    let api = out.join("api");
    fs::create_dir_all(&api)?;
    let mut index = Vec::new();
    let mut worldwide = store.board(locations::WORLDWIDE);
    // Who is listed worldwide, to say so on their country's page.
    let worldwide_ranks: HashMap<(Metric, String), usize> = worldwide
        .iter()
        .flat_map(|board| {
            Metric::ALL.into_iter().flat_map(move |metric| {
                board
                    .ranked(metric)
                    .take(LISTED)
                    .enumerate()
                    .filter(move |(_, row)| metric.count(row.user, row.verdict).is_some())
                    .map(move |(i, row)| ((metric, row.user.login.to_lowercase()), i + 1))
            })
        })
        .collect();
    for location in locations::all() {
        let everywhere = location.slug == locations::WORLDWIDE;
        let board = if everywhere {
            worldwide.take()
        } else {
            store.board(&location.slug)
        };
        let mut entry = json!({ "location": location.slug, "title": location.title });
        if let Some(board) = board {
            let data = &board.snapshot;
            let mut rankings = serde_json::Map::new();
            for metric in Metric::ALL {
                let dir = out.join("badge").join(&location.slug).join(metric.key());
                fs::create_dir_all(&dir)?;
                let label = format!("GitHub {}", metric.label().to_lowercase());
                let mut users = Vec::new();
                for (i, row) in board.ranked(metric).take(LISTED).enumerate() {
                    // Nobody has a features rank before being judged.
                    if metric.count(row.user, row.verdict).is_none() {
                        break;
                    }
                    let svg = rankings_badge::render(&label, &location.title, Some(i + 1));
                    let file = format!("{}.svg", row.user.login.to_lowercase());
                    fs::write(dir.join(file), svg.into_string())?;
                    let mut entry = user(i + 1, &row);
                    if !everywhere {
                        let key = (metric, row.user.login.to_lowercase());
                        entry["worldwide_rank"] = json!(worldwide_ranks.get(&key));
                    }
                    users.push(entry);
                }
                rankings.insert(
                    metric.key().into(),
                    json!({
                        "label": metric.label(),
                        "users": users,
                        "organizations": board.orgs(metric),
                    }),
                );
            }
            let judged = board
                .ranked(Metric::Real)
                .take(LISTED)
                .filter(|r| r.verdict.is_some())
                .count();
            entry["generated"] = json!(data.generated);
            entry["top"] = rankings["real"]["users"][0]["login"].clone();
            let file = json!({
                "location": location.slug,
                "title": location.title,
                "generated": data.generated,
                "total_users": data.total_users,
                "considered": data.users.len() + data.unavailable.len(),
                "min_followers": data.min_followers,
                "judged": judged,
                "unavailable": data.unavailable,
                "rankings": rankings,
            });
            write(&api.join(format!("{}.json", location.slug)), &file)?;
        }
        index.push(entry);
    }
    write(&api.join("locations.json"), &Value::Array(index))
}

fn user(rank: usize, row: &Row) -> Value {
    let u = row.user;
    let count = |m: Metric| m.count(u, row.verdict);
    json!({
        "rank": rank,
        "login": u.login,
        "name": u.name,
        "avatar_url": u.avatar_url,
        "followers": u.followers,
        "real_commits": count(Metric::Real),
        "commits": u.commits,
        "features_shipped": count(Metric::Features),
        "public_contributions": count(Metric::Public),
        "all_contributions": u.all_contributions,
        "judged": row.verdict.is_some(),
        "automated_share": row.verdict.map(|v| thousandths(v.automated_share)),
        "patterns": row.verdict.map(|v| v.patterns.iter().map(|p| json!({
            "kind": p.kind,
            "certainty": p.certainty,
            "share": thousandths(p.share),
            "applied": p.applied,
        })).collect::<Vec<_>>()),
    })
}

fn thousandths(share: f64) -> f64 {
    (share * 1000.0).round() / 1000.0
}

fn write(path: &Path, value: &Value) -> Result<()> {
    let partial = path.with_extension("partial");
    fs::write(&partial, serde_json::to_vec(value)?)
        .and_then(|()| fs::rename(&partial, path))
        .with_context(|| format!("saving {}", path.display()))
}
