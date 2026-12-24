# mostactivedevs.com

Ranks GitHub developers in each country or region by **real commits** and **features shipped**
over the last year. A Rust take on [committers.top](https://committers.top), with two
differences:

- **Nobody is removed.** committers.top leaves people above yearly limits off its main tabs.
  Here every developer stays, and the All commits tab shows GitHub's full count.
- **Automated commits don't count as real.** A cheap model, called through the SpaceCorps
  LiteLLM proxy, samples each listed developer's commits and labels the automated ones.

## Layout

A Cargo workspace in which each crate has one job, and a Vite+ static site.

| Path | Job |
|---|---|
| `crates/model` | Types for the collected data |
| `crates/locations` | The ranked places and their GitHub searches |
| `crates/graphql` | GitHub GraphQL requests, retries and rate limits |
| `crates/collector` | Collects a location's developers and their counts |
| `crates/evidence` | Samples a developer's public commits and pull requests |
| `crates/llm` | Chat completions through the proxy |
| `crates/judge` | Labels the sample and works out the verdict |
| `crates/ranking` | Orders developers by each metric |
| `crates/store` | Saves snapshots and verdicts |
| `crates/refresh` | Decides what to collect and judge next |
| `crates/badge` | SVG rank badges |
| `crates/export` | Writes the static JSON and badges |
| `crates/cli` | The `rankings` command |
| `site/` | Generates the pages from the export, built with Vite+ |

## Run it

```sh
export GITHUB_TOKEN=...            # no scopes needed
export LITELLM_BASE_URL=...        # and LITELLM_API_KEY, from scripts/create-judge-key.sh
cargo run -- collect sweden        # one location
cargo run -- judge <login>         # one developer's verdict
cargo run -- export                # static JSON and badges into ./export
cd site && pnpm install && pnpm run build   # the site, into site/dist
```

Tests: `cargo test --workspace`, and `cd site && pnpm exec vp build && pnpm test`.

## Deploy

Build the `Dockerfile` (one container: collector, judge, site generator and Caddy), mount a
volume at `/data`, point `mostactivedevs.com` at it, and set:

| Variable | Default | Meaning |
|---|---|---|
| `GITHUB_TOKEN` | none | Without it nothing is collected |
| `LITELLM_BASE_URL`, `LITELLM_API_KEY` | none | Without them nobody is judged |
| `JUDGE_MODEL` | `claude-haiku-5-5` | A model name of the proxy |
| `JUDGE_MAX_AGE_DAYS` | `30` | Judge a developer again after this long |
| `CONSIDER` | `1000` | Most-followed users ranked per location |
| `MAX_AGE_DAYS` | `3` | Collect a location again once older than this |
| `EXPORT_MINUTES` | `60` | How often the data is exported and the pages regenerated |
| `SITE_URL`, `SITE_NAME` | the domain | Used in pages and agent files |
| `CONTACT` | none | Email shown in the FAQ for removal and disputes |

Health check: `/healthz`. Run one instance, since each one collects and spends.

## How a verdict is made

For the 8 repositories a developer committed to most, up to 20 commit messages are read from
each quarter of the year, plus up to 100 merged pull request titles. Messages that differ only
in numbers are grouped. The model returns the numbers of the automated items and of the items
that ship a feature, so nothing it writes reaches the site.

- The automated share of each repository's sample is weighted by the commits made there.
  `real commits = all commits × (1 − share)`.
- Features are feature pull requests (scaled up from the sample), plus feature commits in
  repositories without a pull request by that developer.

It is an estimate. Commit messages are written by the person being judged, so someone can
phrase automated commits to pass. Only public repositories are read.

## Limits

- GitHub can't sort users by commits, so each location ranks its `CONSIDER` most-followed
  users. Someone with very many commits and few followers is missed.
- A judgement costs roughly $0.001 to $0.004 with Haiku (an estimate from token counts, not
  yet measured). Tens of thousands of listed developers can exceed the proxy's per-key cap of
  $20 per 30 days. The busiest are judged first.
- One person who asked committers.top not to list them is left out here too (`OPTED_OUT` in
  `crates/collector`, stored as a hash).

`crates/locations/locations.toml` was derived from committers.top's presets (see
`THIRD_PARTY_LICENSE`).
