//! Checkout and orders (FR-033..045). State-changing POSTs accept `Idempotency-Key`; placing an
//! order requires it.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use uuid::Uuid;

use super::PageParams;
use crate::domain::error::AppError;
use crate::domain::order::OrderStatus;
use crate::interface::error::ApiError;
use crate::interface::extract::{parse_json, ApiQuery, AuthUser};
use crate::interface::idempotency::{self, IdempotentRequest};
use crate::interface::state::AppState;

const CHECKOUT_LIMIT: u32 = 10;
const CHECKOUT_WINDOW_MS: u64 = 60_000;

#[derive(Debug, Deserialize)]
pub struct CheckoutBody {
    pub address_id: Uuid,
    #[serde(default)]
    pub coupon_code: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct CancelBody {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StatusBody {
    pub status: OrderStatus,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OrderListParams {
    pub status: Option<OrderStatus>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

pub async fn quote(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(body): Json<CheckoutBody>,
) -> Result<Response, ApiError> {
    Ok(Json(state.checkout.quote(&actor, body.address_id, body.coupon_code).await?).into_response())
}

pub async fn place_order(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    // Fails open: checkout stays available if Redis is down (ADR-0005); row locks still prevent oversell.
    match state.limiter.check(&format!("rl:checkout:{}", actor.id), CHECKOUT_LIMIT, CHECKOUT_WINDOW_MS).await {
        Err(AppError::Unavailable(detail)) => tracing::warn!(%detail, "checkout rate limiter unavailable; allowing request"),
        other => other?,
    }
    let input: CheckoutBody = parse_json(&body)?;
    let request =
        IdempotentRequest { method: "POST", path: "/api/v1/orders", body: &body, required: true, success: StatusCode::CREATED };
    idempotency::run(&state, &actor, &headers, request, || state.checkout.place_order(&actor, input.address_id, input.coupon_code))
        .await
}

pub async fn list(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    ApiQuery(p): ApiQuery<OrderListParams>,
) -> Result<Response, ApiError> {
    let page = PageParams { page: p.page, page_size: p.page_size }.request()?;
    Ok(Json(state.orders.list(&actor, p.status, page).await?).into_response())
}

pub async fn get(State(state): State<AppState>, AuthUser(actor): AuthUser, Path(id): Path<Uuid>) -> Result<Response, ApiError> {
    Ok(Json(state.orders.get(&actor, id).await?).into_response())
}

pub async fn cancel(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let input: CancelBody = parse_json(&body)?;
    let path = format!("/api/v1/orders/{id}/cancel");
    let request = IdempotentRequest { method: "POST", path: &path, body: &body, required: false, success: StatusCode::OK };
    idempotency::run(&state, &actor, &headers, request, || state.orders.cancel(&actor, id, input.reason)).await
}

pub async fn advance(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let input: StatusBody = parse_json(&body)?;
    let path = format!("/api/v1/orders/{id}/status");
    let request = IdempotentRequest { method: "POST", path: &path, body: &body, required: false, success: StatusCode::OK };
    idempotency::run(&state, &actor, &headers, request, || state.orders.advance(&actor, id, input.status, input.note)).await
}
