//! BlueZ backend, built on the `bluer` crate (needs `libdbus-1-dev` to compile and a
//! running `bluetoothd` reachable over the system D-Bus at run time).

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result};
use bluer::{
    Adapter, Address, DeviceEvent, DeviceProperty, DiscoveryFilter, DiscoveryTransport, Session,
};
use futures::StreamExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info};

use crate::scanner::{Advertisement, BleBackend};

/// How often the targets' RSSI is checked while discovery is running.
const POLL_INTERVAL: Duration = Duration::from_millis(500);

pub struct BluerBackend {
    _session: Session,
    adapter: Adapter,
}

impl BluerBackend {
    pub async fn new() -> Result<Self> {
        let session = Session::new().await.context("cannot connect to BlueZ")?;
        let adapter = session
            .default_adapter()
            .await
            .context("no Bluetooth adapter found")?;
        adapter
            .set_powered(true)
            .await
            .context("cannot power on the Bluetooth adapter")?;
        info!("using Bluetooth adapter {}", adapter.name());
        Ok(BluerBackend {
            _session: session,
            adapter,
        })
    }
}

impl BleBackend for BluerBackend {
    async fn scan(
        &self,
        targets: Vec<String>,
        stop: CancellationToken,
        tx: mpsc::UnboundedSender<Advertisement>,
    ) -> Result<()> {
        let adapter = &self.adapter;

        let targets: Vec<(String, Address)> = targets
            .into_iter()
            .filter_map(|t| t.parse::<Address>().ok().map(|a| (t, a)))
            .collect();

        adapter
            .set_discovery_filter(DiscoveryFilter {
                transport: DiscoveryTransport::Le,
                duplicate_data: false,
                ..Default::default()
            })
            .await
            .context("cannot set the discovery filter")?;

        // BlueZ keeps devices (and their last RSSI) cached after a scan. Dropping unpaired
        // targets from the cache makes sure only sightings from this scan count. Paired
        // devices must never be removed: that would delete the bond (and the IRK that
        // resolves the phone's rotating private address). They are followed through their
        // property-change events instead, so only a fresh RSSI update counts as a sighting.
        let mut paired_events = Vec::new();
        let mut paired: HashSet<String> = HashSet::new();
        for (text, address) in &targets {
            let Ok(device) = adapter.device(*address) else {
                continue;
            };
            if device.is_paired().await.unwrap_or(false) {
                if let Ok(events) = device.events().await {
                    let key = text.clone();
                    paired_events.push(
                        events
                            .filter_map(move |ev| {
                                let text = key.clone();
                                async move {
                                    match ev {
                                        DeviceEvent::PropertyChanged(DeviceProperty::Rssi(r)) => {
                                            Some((text, r))
                                        }
                                        _ => None,
                                    }
                                }
                            })
                            .boxed(),
                    );
                    paired.insert(text.clone());
                    continue;
                }
            }
            let _ = adapter.remove_device(*address).await;
        }
        let mut paired_events = futures::stream::select_all(paired_events);

        // Discovery stays active for as long as this stream is alive.
        let discovery = adapter
            .discover_devices()
            .await
            .context("cannot start discovery")?;
        tokio::pin!(discovery);

        let mut seen: HashSet<String> = HashSet::new();
        let mut ticker = tokio::time::interval(POLL_INTERVAL);

        loop {
            tokio::select! {
                _ = stop.cancelled() => break,
                event = discovery.next() => {
                    if event.is_none() {
                        debug!("discovery stream ended");
                        break;
                    }
                }
                Some((text, rssi)) = paired_events.next(), if !paired.is_empty() => {
                    if seen.insert(text.clone()) {
                        let name = targets
                            .iter()
                            .find(|(t, _)| *t == text)
                            .and_then(|(_, a)| adapter.device(*a).ok());
                        let name = match name {
                            Some(d) => d.name().await.ok().flatten(),
                            None => None,
                        };
                        if tx.send(Advertisement { address: text, name, rssi }).is_err() {
                            return Ok(());
                        }
                    }
                }
                _ = ticker.tick() => {
                    for (text, address) in &targets {
                        if seen.contains(text) || paired.contains(text) {
                            continue;
                        }
                        let Ok(device) = adapter.device(*address) else { continue };
                        // Fails while BlueZ does not know the device yet.
                        let Ok(Some(rssi)) = device.rssi().await else { continue };
                        let name = device.name().await.ok().flatten();
                        seen.insert(text.clone());
                        if tx.send(Advertisement { address: text.clone(), name, rssi }).is_err() {
                            return Ok(());
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
