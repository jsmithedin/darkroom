//! `darkroom serve` runs the app; the other commands are for deploys and scripts.

use std::{io::IsTerminal, net::SocketAddr, process::ExitCode, sync::Arc, time::Duration};

use clap::{Parser, Subcommand};
use darkroom::{
    auth::google::Google,
    config::Settings,
    db,
    server::{self, AppState},
    services::{access, purge},
};
use tokio::{net::TcpListener, signal::unix};
use tracing_subscriber::EnvFilter;

type AnyError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Bring the database up to date, then serve the app
    Serve {
        #[arg(long, env = "LISTEN", default_value = "0.0.0.0:8000")]
        listen: SocketAddr,
    },
    /// Bring the database up to date, or take it back to an earlier version
    Migrate {
        /// Undo every migration above this version
        #[arg(long)]
        to: Option<i64>,
    },
    /// Exit 0 if the app on this machine is up and can reach its database
    Healthcheck {
        #[arg(long, default_value = "http://127.0.0.1:8000/api/health")]
        url: String,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,rmcp=warn,sqlx::postgres::notice=warn"));
    let colour = std::io::stdout().is_terminal();
    tracing_subscriber::fmt().with_env_filter(filter).with_ansi(colour).init();
    match run(Cli::parse().command).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(command: Command) -> Result<(), AnyError> {
    match command {
        Command::Serve { listen } => serve(listen).await,
        Command::Migrate { to } => {
            let pool = db::connect(&Settings::from_env()?)?;
            match to {
                Some(version) => db::downgrade_to(&pool, version).await?,
                None => db::migrate(&pool).await?,
            }
            Ok(())
        }
        Command::Healthcheck { url } => {
            let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).build()?;
            let health: serde_json::Value = client.get(url).send().await?.json().await?;
            let up = health.get("db") == Some(&serde_json::Value::Bool(true));
            if up { Ok(()) } else { Err("the app cannot reach its database".into()) }
        }
    }
}

async fn serve(listen: SocketAddr) -> Result<(), AnyError> {
    let settings = Settings::from_env()?;
    let pool = db::connect(&settings)?;
    db::migrate(&pool).await?;
    access::sync_allowed_users(&pool, &settings.allowed_emails).await?;
    tokio::spawn(purge::daily(pool.clone()));
    let oidc = Arc::new(Google::new(&settings)?);
    let app = server::app(AppState { pool: pool.clone(), settings: Arc::new(settings), oidc });
    let listener = TcpListener::bind(listen).await?;
    tracing::info!(%listen, "serving");
    axum::serve(listener, app).with_graceful_shutdown(stopped()?).await?;
    pool.close().await;
    Ok(())
}

/// Resolves on SIGTERM (what Docker sends) or Ctrl-C.
fn stopped() -> std::io::Result<impl Future<Output = ()> + Send + 'static> {
    let mut term = unix::signal(unix::SignalKind::terminate())?;
    let mut interrupt = unix::signal(unix::SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = interrupt.recv() => {}
        }
        tracing::info!("stopping");
    })
}
