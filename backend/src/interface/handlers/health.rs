use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::interface::error::ApiError;
use crate::interface::state::AppState;

/// Liveness: the process is up (NFR-010).
pub async fn live() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// Readiness: PostgreSQL and Redis answer. nginx and Docker use it to route around a bad replica.
pub async fn ready(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state.health.ready().await?;
    Ok(Json(json!({ "status": "ready" })))
}
