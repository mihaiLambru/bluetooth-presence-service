//! HTTP API consumed by the Home Assistant integration.
//!
//! * `GET  /api/v1/info`                       service id and version (no auth)
//! * `GET  /api/v1/state`                      full snapshot
//! * `POST /api/v1/scan`                       scan every device
//! * `POST /api/v1/devices/:address/scan`      scan one device
//! * `PUT  /api/v1/settings`                   change preset and/or scan timeout
//! * `GET  /api/v1/ws`                         WebSocket with live events
//!
//! Everything except `/info` needs `Authorization: Bearer <api key>`.

mod auth;
mod rest;
mod ws;

use std::sync::Arc;

use axum::middleware;
use axum::routing::{get, post, put};
use axum::Router;

use crate::state::AppState;

pub fn router(state: Arc<AppState>) -> Router {
    let protected = Router::new()
        .route("/state", get(rest::get_state))
        .route("/scan", post(rest::scan_all))
        .route("/devices/:address/scan", post(rest::scan_device))
        .route("/settings", put(rest::put_settings))
        .route("/ws", get(ws::handler))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_key,
        ));

    Router::new()
        .route("/api/v1/info", get(rest::info))
        .nest("/api/v1", protected)
        .with_state(state)
}
