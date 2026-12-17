use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::rest::ApiError;
use crate::state::AppState;

/// Rejects requests without a valid `Authorization: Bearer <api key>` header.
pub async fn require_key(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let authorised = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|token| state.check_key(token.trim()));

    if authorised {
        next.run(request).await
    } else {
        ApiError::unauthorized().into_response()
    }
}
