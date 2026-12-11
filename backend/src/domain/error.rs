use serde_json::{json, Value};
use uuid::Uuid;

/// The single error type shared by all layers. The interface layer maps it to an HTTP
/// status and the uniform error envelope (NFR-018).
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{message}")]
    Validation { message: String, details: Option<Value> },
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("Some items do not have enough stock")]
    OutOfStock { variant_ids: Vec<Uuid> },
    #[error("Cannot change order status from {from} to {to}")]
    InvalidTransition { from: String, to: String },
    #[error("Too many requests, retry after {retry_after_secs} seconds")]
    RateLimited { retry_after_secs: u64 },
    #[error("Idempotency-Key was already used with a different request")]
    IdempotencyKeyReused,
    #[error("A request with this Idempotency-Key is still in progress")]
    RequestInProgress,
    #[error("Invalid signature")]
    InvalidSignature,
    #[error("{0}")]
    CouponInvalid(String),
    #[error("Only buyers with a delivered order containing this product can review it")]
    ReviewNotAllowed,
    #[error("Account is disabled")]
    AccountDisabled,
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn validation(message: impl Into<String>) -> Self {
        AppError::Validation { message: message.into(), details: None }
    }

    pub fn field(field: &str, reason: &str) -> Self {
        AppError::Validation {
            message: format!("{field}: {reason}"),
            details: Some(json!({ "field": field, "reason": reason })),
        }
    }

    pub fn not_found(what: &str) -> Self {
        AppError::NotFound(format!("{what} not found"))
    }

    pub fn forbidden() -> Self {
        AppError::Forbidden("You do not have permission to perform this action".into())
    }

    pub fn code(&self) -> &'static str {
        match self {
            AppError::Validation { .. } => "VALIDATION_FAILED",
            AppError::Unauthorized(_) => "UNAUTHORIZED",
            AppError::Forbidden(_) => "FORBIDDEN",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Conflict(_) => "CONFLICT",
            AppError::OutOfStock { .. } => "OUT_OF_STOCK",
            AppError::InvalidTransition { .. } => "INVALID_STATE_TRANSITION",
            AppError::RateLimited { .. } => "RATE_LIMITED",
            AppError::IdempotencyKeyReused => "IDEMPOTENCY_KEY_REUSED",
            AppError::RequestInProgress => "REQUEST_IN_PROGRESS",
            AppError::InvalidSignature => "INVALID_SIGNATURE",
            AppError::CouponInvalid(_) => "COUPON_INVALID",
            AppError::ReviewNotAllowed => "REVIEW_NOT_ALLOWED",
            AppError::AccountDisabled => "ACCOUNT_DISABLED",
            AppError::Unavailable(_) => "SERVICE_UNAVAILABLE",
            AppError::Internal(_) => "INTERNAL",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_error_carries_details() {
        let err = AppError::field("email", "must be valid");
        assert_eq!(err.code(), "VALIDATION_FAILED");
        match err {
            AppError::Validation { details: Some(d), .. } => assert_eq!(d["field"], "email"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn every_variant_has_a_code() {
        let errors = [
            AppError::validation("x"),
            AppError::Unauthorized("x".into()),
            AppError::forbidden(),
            AppError::not_found("x"),
            AppError::Conflict("x".into()),
            AppError::OutOfStock { variant_ids: vec![] },
            AppError::InvalidTransition { from: "A".into(), to: "B".into() },
            AppError::RateLimited { retry_after_secs: 1 },
            AppError::IdempotencyKeyReused,
            AppError::RequestInProgress,
            AppError::InvalidSignature,
            AppError::CouponInvalid("x".into()),
            AppError::ReviewNotAllowed,
            AppError::AccountDisabled,
            AppError::Unavailable("x".into()),
            AppError::Internal("x".into()),
        ];
        for e in errors {
            assert!(!e.code().is_empty());
        }
    }
}
