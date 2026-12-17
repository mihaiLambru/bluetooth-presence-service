use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::Utc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{error, info};

use crate::model::ScanRequest;
use crate::names::is_probably_identifier;
use crate::state::AppState;

/// One sighting of a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advertisement {
    pub address: String,
    pub name: Option<String>,
    pub rssi: i16,
}

/// Source of BLE sightings. The real implementation talks to BlueZ; tests use a mock.
pub trait BleBackend: Send + Sync + 'static {
    /// Scans until `stop` is cancelled, sending a sighting through `tx` the first
    /// time each address in `targets` is seen. Addresses must be upper case.
    fn scan(
        &self,
        targets: Vec<String>,
        stop: CancellationToken,
        tx: mpsc::UnboundedSender<Advertisement>,
    ) -> impl Future<Output = Result<()>> + Send;
}

/// Runs queued scan requests one at a time until shutdown.
pub async fn run<B: BleBackend>(
    backend: Arc<B>,
    state: Arc<AppState>,
    mut requests: mpsc::Receiver<ScanRequest>,
) {
    loop {
        tokio::select! {
            _ = state.shutdown.cancelled() => break,
            request = requests.recv() => match request {
                Some(request) => run_scan(backend.as_ref(), &state, request).await,
                None => break,
            },
        }
    }
    info!("scan engine stopped");
}

/// One scan: stops as soon as every target was seen, or after the timeout. Targets
/// that were not seen are marked as not home.
pub async fn run_scan<B: BleBackend>(backend: &B, state: &AppState, request: ScanRequest) {
    info!(
        "scanning for {} device(s), timeout {}s",
        request.targets.len(),
        request.timeout_secs
    );
    state.set_scanning(true);

    let mut not_found: BTreeSet<String> = request.targets.iter().cloned().collect();
    let stop = state.shutdown.child_token();
    let (tx, mut sightings) = mpsc::unbounded_channel();

    let scan = backend.scan(request.targets, stop.clone(), tx);
    tokio::pin!(scan);
    let timeout = tokio::time::sleep(Duration::from_secs(u64::from(request.timeout_secs)));
    tokio::pin!(timeout);

    let mut backend_finished = false;
    loop {
        tokio::select! {
            result = &mut scan => {
                backend_finished = true;
                if let Err(err) = result {
                    error!("scan failed: {err:#}");
                }
                break;
            }
            Some(sighting) = sightings.recv() => {
                handle_sighting(state, &mut not_found, sighting);
                if not_found.is_empty() {
                    info!("all devices found, stopping scan");
                    break;
                }
            }
            _ = &mut timeout => {
                info!("scan timed out after {}s", request.timeout_secs);
                break;
            }
            _ = state.shutdown.cancelled() => break,
        }
    }

    stop.cancel();
    if !backend_finished {
        if let Err(err) = scan.await {
            error!("scan failed while stopping: {err:#}");
        }
    }
    // Sightings sent right before the scan ended.
    while let Ok(sighting) = sightings.try_recv() {
        handle_sighting(state, &mut not_found, sighting);
    }

    for address in &not_found {
        state.mark_not_home(address);
    }
    state.set_scanning(false);
}

