//! `Idempotency-Key` handling for order and payment POSTs (NFR-012, ADR-0004): a repeated
//! request with the same key and body returns the original response without re-running.

use std::future::Future;

use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::error::ApiError;
use super::state::AppState;
use crate::domain::common::{IdempotencyBegin, IdempotencyState};
use crate::domain::error::{AppError, AppResult};
use crate::domain::user::Actor;

pub const HEADER: &str = "idempotency-key";
pub const REPLAY_HEADER: &str = "idempotent-replayed";

pub struct IdempotentRequest<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub body: &'a [u8],
    pub required: bool,
    pub success: StatusCode,
}

fn read_key(headers: &HeaderMap, required: bool) -> Result<Option<String>, ApiError> {
    let Some(raw) = headers.get(HEADER) else {
        return if required { Err(ApiError::bad_request("The Idempotency-Key header is required")) } else { Ok(None) };
    };
    let key = raw.to_str().map(str::trim).unwrap_or_default();
    let valid = (8..=255).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic());
    if !valid {
        return Err(ApiError::bad_request("Idempotency-Key must be 8-255 printable ASCII characters"));
    }
    Ok(Some(key.to_string()))
}

fn fingerprint(method: &str, path: &str, body: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(method.as_bytes());
    hasher.update([0]);
    hasher.update(path.as_bytes());
    hasher.update([0]);
    hasher.update(body);
    hasher.finalize().to_vec()
}

fn json_response(status: StatusCode, body: Value, replayed: bool) -> Response {
    let mut response = (status, Json(body)).into_response();
    if replayed {
        response.headers_mut().insert(REPLAY_HEADER, HeaderValue::from_static("true"));
    }
    response
}

/// Runs `operation` at most once per (user, key). Errors release the key so the client can retry.
pub async fn run<T, F, Fut>(
    state: &AppState,
    actor: &Actor,
    headers: &HeaderMap,
    request: IdempotentRequest<'_>,
    operation: F,
) -> Result<Response, ApiError>
where
    T: Serialize,
    F: FnOnce() -> Fut,
    Fut: Future<Output = AppResult<T>>,
{
    let to_value = |value: T| serde_json::to_value(value).map_err(|e| ApiError::from(AppError::Internal(e.to_string())));
    let Some(key) = read_key(headers, request.required)? else {
        let value = to_value(operation().await?)?;
        return Ok(json_response(request.success, value, false));
    };

    let begin = IdempotencyBegin {
        user_id: actor.id,
        key: key.clone(),
        method: request.method.to_string(),
        path: request.path.to_string(),
        request_hash: fingerprint(request.method, request.path, request.body),
    };
    match state.idempotency.begin(&begin).await? {
        IdempotencyState::Replay { status, body } => {
            Ok(json_response(StatusCode::from_u16(status).unwrap_or(StatusCode::OK), body, true))
        }
        IdempotencyState::Mismatch => Err(AppError::IdempotencyKeyReused.into()),
        IdempotencyState::InProgress => Err(AppError::RequestInProgress.into()),
        IdempotencyState::Started => match operation().await {
            Ok(value) => {
                let value = to_value(value)?;
                if let Err(err) = state.idempotency.complete(actor.id, &key, request.success.as_u16(), &value).await {
                    // The operation succeeded; a failed bookkeeping write must not turn it into an error.
                    tracing::error!(error = %err, "failed to store idempotent response");
                }
                Ok(json_response(request.success, value, false))
            }
            Err(err) => {
                if let Err(release_err) = state.idempotency.release(actor.id, &key).await {
                    tracing::error!(error = %release_err, "failed to release idempotency key");
                }
                Err(err.into())
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_rules() {
        let mut headers = HeaderMap::new();
        assert!(read_key(&headers, true).is_err());
        assert_eq!(read_key(&headers, false).unwrap(), None);
        headers.insert(HEADER, HeaderValue::from_static("short"));
        assert!(read_key(&headers, false).is_err());
        headers.insert(HEADER, HeaderValue::from_static("8f14e45f-ceea-467a-9575-3f1d9f2b7c21"));
        assert_eq!(read_key(&headers, true).unwrap().as_deref(), Some("8f14e45f-ceea-467a-9575-3f1d9f2b7c21"));
    }

    #[test]
    fn fingerprint_depends_on_every_part() {
        let base = fingerprint("POST", "/api/v1/orders", b"{}");
        assert_ne!(base, fingerprint("POST", "/api/v1/orders", b"{\"a\":1}"));
        assert_ne!(base, fingerprint("POST", "/api/v1/orders/x/cancel", b"{}"));
        assert_eq!(base, fingerprint("POST", "/api/v1/orders", b"{}"));
    }
}
