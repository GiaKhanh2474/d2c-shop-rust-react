//! Admin endpoints (FR-010..015, FR-080). Every mutation is audited by the service layer.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use super::PageParams;
use crate::domain::admin::AuditQuery;
use crate::domain::common::clean_optional;
use crate::domain::order::CouponInput;
use crate::domain::user::{Role, UserQuery};
use crate::interface::error::ApiError;
use crate::interface::extract::{ApiQuery, AuthUser};
use crate::interface::state::AppState;

#[derive(Debug, Deserialize)]
pub struct UserListParams {
    pub q: Option<String>,
    pub role: Option<Role>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserBody {
    pub email: String,
    pub password: String,
    pub full_name: String,
    pub role: Role,
}

#[derive(Debug, Deserialize)]
pub struct StatusBody {
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct RoleBody {
    pub role: Role,
}

#[derive(Debug, Deserialize)]
pub struct AuditParams {
    pub actor_id: Option<Uuid>,
    pub action: Option<String>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct CategoryBody {
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

pub async fn dashboard(State(state): State<AppState>, AuthUser(actor): AuthUser) -> Result<Response, ApiError> {
    Ok(Json(state.orders.dashboard(&actor).await?).into_response())
}

pub async fn users(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    ApiQuery(p): ApiQuery<UserListParams>,
) -> Result<Response, ApiError> {
    let query = UserQuery { q: clean_optional(p.q), role: p.role, page: PageParams { page: p.page, page_size: p.page_size }.request()? };
    Ok(Json(state.admin.list_users(&actor, query).await?).into_response())
}

pub async fn create_user(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(body): Json<CreateUserBody>,
) -> Result<Response, ApiError> {
    let user = state.admin.create_user(&actor, &body.email, &body.password, &body.full_name, body.role).await?;
    Ok((StatusCode::CREATED, Json(user)).into_response())
}

pub async fn set_status(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<StatusBody>,
) -> Result<Response, ApiError> {
    Ok(Json(state.admin.set_active(&actor, id, body.is_active).await?).into_response())
}

pub async fn set_role(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<RoleBody>,
) -> Result<Response, ApiError> {
    Ok(Json(state.admin.set_role(&actor, id, body.role).await?).into_response())
}

pub async fn audit_logs(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    ApiQuery(p): ApiQuery<AuditParams>,
) -> Result<Response, ApiError> {
    let query = AuditQuery {
        actor_id: p.actor_id,
        action: clean_optional(p.action),
        from: p.from,
        to: p.to,
        page: PageParams { page: p.page, page_size: p.page_size }.request()?,
    };
    Ok(Json(state.admin.audit_logs(&actor, query).await?).into_response())
}

pub async fn create_category(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(body): Json<CategoryBody>,
) -> Result<Response, ApiError> {
    let category = state.catalog.create_category(&actor, &body.name, body.parent_id).await?;
    Ok((StatusCode::CREATED, Json(category)).into_response())
}

pub async fn coupons(State(state): State<AppState>, AuthUser(actor): AuthUser) -> Result<Response, ApiError> {
    Ok(Json(state.admin.coupons(&actor).await?).into_response())
}

pub async fn create_coupon(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(input): Json<CouponInput>,
) -> Result<Response, ApiError> {
    Ok((StatusCode::CREATED, Json(state.admin.create_coupon(&actor, input).await?)).into_response())
}
