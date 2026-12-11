//! The single error envelope `{ "error": { code, message, details, request_id } }` (NFR-018).

use axum::body::{to_bytes, Body};
use axum::extract::Request;
use axum::http::header::{CONTENT_TYPE, RETRY_AFTER};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::domain::error::AppError;

tokio::task_local! {
    static REQUEST_ID: String;
}

pub const REQUEST_ID_HEADER: &str = "x-request-id";

fn current_request_id() -> String {
    REQUEST_ID.try_with(Clone::clone).unwrap_or_default()
}

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub details: Option<Value>,
    pub retry_after: Option<u64>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self { status, code, message: message.into(), details: None, retry_after: None }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "VALIDATION_FAILED", message)
    }
}

impl From<AppError> for ApiError {
    fn from(err: AppError) -> Self {
        let code = err.code();
        let (status, details, retry_after) = match &err {
            AppError::Validation { details, .. } => (StatusCode::UNPROCESSABLE_ENTITY, details.clone(), None),
            AppError::Unauthorized(_) | AppError::InvalidSignature => (StatusCode::UNAUTHORIZED, None, None),
            AppError::Forbidden(_) | AppError::ReviewNotAllowed | AppError::AccountDisabled => (StatusCode::FORBIDDEN, None, None),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, None, None),
            AppError::Conflict(_) | AppError::RequestInProgress => (StatusCode::CONFLICT, None, None),
            AppError::OutOfStock { variant_ids } => (StatusCode::CONFLICT, Some(json!({ "variant_ids": variant_ids })), None),
            AppError::InvalidTransition { from, to } => (StatusCode::CONFLICT, Some(json!({ "from": from, "to": to })), None),
            AppError::RateLimited { retry_after_secs } => {
                (StatusCode::TOO_MANY_REQUESTS, Some(json!({ "retry_after_secs": retry_after_secs })), Some(*retry_after_secs))
            }
            AppError::IdempotencyKeyReused | AppError::CouponInvalid(_) => (StatusCode::UNPROCESSABLE_ENTITY, None, None),
            AppError::Unavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, None, None),
            AppError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, None, None),
        };
        // Internal details are logged, never returned to the client.
        let message = match &err {
            AppError::Internal(detail) => {
                tracing::error!(error = %detail, "internal error");
                "An unexpected error occurred".to_string()
            }
            AppError::Unavailable(detail) => {
                tracing::warn!(error = %detail, "dependency unavailable");
                "The service is temporarily unavailable, please retry".to_string()
            }
            other => other.to_string(),
        };
        Self { status, code, message, details, retry_after }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({
            "error": {
                "code": self.code,
                "message": self.message,
                "details": self.details,
                "request_id": current_request_id(),
            }
        });
        let mut response = (self.status, Json(body)).into_response();
        if let Some(secs) = self.retry_after {
            if let Ok(value) = HeaderValue::from_str(&secs.to_string()) {
                response.headers_mut().insert(RETRY_AFTER, value);
            }
        }
        response
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        ApiError::from(self).into_response()
    }
}

fn code_for_status(status: StatusCode) -> &'static str {
    match status {
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY | StatusCode::PAYLOAD_TOO_LARGE
        | StatusCode::UNSUPPORTED_MEDIA_TYPE => "VALIDATION_FAILED",
        StatusCode::UNAUTHORIZED => "UNAUTHORIZED",
        StatusCode::FORBIDDEN => "FORBIDDEN",
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => "NOT_FOUND",
        StatusCode::TOO_MANY_REQUESTS => "RATE_LIMITED",
        StatusCode::SERVICE_UNAVAILABLE | StatusCode::REQUEST_TIMEOUT | StatusCode::GATEWAY_TIMEOUT => "SERVICE_UNAVAILABLE",
        _ => "INTERNAL",
    }
}

/// Runs the request inside a request-id scope and rewrites any non-JSON error produced by
/// axum or tower (bad JSON, 404/405 routes, body limit, timeout) into the envelope.
pub async fn envelope(request: Request, next: Next) -> Response {
    let request_id = request
        .headers()
        .get(REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .unwrap_or_default();
    let response = REQUEST_ID.scope(request_id.clone(), next.run(request)).await;
    let status = response.status();
    let is_json =
        response.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/json"));
    if !status.is_client_error() && !status.is_server_error() || is_json {
        return response;
    }
    let (parts, body) = response.into_parts();
    let text = to_bytes(body, 16 * 1024).await.ok().and_then(|b| String::from_utf8(b.to_vec()).ok()).unwrap_or_default();
    let message = match text.trim() {
        "" => status.canonical_reason().unwrap_or("Error").to_string(),
        t => t.to_string(),
    };
    let body = json!({ "error": { "code": code_for_status(status), "message": message, "details": null, "request_id": request_id } });
    let mut rebuilt = Response::from_parts(parts, Body::from(body.to_string()));
    rebuilt.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    rebuilt.headers_mut().remove(axum::http::header::CONTENT_LENGTH);
    rebuilt
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn status_mapping() {
        let cases = [
            (AppError::validation("x"), StatusCode::UNPROCESSABLE_ENTITY),
            (AppError::Unauthorized("x".into()), StatusCode::UNAUTHORIZED),
            (AppError::InvalidSignature, StatusCode::UNAUTHORIZED),
            (AppError::forbidden(), StatusCode::FORBIDDEN),
            (AppError::not_found("x"), StatusCode::NOT_FOUND),
            (AppError::OutOfStock { variant_ids: vec![Uuid::nil()] }, StatusCode::CONFLICT),
            (AppError::RateLimited { retry_after_secs: 7 }, StatusCode::TOO_MANY_REQUESTS),
            (AppError::IdempotencyKeyReused, StatusCode::UNPROCESSABLE_ENTITY),
            (AppError::RequestInProgress, StatusCode::CONFLICT),
            (AppError::Unavailable("redis".into()), StatusCode::SERVICE_UNAVAILABLE),
            (AppError::Internal("secret detail".into()), StatusCode::INTERNAL_SERVER_ERROR),
        ];
        for (err, status) in cases {
            assert_eq!(ApiError::from(err).status, status);
        }
        let internal = ApiError::from(AppError::Internal("db password=x".into()));
        assert!(!internal.message.contains("password"), "internal details must not leak");
        let limited = ApiError::from(AppError::RateLimited { retry_after_secs: 7 });
        assert_eq!(limited.retry_after, Some(7));
    }
}
