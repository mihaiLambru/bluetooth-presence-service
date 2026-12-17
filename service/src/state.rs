use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::Result;
use chrono::{DateTime, Utc};
use tokio::sync::broadcast;
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::config::Config;
use crate::model::{
    Device, Event, HomeState, ScanPreset, ScanRequest, Settings, Snapshot, MAX_SCAN_TIMEOUT,
    MIN_SCAN_TIMEOUT,
};
use crate::store::Store;

const EVENT_CAPACITY: usize = 64;

struct Inner {
    devices: Vec<Device>,
    settings: Settings,
    scanning: bool,
}

/// Shared application state: device states, settings, the event bus and the
/// queue that feeds the scan engine.
pub struct AppState {
    inner: Mutex<Inner>,
    events: broadcast::Sender<Event>,
    scan_tx: mpsc::Sender<ScanRequest>,
    store: Store,
    id: String,
    name: String,
    api_key: String,
    /// Cancelled when the service is shutting down.
    pub shutdown: CancellationToken,
}

impl AppState {
    pub fn new(
        config: &Config,
        store: Store,
        scan_tx: mpsc::Sender<ScanRequest>,
        shutdown: CancellationToken,
    ) -> Result<Arc<AppState>> {
        let persisted = store.snapshot();
        let id = persisted
            .id
            .clone()
            .ok_or_else(|| anyhow::anyhow!("state store has no service id"))?;

        let api_key = match config.api_key.clone().or(persisted.api_key.clone()) {
            Some(key) => key,
            None => {
                let key = uuid::Uuid::new_v4().simple().to_string();
                store.update(|p| p.api_key = Some(key.clone()))?;
                warn!("no api_key configured, generated one (kept in the state file): {key}");
                key
            }
        };

        let settings = Settings {
            preset: persisted.preset.unwrap_or(config.preset),
            scan_timeout: persisted
                .scan_timeout
                .unwrap_or(config.scan_timeout)
                .clamp(MIN_SCAN_TIMEOUT, MAX_SCAN_TIMEOUT),
        };
        let devices = config
            .devices
            .iter()
            .map(|d| Device::new(d.address.clone(), d.name.clone()))
            .collect();
        let (events, _) = broadcast::channel(EVENT_CAPACITY);

        Ok(Arc::new(AppState {
            inner: Mutex::new(Inner {
                devices,
                settings,
                scanning: false,
            }),
            events,
            scan_tx,
            store,
            id,
            name: config.name.clone(),
            api_key,
            shutdown,
        }))
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn check_key(&self, candidate: &str) -> bool {
        constant_time_eq(self.api_key.as_bytes(), candidate.as_bytes())
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn snapshot(&self) -> Snapshot {
        let inner = self.lock();
        Snapshot {
            devices: inner.devices.clone(),
            settings: inner.settings.into(),
            scanning: inner.scanning,
        }
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings
    }

    pub fn is_scanning(&self) -> bool {
        self.lock().scanning
    }

    pub fn device_addresses(&self) -> Vec<String> {
        self.lock()
            .devices
            .iter()
            .map(|d| d.address.clone())
            .collect()
    }

    pub fn has_device(&self, address: &str) -> bool {
        self.lock().devices.iter().any(|d| d.address == address)
    }

    /// Queues a scan. Requests are dropped (with a log line) if the queue is full.
    pub fn request_scan(&self, targets: Vec<String>, timeout_secs: u32) {
        if targets.is_empty() {
            return;
        }
        match self.scan_tx.try_send(ScanRequest {
            targets,
            timeout_secs,
        }) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => debug!("scan queue is full, request dropped"),
            Err(TrySendError::Closed(_)) => warn!("scan engine is not running"),
        }
    }

    pub fn set_scanning(&self, scanning: bool) {
        let changed = {
            let mut inner = self.lock();
            let changed = inner.scanning != scanning;
            inner.scanning = scanning;
            changed
        };
        if changed {
            self.emit(Event::Scanning { scanning });
        }
    }

    /// Records a sighting. Pushed on every sighting so Home Assistant sees a fresh
    /// `last_seen`/`rssi`; a `name` is only applied when the device reported a usable one.
    pub fn mark_home(&self, address: &str, name: Option<String>, rssi: i16, now: DateTime<Utc>) {
        let device = {
            let mut inner = self.lock();
            let Some(device) = inner.devices.iter_mut().find(|d| d.address == address) else {
                return;
            };
            if name.is_some() {
                device.name = name;
            }
            device.state = Some(HomeState::Home);
            device.rssi = Some(rssi);
            device.last_seen = Some(now);
            device.clone()
        };
        self.emit(Event::DeviceUpdate { device });
    }

    /// Marks a device as not home; only pushed when the state actually changes.
    pub fn mark_not_home(&self, address: &str) {
        let device = {
            let mut inner = self.lock();
            let Some(device) = inner.devices.iter_mut().find(|d| d.address == address) else {
                return;
            };
            if device.state == Some(HomeState::NotHome) {
                return;
            }
            device.state = Some(HomeState::NotHome);
            device.clone()
        };
        self.emit(Event::DeviceUpdate { device });
    }

    /// Validates and applies settings, persists them and notifies clients.
    pub fn update_settings(
        &self,
        preset: Option<ScanPreset>,
        scan_timeout: Option<u32>,
    ) -> Result<Settings, String> {
        if let Some(timeout) = scan_timeout {
            if !(MIN_SCAN_TIMEOUT..=MAX_SCAN_TIMEOUT).contains(&timeout) {
                return Err(format!(
                    "scan_timeout must be between {MIN_SCAN_TIMEOUT} and {MAX_SCAN_TIMEOUT}"
                ));
            }
        }

        let settings = {
            let mut inner = self.lock();
            if let Some(preset) = preset {
                inner.settings.preset = preset;
            }
            if let Some(timeout) = scan_timeout {
                inner.settings.scan_timeout = timeout;
            }
            inner.settings
        };

        if let Err(err) = self.store.update(|p| {
            p.preset = Some(settings.preset);
            p.scan_timeout = Some(settings.scan_timeout);
        }) {
            warn!("could not persist settings: {err:#}");
        }
        self.emit(Event::SettingsUpdate {
            settings: settings.into(),
        });
        Ok(settings)
    }

    fn emit(&self, event: Event) {
        // An error only means nobody is listening.
        let _ = self.events.send(event);
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Builds an `AppState` with two devices, backed by a temporary directory.
    pub fn app_state() -> (
        Arc<AppState>,
        mpsc::Receiver<ScanRequest>,
        tempfile::TempDir,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::from_json(
            r#"{
                "devices_list": ["AA:BB:CC:DD:EE:01", {"address": "AA:BB:CC:DD:EE:02", "name": "Watch"}],
                "api_key": "secret"
            }"#,
        )
        .unwrap();
        let store = Store::open(dir.path()).unwrap();
        let (tx, rx) = mpsc::channel(4);
        let state = AppState::new(&config, store, tx, CancellationToken::new()).unwrap();
        (state, rx, dir)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::app_state;
    use super::*;

    #[test]
    fn starts_with_unknown_states_and_default_settings() {
        let (state, _rx, _dir) = app_state();
        let snapshot = state.snapshot();
        assert_eq!(snapshot.devices.len(), 2);
        assert!(snapshot.devices.iter().all(|d| d.state.is_none()));
        assert_eq!(snapshot.settings.preset, ScanPreset::Balanced);
        assert_eq!(snapshot.settings.scan_timeout, 60);
        assert!(!snapshot.scanning);
    }

    #[test]
    fn checks_the_api_key() {
        let (state, _rx, _dir) = app_state();
        assert!(state.check_key("secret"));
        assert!(!state.check_key("secre"));
        assert!(!state.check_key("secreT"));
        assert!(!state.check_key(""));
    }

    #[test]
    fn mark_home_updates_and_notifies() {
        let (state, _rx, _dir) = app_state();
        let mut events = state.subscribe();

        state.mark_home("AA:BB:CC:DD:EE:01", Some("Phone".into()), -60, Utc::now());

        match events.try_recv().unwrap() {
            Event::DeviceUpdate { device } => {
                assert_eq!(device.state, Some(HomeState::Home));
                assert_eq!(device.name.as_deref(), Some("Phone"));
                assert_eq!(device.rssi, Some(-60));
                assert!(device.last_seen.is_some());
            }
            other => panic!("unexpected event {other:?}"),
        }
    }

    #[test]
    fn a_missing_name_does_not_erase_the_known_one() {
        let (state, _rx, _dir) = app_state();
        state.mark_home("AA:BB:CC:DD:EE:02", None, -70, Utc::now());
        let device = &state.snapshot().devices[1];
        assert_eq!(device.name.as_deref(), Some("Watch"));
    }

    #[test]
    fn not_home_is_only_pushed_on_change() {
        let (state, _rx, _dir) = app_state();
        let mut events = state.subscribe();

        state.mark_not_home("AA:BB:CC:DD:EE:01");
        assert!(matches!(
            events.try_recv().unwrap(),
            Event::DeviceUpdate { .. }
        ));

        state.mark_not_home("AA:BB:CC:DD:EE:01");
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn unknown_devices_are_ignored() {
        let (state, _rx, _dir) = app_state();
        let mut events = state.subscribe();
        state.mark_home("00:00:00:00:00:00", None, -50, Utc::now());
        state.mark_not_home("00:00:00:00:00:00");
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn settings_are_validated_applied_and_persisted() {
        let (state, _rx, dir) = app_state();

        assert!(state.update_settings(None, Some(0)).is_err());
        assert!(state.update_settings(None, Some(3601)).is_err());
        assert_eq!(state.settings().scan_timeout, 60);

        let settings = state
            .update_settings(Some(ScanPreset::Often), Some(120))
            .unwrap();
        assert_eq!(settings.preset, ScanPreset::Often);
        assert_eq!(settings.scan_timeout, 120);

        let persisted = Store::open(dir.path()).unwrap().snapshot();
        assert_eq!(persisted.preset, Some(ScanPreset::Often));
        assert_eq!(persisted.scan_timeout, Some(120));
    }

    #[test]
    fn scanning_flag_notifies_only_on_change() {
        let (state, _rx, _dir) = app_state();
        let mut events = state.subscribe();
        state.set_scanning(true);
        state.set_scanning(true);
        assert_eq!(
            events.try_recv().unwrap(),
            Event::Scanning { scanning: true }
        );
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn scan_requests_are_queued() {
        let (state, mut rx, _dir) = app_state();
        state.request_scan(vec!["AA:BB:CC:DD:EE:01".into()], 30);
        let request = rx.try_recv().unwrap();
        assert_eq!(request.targets, vec!["AA:BB:CC:DD:EE:01".to_string()]);
        assert_eq!(request.timeout_secs, 30);

        state.request_scan(vec![], 30);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn persisted_settings_win_over_the_config() {
        let (state, _rx, dir) = app_state();
        state
            .update_settings(Some(ScanPreset::Rarely), Some(90))
            .unwrap();

        let config = Config::from_json(r#"{"devices_list": [], "api_key": "k"}"#).unwrap();
        let store = Store::open(dir.path()).unwrap();
        let (tx, _rx2) = mpsc::channel(1);
        let restarted = AppState::new(&config, store, tx, CancellationToken::new()).unwrap();
        assert_eq!(restarted.settings().preset, ScanPreset::Rarely);
        assert_eq!(restarted.settings().scan_timeout, 90);
    }
}
