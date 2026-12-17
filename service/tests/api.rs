//! End-to-end tests of the HTTP/WebSocket API, without Bluetooth hardware.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use bt_presence::api;
use bt_presence::config::Config;
use bt_presence::model::ScanRequest;
use bt_presence::state::AppState;
use bt_presence::store::Store;
use chrono::Utc;
use futures::StreamExt;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

const KEY: &str = "secret";
const PHONE: &str = "AA:BB:CC:DD:EE:01";

struct Harness {
    state: Arc<AppState>,
    scans: mpsc::Receiver<ScanRequest>,
    _dir: tempfile::TempDir,
}

fn harness() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let config = Config::from_json(
        r#"{
            "devices_list": ["AA:BB:CC:DD:EE:01", {"address": "AA:BB:CC:DD:EE:02", "name": "Watch"}],
            "scan_timeout": 45,
            "api_key": "secret"
        }"#,
    )
    .unwrap();
    let store = Store::open(dir.path()).unwrap();
    let (tx, scans) = mpsc::channel(4);
    let state = AppState::new(&config, store, tx, CancellationToken::new()).unwrap();
    Harness {
        state,
        scans,
        _dir: dir,
    }
}

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    key: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(key) = key {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {key}"));
    }
    let request = match body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();

    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}

#[tokio::test]
async fn info_is_public() {
    let h = harness();
    let app = api::router(h.state.clone());

    let (status, body) = call(&app, Method::GET, "/api/v1/info", None, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], h.state.id());
    assert!(body["version"].is_string());
}

#[tokio::test]
async fn protected_routes_need_the_api_key() {
    let h = harness();
    let app = api::router(h.state.clone());

    for key in [None, Some("wrong")] {
        let (status, body) = call(&app, Method::GET, "/api/v1/state", key, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body["error"].is_string());
    }
    let (status, _) = call(&app, Method::POST, "/api/v1/scan", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, Method::GET, "/api/v1/state", Some(KEY), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn state_lists_devices_and_settings() {
    let h = harness();
    let app = api::router(h.state.clone());

    let (_, body) = call(&app, Method::GET, "/api/v1/state", Some(KEY), None).await;

    assert_eq!(body["scanning"], false);
    assert_eq!(body["settings"]["preset"], "balanced");
    assert_eq!(body["settings"]["scan_timeout"], 45);
    assert_eq!(
        body["settings"]["presets"],
        json!(["often", "balanced", "rarely", "never", "continuous"])
    );
    assert_eq!(body["devices"][0]["address"], PHONE);
    assert_eq!(body["devices"][0]["state"], Value::Null);
    assert_eq!(body["devices"][1]["name"], "Watch");
}

#[tokio::test]
async fn scan_all_queues_every_device_with_the_configured_timeout() {
    let mut h = harness();
    let app = api::router(h.state.clone());

    let (status, _) = call(&app, Method::POST, "/api/v1/scan", Some(KEY), None).await;

    assert_eq!(status, StatusCode::ACCEPTED);
    let request = h.scans.try_recv().unwrap();
    assert_eq!(request.targets.len(), 2);
    assert_eq!(request.timeout_secs, 45);
}

#[tokio::test]
async fn scan_device_queues_only_that_device() {
    let mut h = harness();
    let app = api::router(h.state.clone());

    let (status, _) = call(
        &app,
        Method::POST,
        "/api/v1/devices/aa:bb:cc:dd:ee:01/scan",
        Some(KEY),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(h.scans.try_recv().unwrap().targets, vec![PHONE.to_string()]);
}

#[tokio::test]
async fn scan_device_rejects_unknown_addresses() {
    let mut h = harness();
    let app = api::router(h.state.clone());

    for address in ["00:00:00:00:00:00", "garbage"] {
        let uri = format!("/api/v1/devices/{address}/scan");
        let (status, _) = call(&app, Method::POST, &uri, Some(KEY), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert!(h.scans.try_recv().is_err());
}

#[tokio::test]
async fn settings_can_be_changed() {
    let h = harness();
    let app = api::router(h.state.clone());

    let (status, body) = call(
        &app,
        Method::PUT,
        "/api/v1/settings",
        Some(KEY),
        Some(json!({"preset": "often", "scan_timeout": 120})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"preset": "often", "scan_timeout": 120}));
    let (_, state) = call(&app, Method::GET, "/api/v1/state", Some(KEY), None).await;
    assert_eq!(state["settings"]["preset"], "often");
    assert_eq!(state["settings"]["scan_timeout"], 120);
}

#[tokio::test]
async fn invalid_settings_are_rejected_and_not_applied() {
    let h = harness();
    let app = api::router(h.state.clone());

    for body in [
        json!({"preset": "sometimes"}),
        json!({"scan_timeout": 0}),
        json!({"scan_timeout": -5}),
        json!({"scan_timeout": 3601}),
        json!({"preset": "often", "scan_timeout": 0}),
    ] {
        let (status, response) = call(
            &app,
            Method::PUT,
            "/api/v1/settings",
            Some(KEY),
            Some(body.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "body {body}");
        assert!(response["error"].is_string());
    }

    let (_, state) = call(&app, Method::GET, "/api/v1/state", Some(KEY), None).await;
    assert_eq!(state["settings"]["preset"], "balanced");
    assert_eq!(state["settings"]["scan_timeout"], 45);
}

async fn next_json<S>(socket: &mut S) -> Value
where
    S: futures::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let message = tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("timed out waiting for a websocket message")
        .expect("websocket closed")
        .expect("websocket error");
    serde_json::from_str(&message.into_text().unwrap()).unwrap()
}

#[tokio::test]
async fn websocket_sends_a_snapshot_and_then_events() {
    let h = harness();
    let app = api::router(h.state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let url = format!("ws://127.0.0.1:{port}/api/v1/ws");

    // Without the key the handshake is refused.
    let unauthenticated = url.clone().into_client_request().unwrap();
    assert!(tokio_tungstenite::connect_async(unauthenticated)
        .await
        .is_err());

    let mut request = url.into_client_request().unwrap();
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {KEY}").parse().unwrap(),
    );
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();

    let snapshot = next_json(&mut socket).await;
    assert_eq!(snapshot["type"], "snapshot");
    assert_eq!(snapshot["devices"].as_array().unwrap().len(), 2);
    assert_eq!(snapshot["settings"]["preset"], "balanced");

    h.state
        .mark_home(PHONE, Some("Phone".into()), -61, Utc::now());
    let update = next_json(&mut socket).await;
    assert_eq!(update["type"], "device_update");
    assert_eq!(update["device"]["address"], PHONE);
    assert_eq!(update["device"]["state"], "home");
    assert_eq!(update["device"]["rssi"], -61);

    h.state
        .update_settings(Some(bt_presence::model::ScanPreset::Never), None)
        .unwrap();
    let settings = next_json(&mut socket).await;
    assert_eq!(settings["type"], "settings_update");
    assert_eq!(settings["settings"]["preset"], "never");

    h.state.set_scanning(true);
    let scanning = next_json(&mut socket).await;
    assert_eq!(scanning, json!({"type": "scanning", "scanning": true}));
}
