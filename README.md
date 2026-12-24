# GitHub commit rankings

Ranks GitHub users in each country or region by their commits over the last year. It's a Rust
take on [committers.top](https://committers.top), with one deliberate difference: **there is no
upper limit**. committers.top leaves users above yearly limits (7,500 public commits, 10,000
public contributions, 20,000 in total) off its main tabs. Here every count is ranked as GitHub
reports it.

## Crates

A Cargo workspace in which each crate has one job:

| Crate | Job |
|---|---|
| `crates/model` | Types for the collected data |
| `crates/locations` | The ranked places and their GitHub searches |
| `crates/graphql` | GitHub GraphQL requests, retries and rate limits |
| `crates/collector` | Collects a location's users and their counts |
| `crates/ranking` | Orders users by each metric |
| `crates/store` | Saves snapshots and serves them ranked |
| `crates/refresh` | Decides what to collect next |
| `crates/badge` | SVG rank badges |
| `crates/pages` | HTML and stylesheet |
| `crates/web` | HTTP routes |
| `crates/cli` | The `rankings` command |

## Run it

```sh
cargo run --release -- collect sweden   # needs GITHUB_TOKEN; prints the ranking and saves it
cargo run --release -- serve            # http://localhost:8080
cargo test
```

`serve` is the whole site in one process: pages, SVG badges, JSON, sitemap, and, when
`GITHUB_TOKEN` is set, a background task that refreshes the locations one after another. The
token needs no scopes, as everything it reads is public.

| Variable | Default | Meaning |
|---|---|---|
| `GITHUB_TOKEN` | none | Without it the site serves saved data and never refreshes |
| `SITE_NAME` | `SITENAME` | Shown in the header and page titles |
| `SITE_URL` | `http://localhost:8080` | Used in canonical links, the sitemap and badge snippets |
| `DATA_DIR` | `data` (`/data` in Docker) | One JSON file per location. Keep it on a volume |
| `CONSIDER` | `1000` | How many of each location's most-followed users are ranked |
| `MAX_AGE_DAYS` | `3` | Refresh a location once its data is older than this |
| `LISTEN` | `0.0.0.0:8080` | Address to listen on |
| `CONTACT` | none | Email shown in the FAQ for removal requests |
| `SOURCE_URL` | none | Source code link in the footer |

## Deploy

Build the `Dockerfile`, mount a volume at `/data`, set `GITHUB_TOKEN`, `SITE_NAME` and
`SITE_URL`, and use `/healthz` as the health check. Run one instance, since each one collects.

## What "true ranking" can and can't mean

GitHub's API can't sort users by commits. Each location takes its most-followed users and
ranks those by their counts, so someone with very many commits and few followers is missed.
Raising `CONSIDER` goes deeper at the cost of a slower refresh. A search returns at most 1,000
users, and past that the collector searches again by follower count.

A full refresh of all locations at the default is on the order of tens of thousands of
GraphQL rate-limit points against a budget of 5,000 an hour, so expect several hours.

Heavy users often exceed GitHub's query time limit. The collector loads them alone, and then
month by month, rather than skipping them. Any it still can't load are named on the page.

One person who asked committers.top not to list them is left out here too
(`OPTED_OUT` in `crates/collector`, stored as a hash).

## Locations

`crates/locations/locations.toml` lists each place and the words searched for in the free-text location of
GitHub profiles. It was derived from committers.top's presets (see `THIRD_PARTY_LICENSE`).
Changing a place's terms makes it collect again. Unlike committers.top, a profile that names
many places is ranked in each of them.
