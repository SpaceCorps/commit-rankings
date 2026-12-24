use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use jiff::SignedDuration;
use rankings_collector::Collector;
use rankings_graphql::Client;
use rankings_llm::Llm;
use rankings_locations as locations;
use rankings_ranking::{LISTED, Metric};
use rankings_refresh::Refresher;
use rankings_refresh::judging::{Judge, Waiting};
use rankings_store::Store;
use tracing::{error, info, warn};

/// Ranks GitHub users in each country by their real commits.
#[derive(Parser)]
struct Cli {
    /// Where the collected data is kept
    #[arg(long, env = "DATA_DIR", default_value = "data", global = true)]
    data_dir: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Keep collecting, judging and exporting until stopped
    Run {
        #[command(flatten)]
        github: GitHub,
        #[command(flatten)]
        model: Model,
        /// Where the static files are written
        #[arg(long, env = "EXPORT_DIR", default_value = "export")]
        out: PathBuf,
        /// Collect a location again once its data is this many days old
        #[arg(long, env = "MAX_AGE_DAYS", default_value_t = 3)]
        max_age_days: u32,
        /// How many of a location's most-followed users to rank
        #[arg(long, env = "CONSIDER", default_value_t = 1000)]
        consider: usize,
        /// Minutes between exports
        #[arg(long, env = "EXPORT_MINUTES", default_value_t = 60)]
        export_minutes: u64,
    },
    /// Collect one location and print it
    Collect {
        /// A location from `locations`, such as "sweden"
        location: String,
        #[command(flatten)]
        github: GitHub,
        #[arg(long, env = "CONSIDER", default_value_t = 1000)]
        consider: usize,
    },
    /// Judge one developer and print the verdict
    Judge {
        login: String,
        #[command(flatten)]
        github: GitHub,
        #[command(flatten)]
        model: Model,
    },
    /// Write the static files from the collected data
    Export {
        #[arg(long, env = "EXPORT_DIR", default_value = "export")]
        out: PathBuf,
    },
    /// List the locations
    Locations,
}

#[derive(Args)]
struct GitHub {
    /// A GitHub token. It needs no scopes, as everything read is public
    #[arg(long = "github-token", env = "GITHUB_TOKEN", hide_env_values = true)]
    token: String,
}

#[derive(Args)]
struct Model {
    /// A LiteLLM or other OpenAI-compatible proxy. Without it, nobody is judged
    #[arg(long, env = "LITELLM_BASE_URL")]
    llm_url: Option<String>,
    /// A virtual key of the proxy
    #[arg(long, env = "LITELLM_API_KEY", hide_env_values = true)]
    llm_key: Option<String>,
    #[arg(long, env = "JUDGE_MODEL", default_value = "claude-haiku-5-5")]
    judge_model: String,
    /// Judge a developer again after this many days
    #[arg(long, env = "JUDGE_MAX_AGE_DAYS", default_value_t = 30)]
    judge_max_age_days: u32,
    /// How certain, from 0 to 100, the model must be to take commits out
    #[arg(long, env = "JUDGE_THRESHOLD", default_value_t = 80,
          value_parser = clap::value_parser!(u8).range(0..=100))]
    judge_threshold: u8,
    /// Repository whose "Recheck" issues ask for a new judgement. Empty to
    /// turn requests off
    #[arg(
        long,
        env = "RECHECK_REPO",
        default_value = "SpaceCorps/commit-rankings"
    )]
    recheck_repo: String,
}

impl Model {
    fn judge(self, store: Arc<Store>, token: String) -> Result<Option<Judge>> {
        let (Some(url), Some(key)) = (
            self.llm_url.filter(|s| !s.is_empty()),
            self.llm_key.filter(|s| !s.is_empty()),
        ) else {
            return Ok(None);
        };
        Ok(Some(Judge {
            store,
            github: Client::new(token)?,
            llm: Llm::new(&url, key, self.judge_model)?,
            max_age: days(self.judge_max_age_days),
            threshold: self.judge_threshold,
            requests: Some(self.recheck_repo).filter(|r| !r.is_empty()),
        }))
    }
}

fn days(n: u32) -> SignedDuration {
    SignedDuration::from_hours(24 * i64::from(n))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    if let Command::Locations = cli.command {
        for location in locations::all() {
            println!("{}\t{}", location.slug, location.title);
        }
        return Ok(());
    }
    let store = Arc::new(Store::open(cli.data_dir)?);
    match cli.command {
        Command::Locations => unreachable!("handled above"),
        Command::Export { out } => rankings_export::export(&store, &out),
        Command::Collect {
            location,
            github,
            consider,
        } => collect(&store, &location, github.token, consider).await,
        Command::Judge {
            login,
            github,
            model,
        } => {
            let judge = model
                .judge(store.clone(), github.token)?
                .context("set LITELLM_BASE_URL and LITELLM_API_KEY")?;
            let waiting = Waiting {
                login: login.clone(),
                requested: false,
            };
            judge.one(&waiting).await?;
            println!("{:#?}", store.verdict(&login).context("a verdict")?);
            Ok(())
        }
        Command::Run {
            github,
            model,
            out,
            max_age_days,
            consider,
            export_minutes,
        } => {
            match model.judge(store.clone(), github.token.clone())? {
                Some(judge) => drop(tokio::spawn(judge.run())),
                None => warn!("no model proxy is set, so commits won't be judged"),
            }
            let refresher = Refresher {
                store: store.clone(),
                collector: Collector::new(Client::new(github.token)?),
                consider,
                max_age: days(max_age_days),
            };
            tokio::spawn(refresher.run());
            let mut every = tokio::time::interval(Duration::from_secs(60 * export_minutes.max(1)));
            loop {
                every.tick().await;
                match rankings_export::export(&store, &out) {
                    Ok(()) => info!("exported to {}", out.display()),
                    Err(error) => error!("could not export: {error:#}"),
                }
            }
        }
    }
}

async fn collect(store: &Store, slug: &str, token: String, consider: usize) -> Result<()> {
    let location = locations::find(slug)
        .with_context(|| format!("no location is called {slug:?}, see `locations`"))?;
    let snapshot = Collector::new(Client::new(token)?)
        .collect(&location.query(), consider)
        .await?;
    store.put(&location.slug, snapshot)?;
    let board = store.board(slug).context("the board just saved")?;
    for (i, row) in board.ranked(Metric::Commits).take(LISTED).enumerate() {
        println!("{}\t{}\t{}", i + 1, row.user.login, row.user.commits);
    }
    Ok(())
}
