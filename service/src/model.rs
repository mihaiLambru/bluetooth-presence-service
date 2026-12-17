use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const DEFAULT_SCAN_TIMEOUT: u32 = 60;
pub const MIN_SCAN_TIMEOUT: u32 = 1;
pub const MAX_SCAN_TIMEOUT: u32 = 3600;
/// Timeout used by scans started by the scheduler (not by a user).
pub const AUTOMATIC_SCAN_TIMEOUT: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeState {
    Home,
    NotHome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ScanPreset {
    Often,
    #[default]
    Balanced,
    Rarely,
    Never,
    Continuous,
}

impl ScanPreset {
    pub const ALL: [ScanPreset; 5] = [
        ScanPreset::Often,
        ScanPreset::Balanced,
        ScanPreset::Rarely,
        ScanPreset::Never,
        ScanPreset::Continuous,
    ];

    /// Seconds between automatic scans. `None` disables automatic scanning,
    /// `Some(0)` means "scan back to back".
    pub fn interval_secs(self) -> Option<u64> {
        match self {
            ScanPreset::Often => Some(30),
            ScanPreset::Balanced => Some(600),
            ScanPreset::Rarely => Some(3600),
            ScanPreset::Never => None,
            ScanPreset::Continuous => Some(0),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ScanPreset::Often => "often",
            ScanPreset::Balanced => "balanced",
            ScanPreset::Rarely => "rarely",
            ScanPreset::Never => "never",
            ScanPreset::Continuous => "continuous",
        }
    }

    pub fn parse(value: &str) -> Option<ScanPreset> {
        ScanPreset::ALL.into_iter().find(|p| p.as_str() == value)
    }
}

/// Returns the canonical (upper case) form of a MAC address, or `None` if the
/// value is not six colon separated hex pairs.
pub fn parse_address(value: &str) -> Option<String> {
    let upper = value.trim().to_uppercase();
    let parts: Vec<&str> = upper.split(':').collect();
    let valid = parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()));
    valid.then_some(upper)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub address: String,
    pub name: Option<String>,
    pub state: Option<HomeState>,
    pub rssi: Option<i16>,
    pub last_seen: Option<DateTime<Utc>>,
}

impl Device {
    pub fn new(address: String, name: Option<String>) -> Self {
        Device {
            address,
            name,
            state: None,
            rssi: None,
            last_seen: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub preset: ScanPreset,
    pub scan_timeout: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingsView {
    pub preset: ScanPreset,
    pub presets: Vec<ScanPreset>,
    pub scan_timeout: u32,
}

impl From<Settings> for SettingsView {
    fn from(s: Settings) -> Self {
        SettingsView {
            preset: s.preset,
            presets: ScanPreset::ALL.to_vec(),
            scan_timeout: s.scan_timeout,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    pub devices: Vec<Device>,
    pub settings: SettingsView,
    pub scanning: bool,
}

/// Messages pushed to WebSocket clients, serialised as `{"type": "...", ...}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Snapshot(Snapshot),
    DeviceUpdate { device: Device },
    SettingsUpdate { settings: SettingsView },
    Scanning { scanning: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRequest {
    pub targets: Vec<String>,
    pub timeout_secs: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_intervals_match_the_python_service() {
        assert_eq!(ScanPreset::Often.interval_secs(), Some(30));
        assert_eq!(ScanPreset::Balanced.interval_secs(), Some(600));
        assert_eq!(ScanPreset::Rarely.interval_secs(), Some(3600));
        assert_eq!(ScanPreset::Never.interval_secs(), None);
        assert_eq!(ScanPreset::Continuous.interval_secs(), Some(0));
        assert_eq!(ScanPreset::default(), ScanPreset::Balanced);
    }

    #[test]
    fn preset_parse_round_trips() {
        for preset in ScanPreset::ALL {
            assert_eq!(ScanPreset::parse(preset.as_str()), Some(preset));
        }
        assert_eq!(ScanPreset::parse("sometimes"), None);
    }

    #[test]
    fn preset_serialises_lowercase() {
        assert_eq!(
            serde_json::to_string(&ScanPreset::Continuous).unwrap(),
            "\"continuous\""
        );
    }

    #[test]
    fn address_is_normalised_and_validated() {
        assert_eq!(
            parse_address(" ac:df:a1:c3:80:e3 ").as_deref(),
            Some("AC:DF:A1:C3:80:E3")
        );
        assert_eq!(parse_address("AC:DF:A1:C3:80"), None);
        assert_eq!(parse_address("AC:DF:A1:C3:80:ZZ"), None);
        assert_eq!(parse_address("ACDFA1C380E3"), None);
    }

    #[test]
    fn events_are_tagged() {
        let event = Event::Scanning { scanning: true };
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({"type": "scanning", "scanning": true})
        );
        let event = Event::DeviceUpdate {
            device: Device::new("AA:BB:CC:DD:EE:FF".into(), None),
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["type"], "device_update");
        assert_eq!(value["device"]["address"], "AA:BB:CC:DD:EE:FF");
    }
}
