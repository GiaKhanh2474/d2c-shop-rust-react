//! Cart (FR-030..032) and shipping addresses (FR-033).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use uuid::Uuid;

use crate::domain::order::AddressInput;
use crate::interface::error::ApiError;
use crate::interface::extract::AuthUser;
use crate::interface::state::AppState;

#[derive(Debug, Deserialize)]
pub struct AddItemBody {
    pub variant_id: Uuid,
    pub quantity: i32,
}

#[derive(Debug, Deserialize)]
pub struct QuantityBody {
    pub quantity: i32,
}

pub async fn cart(State(state): State<AppState>, AuthUser(actor): AuthUser) -> Result<Response, ApiError> {
    Ok(Json(state.cart.get(&actor).await?).into_response())
}

pub async fn add_item(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(body): Json<AddItemBody>,
) -> Result<Response, ApiError> {
    Ok(Json(state.cart.add(&actor, body.variant_id, body.quantity).await?).into_response())
}

pub async fn set_quantity(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<QuantityBody>,
) -> Result<Response, ApiError> {
    Ok(Json(state.cart.set_quantity(&actor, id, body.quantity).await?).into_response())
}

pub async fn remove_item(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    Ok(Json(state.cart.remove(&actor, id).await?).into_response())
}

pub async fn addresses(State(state): State<AppState>, AuthUser(actor): AuthUser) -> Result<Response, ApiError> {
    Ok(Json(state.addresses.list(&actor).await?).into_response())
}

pub async fn create_address(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(input): Json<AddressInput>,
) -> Result<Response, ApiError> {
    Ok((StatusCode::CREATED, Json(state.addresses.create(&actor, input).await?)).into_response())
}

pub async fn update_address(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<AddressInput>,
) -> Result<Response, ApiError> {
    Ok(Json(state.addresses.update(&actor, id, input).await?).into_response())
}

pub async fn delete_address(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    state.addresses.delete(&actor, id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
