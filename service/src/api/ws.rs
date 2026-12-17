use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use serde::Serialize;
use tokio::sync::broadcast::error::RecvError;
use tracing::{debug, warn};

use crate::model::Event;
use crate::state::AppState;

pub async fn handler(State(state): State<Arc<AppState>>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| serve(socket, state))
}

/// Sends a snapshot, then every event, until the client leaves or the service stops.
async fn serve(mut socket: WebSocket, state: Arc<AppState>) {
    // Subscribe before taking the snapshot so no event can fall in between.
    let mut events = state.subscribe();
    if send_snapshot(&mut socket, &state).await.is_err() {
        return;
    }
    debug!("websocket client connected");

    loop {
        tokio::select! {
            _ = state.shutdown.cancelled() => break,
            event = events.recv() => match event {
                Ok(event) => {
                    if send_json(&mut socket, &event).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(missed)) => {
                    warn!("websocket client lagged by {missed} events, resending a snapshot");
                    if send_snapshot(&mut socket, &state).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            // Incoming frames are not used, but they must be read so pings are answered
            // and a closed connection is noticed.
            message = socket.recv() => match message {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            },
        }
    }
    debug!("websocket client disconnected");
}

async fn send_snapshot(socket: &mut WebSocket, state: &AppState) -> Result<(), axum::Error> {
    send_json(socket, &Event::Snapshot(state.snapshot())).await
}

async fn send_json<T: Serialize>(socket: &mut WebSocket, value: &T) -> Result<(), axum::Error> {
    // Serialising these plain structs cannot fail.
    let text = serde_json::to_string(value).expect("event serialisation");
    socket.send(Message::Text(text)).await
}
