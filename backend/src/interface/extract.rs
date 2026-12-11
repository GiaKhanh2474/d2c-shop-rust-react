//! Request extractors: bearer authentication, client IP, and JSON / query parsing that reports
//! failures in the error envelope.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use serde::de::DeserializeOwned;

use super::error::ApiError;
use super::state::AppState;
use crate::domain::error::AppError;
use crate::domain::user::Actor;

/// Client IP: `X-Real-IP` from nginx when `TRUST_PROXY` is on, otherwise the socket peer.
pub fn client_ip(parts: &Parts, trust_proxy: bool) -> Option<String> {
    if trust_proxy {
        if let Some(ip) = parts.headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
            let ip = ip.trim();
            if ip.parse::<std::net::IpAddr>().is_ok() {
                return Some(ip.to_string());
            }
        }
    }
    parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string())
}

pub struct ClientIp(pub Option<String>);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        Ok(ClientIp(client_ip(parts, state.settings.trust_proxy)))
    }
}

/// The authenticated caller (Bearer access token). Every protected handler takes this, and the
/// application service then checks the role (FR-006).
pub struct AuthUser(pub Actor);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| AppError::Unauthorized("Authentication required".into()))?;
        let claims = state.signer.verify(token)?;
        Ok(AuthUser(Actor { id: claims.user_id, role: claims.role, ip: client_ip(parts, state.settings.trust_proxy) }))
    }
}

/// Query string parsing with envelope errors.
pub struct ApiQuery<T>(pub T);

impl<T: DeserializeOwned + Send> FromRequestParts<AppState> for ApiQuery<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &AppState) -> Result<Self, Self::Rejection> {
        let query = parts.uri.query().unwrap_or_default();
        serde_urlencoded::from_str(query)
            .map(ApiQuery)
            .map_err(|e| ApiError::bad_request(format!("Invalid query parameters: {e}")))
    }
}

/// Parses a JSON body that was read as raw bytes (needed to fingerprint idempotent requests).
pub fn parse_json<T: DeserializeOwned>(body: &[u8]) -> Result<T, ApiError> {
    if body.is_empty() {
        return serde_json::from_slice(b"{}").map_err(|e| ApiError::bad_request(format!("Request body is required: {e}")));
    }
    serde_json::from_slice(body).map_err(|e| {
        if e.is_data() {
            ApiError::from(AppError::validation(format!("Invalid request body: {e}")))
        } else {
            ApiError::bad_request(format!("Malformed JSON: {e}"))
        }
    })
}