fn handle_sighting(state: &AppState, not_found: &mut BTreeSet<String>, sighting: Advertisement) {
    let address = sighting.address.to_uppercase();
    if !not_found.remove(&address) {
        return;
    }
    // Some devices advertise an identifier instead of a name; keep the configured one then.
    let name = sighting.name.filter(|n| !is_probably_identifier(n));
    state.mark_home(&address, name, sighting.rssi, Utc::now());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, HomeState};
    use crate::state::testing::app_state;
    use tokio::time::Instant;

    /// Reports the configured devices as visible, then waits to be stopped.
    struct MockBackend {
        visible: Vec<Advertisement>,
    }

    impl BleBackend for MockBackend {
        async fn scan(
            &self,
            targets: Vec<String>,
            stop: CancellationToken,
            tx: mpsc::UnboundedSender<Advertisement>,
        ) -> Result<()> {
            for sighting in &self.visible {
                if targets.contains(&sighting.address) {
                    let _ = tx.send(sighting.clone());
                }
            }
            stop.cancelled().await;
            Ok(())
        }
    }

    struct FailingBackend;

    impl BleBackend for FailingBackend {
        async fn scan(
            &self,
            _targets: Vec<String>,
            _stop: CancellationToken,
            _tx: mpsc::UnboundedSender<Advertisement>,
        ) -> Result<()> {
            anyhow::bail!("adapter unavailable")
        }
    }

    fn sighting(address: &str, name: Option<&str>, rssi: i16) -> Advertisement {
        Advertisement {
            address: address.into(),
            name: name.map(Into::into),
            rssi,
        }
    }

    fn request(targets: &[&str], timeout_secs: u32) -> ScanRequest {
        ScanRequest {
            targets: targets.iter().map(|t| t.to_string()).collect(),
            timeout_secs,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn stops_early_when_everything_is_found() {
        let (state, _rx, _dir) = app_state();
        let backend = MockBackend {
            visible: vec![
                sighting("AA:BB:CC:DD:EE:01", Some("Phone"), -55),
                sighting("AA:BB:CC:DD:EE:02", None, -70),
            ],
        };

        let started = Instant::now();
        run_scan(
            &backend,
            &state,
            request(&["AA:BB:CC:DD:EE:01", "AA:BB:CC:DD:EE:02"], 600),
        )
        .await;

        assert!(started.elapsed() < Duration::from_secs(1));
        let devices = state.snapshot().devices;
        assert!(devices.iter().all(|d| d.state == Some(HomeState::Home)));
        assert_eq!(devices[0].name.as_deref(), Some("Phone"));
        assert_eq!(devices[1].name.as_deref(), Some("Watch"));
        assert!(!state.is_scanning());
    }

    #[tokio::test(start_paused = true)]
    async fn marks_missing_devices_not_home_after_the_timeout() {
        let (state, _rx, _dir) = app_state();
        let backend = MockBackend {
            visible: vec![sighting("AA:BB:CC:DD:EE:01", None, -55)],
        };

        let started = Instant::now();
        run_scan(
            &backend,
            &state,
            request(&["AA:BB:CC:DD:EE:01", "AA:BB:CC:DD:EE:02"], 5),
        )
        .await;

        assert!(started.elapsed() >= Duration::from_secs(5));
        let devices = state.snapshot().devices;
        assert_eq!(devices[0].state, Some(HomeState::Home));
        assert_eq!(devices[1].state, Some(HomeState::NotHome));
        assert!(!state.is_scanning());
    }

    #[tokio::test(start_paused = true)]
    async fn identifier_like_names_are_ignored() {
        let (state, _rx, _dir) = app_state();
        let backend = MockBackend {
            visible: vec![sighting("AA:BB:CC:DD:EE:02", Some("0102000000"), -60)],
        };

        run_scan(&backend, &state, request(&["AA:BB:CC:DD:EE:02"], 5)).await;

        assert_eq!(state.snapshot().devices[1].name.as_deref(), Some("Watch"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_backend_marks_targets_not_home() {
        let (state, _rx, _dir) = app_state();

        run_scan(&FailingBackend, &state, request(&["AA:BB:CC:DD:EE:01"], 5)).await;

        assert_eq!(state.snapshot().devices[0].state, Some(HomeState::NotHome));
        assert!(!state.is_scanning());
    }

    #[tokio::test(start_paused = true)]
    async fn scanning_flag_is_announced() {
        let (state, _rx, _dir) = app_state();
        let mut events = state.subscribe();
        let backend = MockBackend { visible: vec![] };

        run_scan(&backend, &state, request(&["AA:BB:CC:DD:EE:01"], 1)).await;

        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            seen.push(event);
        }
        assert_eq!(seen.first(), Some(&Event::Scanning { scanning: true }));
        assert_eq!(seen.last(), Some(&Event::Scanning { scanning: false }));
    }

    #[tokio::test(start_paused = true)]
    async fn the_engine_processes_queued_requests_and_stops_on_shutdown() {
        let (state, _rx, _dir) = app_state();
        let backend = Arc::new(MockBackend {
            visible: vec![sighting("AA:BB:CC:DD:EE:01", None, -55)],
        });
        let (tx, rx) = mpsc::channel(4);
        let engine = tokio::spawn(run(backend, state.clone(), rx));

        tx.send(request(&["AA:BB:CC:DD:EE:01"], 5)).await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(state.snapshot().devices[0].state, Some(HomeState::Home));

        state.shutdown.cancel();
        engine.await.unwrap();
    }
}
