//! Announces the service over mDNS so Home Assistant can discover it
//! (`_btpresence._tcp.local.`, TXT records `id` and `version`).
//!
//! In Docker this only works with host networking.

use std::collections::HashMap;

use anyhow::{Context, Result};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use tracing::{info, warn};

use crate::state::AppState;

pub const SERVICE_TYPE: &str = "_btpresence._tcp.local.";

/// Starts the announcement. Failure is not fatal: the integration can still be
/// configured by entering the host manually.
pub fn advertise(state: &AppState, port: u16) -> Option<ServiceDaemon> {
    match try_advertise(state, port) {
        Ok(daemon) => Some(daemon),
        Err(err) => {
            warn!("mDNS announcement disabled: {err:#}");
            None
        }
    }
}

fn try_advertise(state: &AppState, port: u16) -> Result<ServiceDaemon> {
    let daemon = ServiceDaemon::new().context("cannot start the mDNS daemon")?;

    let host = format!("{}.local.", hostname());
    let properties = HashMap::from([
        ("id".to_string(), state.id().to_string()),
        ("version".to_string(), env!("CARGO_PKG_VERSION").to_string()),
    ]);
    // An empty address plus `enable_addr_auto` announces every local interface address.
    let info = ServiceInfo::new(SERVICE_TYPE, state.name(), &host, "", port, properties)
        .context("invalid mDNS service description")?
        .enable_addr_auto();
    daemon
        .register(info)
        .context("cannot register the mDNS service")?;

    info!("announcing {SERVICE_TYPE} on port {port} as {host}");
    Ok(daemon)
}

fn hostname() -> String {
    let raw = std::fs::read_to_string("/etc/hostname")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_default();
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if cleaned.is_empty() {
        "bt-presence".to_string()
    } else {
        cleaned
    }
}
