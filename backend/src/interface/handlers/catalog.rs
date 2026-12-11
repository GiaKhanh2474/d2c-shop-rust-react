//! Public catalog (FR-020..027), reviews (FR-070..072) and seller product management.

use axum::extract::{Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use uuid::Uuid;

use super::PageParams;
use crate::domain::catalog::{ProductInput, ProductQuery, ProductSort, ProductStatus};
use crate::domain::error::AppError;
use crate::domain::review::ReviewInput;
use crate::interface::error::ApiError;
use crate::interface::extract::{ApiQuery, AuthUser};
use crate::interface::state::AppState;

/// Short shared caching for anonymous catalog reads; Redis is the main cache (NFR-015).
fn public_cache<T: IntoResponse>(body: T) -> Response {
    let mut response = body.into_response();
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("public, max-age=30"));
    response
}

#[derive(Debug, Deserialize)]
pub struct ProductParams {
    pub q: Option<String>,
    pub category: Option<String>,
    pub min_price: Option<i64>,
    pub max_price: Option<i64>,
    pub min_rating: Option<i16>,
    pub size: Option<String>,
    pub color: Option<String>,
    #[serde(default)]
    pub sort: ProductSort,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

pub async fn categories(State(state): State<AppState>) -> Result<Response, ApiError> {
    Ok(public_cache(Json(state.catalog.categories().await?)))
}

pub async fn products(State(state): State<AppState>, ApiQuery(p): ApiQuery<ProductParams>) -> Result<Response, ApiError> {
    let query = ProductQuery {
        q: p.q,
        category: p.category,
        min_price: p.min_price,
        max_price: p.max_price,
        min_rating: p.min_rating,
        size: p.size,
        color: p.color,
        sort: p.sort,
        page: PageParams { page: p.page, page_size: p.page_size }.request()?,
    };
    Ok(public_cache(Json(state.catalog.search(query).await?)))
}

pub async fn product(State(state): State<AppState>, Path(slug): Path<String>) -> Result<Response, ApiError> {
    Ok(public_cache(Json(state.catalog.product(&slug).await?)))
}

fn product_id(key: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(key).map_err(|_| AppError::not_found("product").into())
}

pub async fn reviews(
    State(state): State<AppState>,
    Path(key): Path<String>,
    ApiQuery(page): ApiQuery<PageParams>,
) -> Result<Response, ApiError> {
    Ok(public_cache(Json(state.reviews.list(product_id(&key)?, page.request()?).await?)))
}

pub async fn create_review(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(key): Path<String>,
    Json(input): Json<ReviewInput>,
) -> Result<Response, ApiError> {
    let review = state.reviews.create(&actor, product_id(&key)?, input).await?;
    Ok((StatusCode::CREATED, Json(review)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SellerProductParams {
    pub q: Option<String>,
    pub status: Option<ProductStatus>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

pub async fn seller_products(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    ApiQuery(p): ApiQuery<SellerProductParams>,
) -> Result<Response, ApiError> {
    let page = PageParams { page: p.page, page_size: p.page_size }.request()?;
    Ok(Json(state.catalog.seller_products(&actor, p.q, p.status, page).await?).into_response())
}

pub async fn seller_product(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    Ok(Json(state.catalog.seller_product(&actor, id).await?).into_response())
}

pub async fn create_product(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(input): Json<ProductInput>,
) -> Result<Response, ApiError> {
    let product = state.catalog.create_product(&actor, input).await?;
    Ok((StatusCode::CREATED, Json(product)).into_response())
}

pub async fn update_product(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<ProductInput>,
) -> Result<Response, ApiError> {
    Ok(Json(state.catalog.update_product(&actor, id, input).await?).into_response())
}
