//! Routes under `/api/v1` (OpenAPI: docs/api/openapi.yaml) and the cross-cutting HTTP layers.

use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, REFERRER_POLICY, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS,
    X_FRAME_OPTIONS,
};
use axum::http::{HeaderName, HeaderValue};
use axum::routing::{get, post};
use axum::{middleware, Router};
use tower::ServiceBuilder;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

use super::error::{envelope, ApiError, REQUEST_ID_HEADER};
use super::handlers::{admin, auth, catalog, health, orders, payments, shopping};
use super::state::AppState;
use crate::domain::error::AppError;

pub const MAX_BODY_BYTES: usize = 1024 * 1024;
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

async fn not_found() -> ApiError {
    AppError::NotFound("Route not found".into()).into()
}

pub fn api_routes() -> Router<AppState> {
    Router::new()
        .route("/health/live", get(health::live))
        .route("/health/ready", get(health::ready))
        // auth
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        // catalog (`{key}` is a slug for the product, a UUID for its reviews)
        .route("/categories", get(catalog::categories))
        .route("/products", get(catalog::products))
        .route("/products/{key}", get(catalog::product))
        .route("/products/{key}/reviews", get(catalog::reviews).post(catalog::create_review))
        // cart & addresses
        .route("/cart", get(shopping::cart))
        .route("/cart/items", post(shopping::add_item))
        .route("/cart/items/{id}", axum::routing::patch(shopping::set_quantity).delete(shopping::remove_item))
        .route("/addresses", get(shopping::addresses).post(shopping::create_address))
        .route("/addresses/{id}", axum::routing::put(shopping::update_address).delete(shopping::delete_address))
        // checkout & orders
        .route("/checkout/quote", post(orders::quote))
        .route("/orders", get(orders::list).post(orders::place_order))
        .route("/orders/{id}", get(orders::get))
        .route("/orders/{id}/cancel", post(orders::cancel))
        .route("/orders/{id}/status", post(orders::advance))
        .route("/orders/{id}/payments", post(payments::start))
        // payments (VNPay delivers its IPN with GET)
        .route("/payments/webhook/{provider}", post(payments::webhook).get(payments::webhook))
        .route("/payments/fake/{payment_id}/complete", get(payments::fake_complete))
        // seller
        .route("/seller/products", get(catalog::seller_products).post(catalog::create_product))
        .route("/seller/products/{id}", get(catalog::seller_product).put(catalog::update_product))
        // admin
        .route("/admin/dashboard", get(admin::dashboard))
        .route("/admin/users", get(admin::users).post(admin::create_user))
        .route("/admin/users/{id}/status", post(admin::set_status))
        .route("/admin/users/{id}/role", post(admin::set_role))
        .route("/admin/audit-logs", get(admin::audit_logs))
        .route("/admin/categories", post(admin::create_category))
        .route("/admin/coupons", get(admin::coupons).post(admin::create_coupon))
}

pub fn build(state: AppState) -> Router {
    let request_id = HeaderName::from_static(REQUEST_ID_HEADER);
    let layers = ServiceBuilder::new()
        .layer(SetRequestIdLayer::new(request_id.clone(), MakeRequestUuid))
        .layer(TraceLayer::new_for_http())
        .layer(PropagateRequestIdLayer::new(request_id))
        // HTTPS-only site: browsers must never fall back to plain HTTP (NFR-007).
        .layer(SetResponseHeaderLayer::overriding(
            STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        ))
        .layer(SetResponseHeaderLayer::overriding(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::overriding(X_FRAME_OPTIONS, HeaderValue::from_static("DENY")))
        .layer(SetResponseHeaderLayer::overriding(REFERRER_POLICY, HeaderValue::from_static("no-referrer")))
        .layer(SetResponseHeaderLayer::overriding(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(CACHE_CONTROL, HeaderValue::from_static("no-store")))
        .layer(middleware::from_fn(envelope))
        .layer(TimeoutLayer::with_status_code(axum::http::StatusCode::REQUEST_TIMEOUT, REQUEST_TIMEOUT))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES));

    Router::new().nest("/api/v1", api_routes()).fallback(not_found).with_state(state).layer(layers)
}
