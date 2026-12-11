//! Payment start and gateway webhooks (FR-050..054).

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::domain::ports::HeaderPairs;
use crate::interface::error::ApiError;
use crate::interface::extract::{ApiQuery, AuthUser};
use crate::interface::idempotency::{self, IdempotentRequest};
use crate::interface::state::AppState;

pub async fn start(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(order_id): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let path = format!("/api/v1/orders/{order_id}/payments");
    let request = IdempotentRequest { method: "POST", path: &path, body: &body, required: false, success: StatusCode::CREATED };
    idempotency::run(&state, &actor, &headers, request, || state.payments.start(&actor, order_id)).await
}

fn header_pairs(headers: &HeaderMap) -> HeaderPairs {
    headers
        .iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|v| (name.as_str().to_ascii_lowercase(), v.to_string())))
        .collect()
}

/// Gateway → backend. The signature is verified before anything is read or written; an invalid
/// one is 401. Duplicates are acknowledged with 200 so the gateway stops retrying.
pub async fn webhook(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let outcome = state.payments.handle_webhook(&provider, &header_pairs(&headers), query.as_deref().unwrap_or(""), &body).await?;
    if provider == "vnpay" {
        // VNPay expects this exact acknowledgement shape from the IPN endpoint.
        return Ok(Json(json!({ "RspCode": "00", "Message": "Confirm Success" })).into_response());
    }
    Ok(Json(json!({ "received": true, "outcome": format!("{outcome:?}") })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct FakeCompleteParams {
    #[serde(default)]
    pub result: Option<String>,
}

/// Local fake gateway only (registered when PAYMENT_PROVIDER=fake): signs and processes a
/// webhook exactly as a real gateway would, then sends the buyer back to the SPA over HTTPS.
pub async fn fake_complete(
    State(state): State<AppState>,
    Path(payment_id): Path<Uuid>,
    ApiQuery(params): ApiQuery<FakeCompleteParams>,
) -> Result<Response, ApiError> {
    let success = params.result.as_deref() != Some("fail");
    let order_id = state.payments.complete_fake(payment_id, success).await?;
    let outcome = if success { "success" } else { "fail" };
    let target = format!("{}/account/orders/{order_id}?payment={outcome}", state.settings.frontend_url);
    Ok(Redirect::to(&target).into_response())
}
