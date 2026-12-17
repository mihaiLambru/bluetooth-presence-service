use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::model::{parse_address, ScanPreset, Snapshot};
use crate::state::AppState;

pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    pub fn unauthorized() -> Self {
        ApiError {
            status: StatusCode::UNAUTHORIZED,
            message: "missing or invalid API key".to_string(),
        }
    }

    fn bad_request(message: impl Into<String>) -> Self {
        ApiError {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    fn not_found(message: impl Into<String>) -> Self {
        ApiError {
            status: StatusCode::NOT_FOUND,
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

fn accepted() -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::ACCEPTED, Json(json!({ "status": "accepted" })))
}

pub async fn info(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(json!({
        "id": state.id(),
        "name": state.name(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

pub async fn get_state(State(state): State<Arc<AppState>>) -> Json<Snapshot> {
    Json(state.snapshot())
}

pub async fn scan_all(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    state.request_scan(state.device_addresses(), state.settings().scan_timeout);
    accepted()
}

pub async fn scan_device(
    State(state): State<Arc<AppState>>,
    Path(address): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let address = parse_address(&address)
        .filter(|a| state.has_device(a))
        .ok_or_else(|| ApiError::not_found(format!("unknown device {address}")))?;
    state.request_scan(vec![address], state.settings().scan_timeout);
    Ok(accepted())
}

#[derive(Debug, Deserialize)]
pub struct SettingsUpdate {
    preset: Option<String>,
    // Signed so that out-of-range values are rejected by validation (400), not by the parser.
    scan_timeout: Option<i64>,
}

pub async fn put_settings(
    State(state): State<Arc<AppState>>,
    Json(update): Json<SettingsUpdate>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let preset = match update.preset {
        None => None,
        Some(value) => Some(
            ScanPreset::parse(&value)
                .ok_or_else(|| ApiError::bad_request(format!("invalid preset {value:?}")))?,
        ),
    };
    let scan_timeout = match update.scan_timeout {
        None => None,
        Some(value) => Some(u32::try_from(value).map_err(|_| {
            ApiError::bad_request("scan_timeout must be a positive number of seconds")
        })?),
    };

    let settings = state
        .update_settings(preset, scan_timeout)
        .map_err(ApiError::bad_request)?;
    Ok(Json(json!({
        "preset": settings.preset,
        "scan_timeout": settings.scan_timeout,
    })))
}
