use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use jiff::SignedDuration;
use rankings_collector::Collector;
use rankings_graphql::Client;
use rankings_locations as locations;
use rankings_pages::Site;
use rankings_ranking::{Board, LISTED, Metric};
use rankings_refresh::Refresher;
use rankings_store::Store;
use rankings_web as web;
use tracing::{info, warn};

/// Ranks GitHub users in each country by their commits, with no upper limit.
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the site, and keep its data fresh when a token is set
    Serve(Serve),
    /// Collect one location and save it for `serve`
    Collect {
        /// A location from `locations`, such as "sweden"
        location: String,
        #[arg(long, env = "GITHUB_TOKEN", hide_env_values = true)]
        token: String,
        #[command(flatten)]
        data: Data,
    },
    /// List the locations
    Locations,
}

#[derive(Args)]
struct Data {
    /// Where the collected data is kept
    #[arg(long, env = "DATA_DIR", default_value = "data")]
    data_dir: PathBuf,
    /// How many of a location's most-followed users to rank
    #[arg(long, env = "CONSIDER", default_value_t = 1000)]
    consider: usize,
}

#[derive(Args)]
struct Serve {
    #[arg(long, env = "LISTEN", default_value = "0.0.0.0:8080")]
    listen: SocketAddr,
    /// A GitHub token. It needs no scopes, as everything read is public
    #[arg(long, env = "GITHUB_TOKEN", hide_env_values = true)]
    token: Option<String>,
    /// Collect a location again once its data is this many days old
    #[arg(long, env = "MAX_AGE_DAYS", default_value_t = 3)]
    max_age_days: u32,
    #[arg(long, env = "SITE_NAME", default_value = "SITENAME")]
    site_name: String,
    #[arg(long, env = "SITE_URL", default_value = "http://localhost:8080")]
    site_url: String,
    /// Link to the source code in the footer
    #[arg(long, env = "SOURCE_URL")]
    source_url: Option<String>,
    /// An email address for people who want to be removed
    #[arg(long, env = "CONTACT")]
    contact: Option<String>,
    #[command(flatten)]
    data: Data,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    match Cli::parse().command {
        Command::Serve(args) => serve(args).await,
        Command::Collect {
            location,
            token,
            data,
        } => collect(&location, token, data).await,
        Command::Locations => {
            for location in locations::all() {
                println!("{}\t{}", location.slug, location.title);
            }
            Ok(())
        }
    }
}

async fn serve(args: Serve) -> Result<()> {
    let store = Arc::new(Store::open(args.data.data_dir)?);
    match args.token.filter(|t| !t.is_empty()) {
        Some(token) => {
            let refresher = Refresher {
                store: store.clone(),
                collector: Collector::new(Client::new(token)?),
                consider: args.data.consider,
                max_age: SignedDuration::from_hours(24 * i64::from(args.max_age_days)),
            };
            tokio::spawn(refresher.run());
        }
        None => warn!("GITHUB_TOKEN is not set, so the data won't be refreshed"),
    }
    let app = web::router(web::App {
        site: Site {
            name: args.site_name,
            url: args.site_url.trim_end_matches('/').to_string(),
            source: args.source_url,
            contact: args.contact,
        },
        store,
        consider: args.data.consider,
    });
    let listener = tokio::net::TcpListener::bind(args.listen)
        .await
        .with_context(|| format!("listening on {}", args.listen))?;
    info!("listening on http://{}", args.listen);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

/// Resolves on Ctrl-C, or on the SIGTERM a container is stopped with.
async fn shutdown() {
    let interrupt = async {
        tokio::signal::ctrl_c().await.ok();
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}

async fn collect(slug: &str, token: String, data: Data) -> Result<()> {
    let location = locations::find(slug)
        .with_context(|| format!("no location is called {slug:?}, see `locations`"))?;
    let store = Store::open(data.data_dir)?;
    let snapshot = Collector::new(Client::new(token)?)
        .collect(&location.query(), data.consider)
        .await?;
    let board = Board::new(snapshot.clone());
    for (i, user) in board.ranked(Metric::Commits).take(LISTED).enumerate() {
        println!("{}\t{}\t{}", i + 1, user.login, user.commits);
    }
    store.put(&location.slug, snapshot)
}
