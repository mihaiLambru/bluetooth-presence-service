//! BLE presence scanner for Home Assistant.
//!
//! The binary wires these modules together; they are a library so that the API
//! and the scan engine can be tested without Bluetooth hardware.

pub mod api;
#[cfg(feature = "bluetooth")]
pub mod bluer_backend;
pub mod config;
pub mod mdns;
pub mod model;
pub mod names;
pub mod scanner;
pub mod scheduler;
pub mod state;
pub mod store;
