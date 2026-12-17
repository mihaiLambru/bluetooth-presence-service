use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use bt_presence::bluer_backend::BluerBackend;
use bt_presence::config::Config;
use bt_presence::state::AppState;
use bt_presence::store::Store;
use bt_presence::{api, mdns, scanner, scheduler};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Config::load_from_env()?;
    if config.devices.is_empty() {
        warn!("devices_list is empty, nothing will be scanned");
    }
    info!(
        "{} device(s), preset {}, data in {}",
        config.devices.len(),
        config.preset.as_str(),
        config.data_dir.display()
    );

    let shutdown = CancellationToken::new();
    let store = Store::open(&config.data_dir)?;
    let (scan_tx, scan_rx) = mpsc::channel(4);
    let state = AppState::new(&config, store, scan_tx, shutdown.clone())?;

    let backend = Arc::new(
        BluerBackend::new()
            .await
            .context("cannot initialise Bluetooth")?,
    );
    let scanner_task = tokio::spawn(scanner::run(backend, state.clone(), scan_rx));
    let scheduler_task = tokio::spawn(scheduler::run(state.clone()));
    let mdns_daemon = mdns::advertise(&state, config.http_port);

    let address = SocketAddr::from(([0, 0, 0, 0], config.http_port));
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .with_context(|| format!("cannot listen on {address}"))?;
    info!("API listening on http://{address}");

    tokio::spawn({
        let shutdown = shutdown.clone();
        async move {
            wait_for_signal().await;
            info!("shutdown requested");
            shutdown.cancel();
        }
    });

    axum::serve(listener, api::router(state))
        .with_graceful_shutdown(shutdown.clone().cancelled_owned())
        .await
        .context("HTTP server failed")?;

    shutdown.cancel();
    let _ = tokio::join!(scanner_task, scheduler_task);
    if let Some(daemon) = mdns_daemon {
        let _ = daemon.shutdown();
    }
    info!("stopped");
    Ok(())
}

async fn wait_for_signal() {
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("cannot install the SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}
