# Most Active Devs: top GitHub developers ranked by country

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024-orange.svg)](Cargo.toml)
[![Built with Vite+](https://img.shields.io/badge/site-Vite%2B-646cff.svg)](site)

**[mostactivedevs.com](https://mostactivedevs.com)** is an open source GitHub leaderboard. It
ranks the most active GitHub users in each country and region by **real commits** and
**features shipped** over the last year, with no commit cap.

![Ranking page showing real commits, all commits and features shipped for developers in Sweden](docs/screenshot.png)

<sub>Screenshot with made-up sample data.</sub>

## Why another GitHub ranking?

It's a Rust alternative to [committers.top](https://committers.top), with two differences:

- **Nobody is removed for committing a lot.** committers.top leaves people above yearly limits
  off its main tabs. Here every developer stays, and the All commits tab shows GitHub's full
  count.
- **Automated commits don't count as real.** A small language model samples each listed
  developer's commits and labels the ones made by scheduled jobs, bots and data dumps.

## What you get

- Top GitHub developers for more than 150 countries and regions
- A worldwide ranking of everyone collected, and worldwide ranks on each country page
- Rankings by real commits, features shipped, all commits, public and all contributions
- Most represented organizations per country
- SVG rank badges for your GitHub profile README
- A fast static website with a Markdown version of every page
- Access for AI agents: JSON API, OpenAPI description, `llms.txt` and an agent skill

## API

The data is static JSON, with no key needed.

| Address | What |
|---|---|
| `/api/locations.json` | Every country and region, with its slug |
| `/api/{location}.json` | One place's rankings, for example `/api/sweden.json` |
| `/badge/{location}/{metric}/{login}.svg` | Badge of a listed developer. Metric is `real`, `features`, `commits`, `public` or `all`; login in lowercase |

```markdown
[![My rank](https://mostactivedevs.com/badge/sweden/real/USERNAME.svg)](https://mostactivedevs.com/sweden/)
```

## How real commits and features shipped are worked out

For the 8 repositories a developer committed to most, up to 20 commit messages are read from
each quarter of the year, plus up to 100 merged pull request titles. Messages that differ only
in numbers are grouped. The model returns item numbers, a pattern from a fixed list and a
certainty, so no text it writes reaches the site.

- The model groups automated commits into patterns (scheduled jobs, bots, data dumps,
  generated or mirrored content, streak filling, scripted repeats) and gives each a certainty
  from 0 to 100. Only patterns at `JUDGE_THRESHOLD` (80) or above are taken out.
- Think a figure is wrong?
  [Ask for a re-check](https://github.com/SpaceCorps/commit-rankings/issues/new?template=recheck.yml).
  It applies to the account that opens the issue, at most once every 30 days.
- `real commits = all commits × (1 − automated share)`, with each repository's sample
  weighted by the commits made there. Code written with an AI assistant counts as real.
- Features are feature pull requests (scaled up from the sample), plus feature commits in
  repositories without a pull request by that developer.

Both are estimates. Commit messages are written by the person being judged, so someone can
phrase automated commits to pass. Only public repositories are read.

GitHub can't sort users by commits, so each location ranks its 1,000 most-followed users
(`CONSIDER`) and lists the top 256.

## Quick start

You need Rust, Node 24 and pnpm, and a GitHub token (no scopes needed). Judging also needs a
[LiteLLM](https://docs.litellm.ai) or other OpenAI-compatible proxy.

```sh
export GITHUB_TOKEN=...
export LITELLM_BASE_URL=... LITELLM_API_KEY=...   # optional
cargo run -- collect sweden      # collect one location
cargo run -- judge <login>       # judge one developer
cargo run -- export              # JSON and badges into ./export

# The website is made of components from https://storybook.spacecorps.tech, built from source once
git clone https://github.com/SpaceCorps/storybook .design-system
git -C .design-system checkout "$(cat design-system.ref)"
(cd .design-system && pnpm install && pnpm exec vp pack)
cd site && pnpm install && pnpm run build         # the website, into site/dist
```

Tests: `cargo test --workspace`, and `cd site && pnpm run bundle && pnpm test`.

## Self-hosting

Build the `Dockerfile` (one container: collector, judge, site generator and Caddy), mount a
volume at `/data`, expose port 8080 and use `/healthz` as the health check. Run one instance.

| Variable | Default | Meaning |
|---|---|---|
| `GITHUB_TOKEN` | none | Without it nothing is collected |
| `LITELLM_BASE_URL`, `LITELLM_API_KEY` | none | Without them nobody is judged |
| `JUDGE_MODEL` | `claude-haiku-5-5` | A model name of the proxy |
| `JUDGE_MAX_AGE_DAYS` | `30` | Judge a developer again after this long |
| `JUDGE_THRESHOLD` | `80` | How certain the model must be to take commits out |
| `RECHECK_REPO` | this repository | Where re-check requests are opened; empty turns them off |
| `CONSIDER` | `1000` | Most-followed users ranked per location |
| `MAX_AGE_DAYS` | `3` | Collect a location again once older than this |
| `EXPORT_MINUTES` | `60` | How often the data is exported and pages regenerated |
| `SITE_URL`, `SITE_NAME` | the domain | Used in pages and agent files |
| `CONTACT` | none | Email shown in the FAQ for removal and disputes |

`scripts/create-judge-key.sh` makes a budget-limited LiteLLM key for the judge.

## Project layout

Each crate in `src/` has one job. `tests/` has crates that only hold tests.

| Path | Job |
|---|---|
| `src/model` | Types for the collected data |
| `src/locations` | The ranked places and their GitHub searches |
| `src/graphql` | GitHub GraphQL requests, retries and rate limits |
| `src/collector` | Collects a location's developers and their counts |
| `src/evidence` | Samples a developer's public commits and pull requests |
| `src/llm` | Chat completions through the proxy |
| `src/judge` | Labels the sample and works out the verdict |
| `src/rechecks` | Reads requests to be judged again |
| `src/ranking` | Orders developers by each metric |
| `src/store` | Saves snapshots and verdicts |
| `src/refresh` | Decides what to collect and judge next |
| `src/badge` | SVG rank badges |
| `src/export` | Writes the static JSON and badges |
| `src/cli` | The `rankings` command |
| `site/` | Generates the website from the export, with the SpaceCorps design system and Vite+ |
| `design-system.ref` | The commit of the design system the website is built with |

## Related projects

- [SpaceCorps Storybook](https://github.com/SpaceCorps/storybook): the design system this website uses
- [open-agents](https://github.com/SpaceCorps/open-agents): one interface over seven coding-agent CLIs, with memory between runs
- [rux](https://github.com/SpaceCorps/rux): one tool for Rust toolchains, builds and disk use

Built by [SpaceCorps](https://spacecorps.tech). More projects: [github.com/SpaceCorps](https://github.com/SpaceCorps).

## License and credits

[MIT](LICENSE). The list of locations (`src/locations/locations.toml`) and one opt-out hash
come from [committers.top](https://github.com/ashkulz/committers.top), under its
[MIT license](THIRD_PARTY_LICENSE). Counts come from GitHub's public API. Not affiliated with
GitHub.
