use std::collections::HashSet;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::model::{
    parse_address, ScanPreset, DEFAULT_SCAN_TIMEOUT, MAX_SCAN_TIMEOUT, MIN_SCAN_TIMEOUT,
};

pub const DEFAULT_HTTP_PORT: u16 = 8099;
pub const DEFAULT_SERVICE_NAME: &str = "Bluetooth Presence Service";

#[derive(Debug, Deserialize)]
struct RawConfig {
    #[serde(default)]
    devices_list: Vec<RawDevice>,
    scan_timeout: Option<u32>,
    automatic_scan_preset: Option<String>,
    http_port: Option<u16>,
    api_key: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawDevice {
    Address(String),
    Full {
        address: String,
        name: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceConfig {
    pub address: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub devices: Vec<DeviceConfig>,
    pub scan_timeout: u32,
    pub preset: ScanPreset,
    pub http_port: u16,
    pub api_key: Option<String>,
    pub name: String,
    pub data_dir: PathBuf,
}

impl Config {
    /// Parses `config.json`. Unknown keys (such as the old `mqtt_*` ones) are ignored.
    pub fn from_json(json: &str) -> Result<Config> {
        let raw: RawConfig = serde_json::from_str(json).context("invalid config JSON")?;

        let mut seen = HashSet::new();
        let mut devices = Vec::new();
        for entry in raw.devices_list {
            let (address, name) = match entry {
                RawDevice::Address(address) => (address, None),
                RawDevice::Full { address, name } => (address, name),
            };
            let Some(address) = parse_address(&address) else {
                bail!("invalid device address in devices_list: {address:?}");
            };
            if seen.insert(address.clone()) {
                let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
                devices.push(DeviceConfig { address, name });
            }
        }

        let scan_timeout = raw.scan_timeout.unwrap_or(DEFAULT_SCAN_TIMEOUT);
        if !(MIN_SCAN_TIMEOUT..=MAX_SCAN_TIMEOUT).contains(&scan_timeout) {
            bail!("scan_timeout must be between {MIN_SCAN_TIMEOUT} and {MAX_SCAN_TIMEOUT} seconds");
        }

        let preset = match raw.automatic_scan_preset {
            None => ScanPreset::default(),
            Some(value) => ScanPreset::parse(&value)
                .with_context(|| format!("invalid automatic_scan_preset: {value:?}"))?,
        };

        Ok(Config {
            devices,
            scan_timeout,
            preset,
            http_port: raw.http_port.unwrap_or(DEFAULT_HTTP_PORT),
            api_key: raw
                .api_key
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty()),
            name: raw
                .name
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| DEFAULT_SERVICE_NAME.to_string()),
            data_dir: PathBuf::from("."),
        })
    }

    /// Loads the config file and applies environment overrides:
    /// `BT_CONFIG` (path, default `config.json`), `BT_DATA_DIR`, `BT_HTTP_PORT`, `BT_API_KEY`.
    pub fn load_from_env() -> Result<Config> {
        let path = std::env::var("BT_CONFIG").unwrap_or_else(|_| "config.json".to_string());
        let json = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read config file {path}"))?;
        let mut config = Config::from_json(&json).with_context(|| format!("in {path}"))?;

        if let Ok(dir) = std::env::var("BT_DATA_DIR") {
            if !dir.is_empty() {
                config.data_dir = PathBuf::from(dir);
            }
        }
        if let Ok(port) = std::env::var("BT_HTTP_PORT") {
            config.http_port = port
                .parse()
                .with_context(|| format!("invalid BT_HTTP_PORT: {port:?}"))?;
        }
        if let Ok(key) = std::env::var("BT_API_KEY") {
            let key = key.trim().to_string();
            if !key.is_empty() {
                config.api_key = Some(key);
            }
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strings_and_objects() {
        let config = Config::from_json(
            r#"{
                "devices_list": [
                    "ac:df:a1:c3:80:e3",
                    {"address": "12:34:56:78:90:AB", "name": "Phone"}
                ],
                "scan_timeout": 600,
                "automatic_scan_preset": "often",
                "http_port": 9000,
                "api_key": " secret ",
                "name": "Home"
            }"#,
        )
        .unwrap();
        assert_eq!(config.devices.len(), 2);
        assert_eq!(config.devices[0].address, "AC:DF:A1:C3:80:E3");
        assert_eq!(config.devices[0].name, None);
        assert_eq!(config.devices[1].name.as_deref(), Some("Phone"));
        assert_eq!(config.scan_timeout, 600);
        assert_eq!(config.preset, ScanPreset::Often);
        assert_eq!(config.http_port, 9000);
        assert_eq!(config.api_key.as_deref(), Some("secret"));
        assert_eq!(config.name, "Home");
    }

    #[test]
    fn applies_defaults_and_ignores_legacy_mqtt_keys() {
        let config = Config::from_json(
            r#"{
                "devices_list": ["AC:DF:A1:C3:80:E3"],
                "mqtt_host": "localhost",
                "mqtt_port": 1883,
                "mqtt_username": "u",
                "mqtt_password": "p"
            }"#,
        )
        .unwrap();
        assert_eq!(config.scan_timeout, DEFAULT_SCAN_TIMEOUT);
        assert_eq!(config.preset, ScanPreset::Balanced);
        assert_eq!(config.http_port, DEFAULT_HTTP_PORT);
        assert_eq!(config.api_key, None);
        assert_eq!(config.name, DEFAULT_SERVICE_NAME);
    }

    #[test]
    fn deduplicates_devices() {
        let config =
            Config::from_json(r#"{"devices_list": ["AC:DF:A1:C3:80:E3", "ac:df:a1:c3:80:e3"]}"#)
                .unwrap();
        assert_eq!(config.devices.len(), 1);
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(Config::from_json(r#"{"devices_list": ["nope"]}"#).is_err());
        assert!(Config::from_json(r#"{"devices_list": [], "scan_timeout": 0}"#).is_err());
        assert!(Config::from_json(r#"{"devices_list": [], "scan_timeout": 99999}"#).is_err());
        assert!(
            Config::from_json(r#"{"devices_list": [], "automatic_scan_preset": "x"}"#).is_err()
        );
        assert!(Config::from_json("not json").is_err());
    }
}
