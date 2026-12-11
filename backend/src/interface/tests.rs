//! HTTP-level tests over the real router with in-memory adapters: RBAC, error envelope,
//! idempotency, CSRF, rate limiting, webhook signatures and HTTPS-only headers.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use chrono::{DateTime, Utc};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use super::router;
use super::state::{AppState, HttpSettings};
use crate::application::addresses::AddressService;
use crate::application::admin::AdminService;
use crate::application::auth::AuthService;
use crate::application::cart::CartService;
use crate::application::catalog::CatalogService;
use crate::application::checkout::CheckoutService;
use crate::application::orders::OrderService;
use crate::application::payments::PaymentService;
use crate::application::reviews::ReviewService;
use crate::application::testing::*;
use crate::domain::common::{IdempotencyBegin, IdempotencyState};
use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{HealthCheck, IdempotencyRepository, RateLimiter};
use crate::domain::user::Role;

/// (request fingerprint, stored response) per (user, key).
type IdemRow = (Vec<u8>, Option<(u16, Value)>);

#[derive(Default)]
struct MemIdempotency {
    rows: Mutex<HashMap<(Uuid, String), IdemRow>>,
}

#[async_trait]
impl IdempotencyRepository for MemIdempotency {
    async fn begin(&self, r: &IdempotencyBegin) -> AppResult<IdempotencyState> {
        let mut rows = self.rows.lock().unwrap();
        let fingerprint = [r.method.as_bytes(), r.path.as_bytes(), &r.request_hash].concat();
        match rows.get(&(r.user_id, r.key.clone())) {
            None => {
                rows.insert((r.user_id, r.key.clone()), (fingerprint, None));
                Ok(IdempotencyState::Started)
            }
            Some((stored, _)) if *stored != fingerprint => Ok(IdempotencyState::Mismatch),
            Some((_, Some((status, body)))) => Ok(IdempotencyState::Replay { status: *status, body: body.clone() }),
            Some((_, None)) => Ok(IdempotencyState::InProgress),
        }
    }
    async fn complete(&self, user_id: Uuid, key: &str, status: u16, body: &Value) -> AppResult<()> {
        if let Some(row) = self.rows.lock().unwrap().get_mut(&(user_id, key.to_string())) {
            row.1 = Some((status, body.clone()));
        }
        Ok(())
    }
    async fn release(&self, user_id: Uuid, key: &str) -> AppResult<()> {
        self.rows.lock().unwrap().remove(&(user_id, key.to_string()));
        Ok(())
    }
    async fn purge_expired(&self, _now: DateTime<Utc>) -> AppResult<u64> {
        Ok(0)
    }
}

/// Allows `limit` calls per key, then rejects; a key containing "down" simulates Redis failure.
#[derive(Default)]
struct CountingLimiter {
    counts: Mutex<HashMap<String, u32>>,
}

#[async_trait]
impl RateLimiter for CountingLimiter {
    async fn check(&self, key: &str, limit: u32, _window_ms: u64) -> AppResult<()> {
        let mut counts = self.counts.lock().unwrap();
        let n = counts.entry(key.to_string()).or_insert(0);
        if *n >= limit {
            return Err(AppError::RateLimited { retry_after_secs: 42 });
        }
        *n += 1;
        Ok(())
    }
}

struct Healthy;

#[async_trait]
impl HealthCheck for Healthy {
    async fn ready(&self) -> AppResult<()> {
        Ok(())
    }
}

struct Harness {
    app: Router,
    users: Arc<MemUsers>,
    carts: Arc<MemCarts>,
    catalog: Arc<MemCatalog>,
    addresses: Arc<MemAddresses>,
    orders: Arc<MemOrders>,
}

fn harness() -> Harness {
    let users = Arc::new(MemUsers::default());
    let tokens = Arc::new(MemTokens::default());
    let cache = Arc::new(MemCache::default());
    let audit = Arc::new(MemAudit::default());
    let catalog = Arc::new(MemCatalog::default());
    let carts = Arc::new(MemCarts::default());
    let addresses = Arc::new(MemAddresses::default());
    let orders = Arc::new(MemOrders::default());
    let coupons = Arc::new(MemCoupons::default());
    let payments = Arc::new(MemPayments::default());
    let reviews = Arc::new(MemReviews::default());
    let hasher = Arc::new(FakeHasher);
    let signer = Arc::new(FakeSigner);
    let state = AppState {
        auth: Arc::new(AuthService::new(users.clone(), tokens.clone(), hasher.clone(), signer.clone(), 3600).unwrap()),
        catalog: Arc::new(CatalogService::new(catalog.clone(), cache.clone(), audit.clone(), 60)),
        cart: Arc::new(CartService::new(carts.clone(), catalog.clone())),
        addresses: Arc::new(AddressService::new(addresses.clone())),
        checkout: Arc::new(CheckoutService::new(
            orders.clone(),
            coupons.clone(),
            addresses.clone(),
            carts.clone(),
            Arc::new(MemQueue::default()),
            30,
        )),
        orders: Arc::new(OrderService::new(orders.clone())),
        payments: Arc::new(PaymentService::new(orders.clone(), payments, Arc::new(StubGateway))),
        reviews: Arc::new(ReviewService::new(reviews, cache)),
        admin: Arc::new(AdminService::new(users.clone(), tokens, hasher, audit, coupons)),
        signer,
        limiter: Arc::new(CountingLimiter::default()),
        idempotency: Arc::new(MemIdempotency::default()),
        health: Arc::new(Healthy),
        settings: HttpSettings { trust_proxy: false, frontend_url: "https://shop.test".into(), refresh_ttl_secs: 3600 },
    };
    Harness { app: router::build(state), users, carts, catalog, addresses, orders }
}

fn token(id: Uuid, role: Role) -> String {
    format!("Bearer {id}|{}", role.as_str())
}

struct Reply {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Value,
}

async fn send(app: &Router, request: Request<Body>) -> Reply {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::Null) };
    Reply { status, headers, body }
}

fn get(uri: &str, auth: Option<&str>) -> Request<Body> {
    let mut builder = Request::get(uri);
    if let Some(auth) = auth {
        builder = builder.header("authorization", auth);
    }
    builder.body(Body::empty()).unwrap()
}

fn post(uri: &str, auth: Option<&str>, body: Value, extra: &[(&str, &str)]) -> Request<Body> {
    let mut builder = Request::post(uri).header("content-type", "application/json");
    if let Some(auth) = auth {
        builder = builder.header("authorization", auth);
    }
    for (k, v) in extra {
        builder = builder.header(*k, *v);
    }
    builder.body(Body::from(body.to_string())).unwrap()
}

fn assert_envelope(reply: &Reply, code: &str) {
    assert_eq!(reply.body["error"]["code"], code, "body: {}", reply.body);
    assert!(reply.body["error"]["message"].is_string());
    assert!(!reply.body["error"]["request_id"].as_str().unwrap_or_default().is_empty(), "request_id is set");
}

#[tokio::test]
async fn health_and_https_only_headers() {
    let h = harness();
    let live = send(&h.app, get("/api/v1/health/live", None)).await;
    assert_eq!(live.status, StatusCode::OK);
    assert_eq!(live.headers["strict-transport-security"], "max-age=31536000; includeSubDomains");
    assert_eq!(live.headers["x-content-type-options"], "nosniff");
    assert_eq!(live.headers["x-frame-options"], "DENY");
    assert!(live.headers.contains_key("x-request-id"));
    assert_eq!(send(&h.app, get("/api/v1/health/ready", None)).await.status, StatusCode::OK);
}

#[tokio::test]
async fn unknown_routes_and_bad_json_use_the_envelope() {
    let h = harness();
    let missing = send(&h.app, get("/api/v1/nope", None)).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_envelope(&missing, "NOT_FOUND");

    let bad = Request::post("/api/v1/auth/login").header("content-type", "application/json").body(Body::from("{not json")).unwrap();
    let reply = send(&h.app, bad).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_envelope(&reply, "VALIDATION_FAILED");
}

#[tokio::test]
async fn authentication_is_required_and_verified() {
    let h = harness();
    let reply = send(&h.app, get("/api/v1/auth/me", None)).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&reply, "UNAUTHORIZED");
    let forged = send(&h.app, get("/api/v1/cart", Some("Bearer forged-token"))).await;
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rbac_is_enforced_per_endpoint() {
    let h = harness();
    let buyer = token(Uuid::new_v4(), Role::Buyer);
    let seller = token(Uuid::new_v4(), Role::Seller);
    let admin = token(Uuid::new_v4(), Role::Admin);

    let cases: Vec<(&str, &String, StatusCode)> = vec![
        ("/api/v1/admin/users", &buyer, StatusCode::FORBIDDEN),
        ("/api/v1/admin/users", &seller, StatusCode::FORBIDDEN),
        ("/api/v1/admin/users", &admin, StatusCode::OK),
        ("/api/v1/admin/audit-logs", &seller, StatusCode::FORBIDDEN),
        ("/api/v1/admin/dashboard", &buyer, StatusCode::FORBIDDEN),
        ("/api/v1/admin/dashboard", &admin, StatusCode::OK),
        ("/api/v1/seller/products", &buyer, StatusCode::FORBIDDEN),
        ("/api/v1/seller/products", &seller, StatusCode::OK),
        ("/api/v1/cart", &seller, StatusCode::FORBIDDEN),
        ("/api/v1/cart", &buyer, StatusCode::OK),
    ];
    for (uri, auth, expected) in cases {
        let reply = send(&h.app, get(uri, Some(auth))).await;
        assert_eq!(reply.status, expected, "{uri} with {auth}");
        if expected == StatusCode::FORBIDDEN {
            assert_envelope(&reply, "FORBIDDEN");
        }
    }
}

#[tokio::test]
async fn buyer_cannot_read_another_buyers_order() {
    let h = harness();
    let owner = Uuid::new_v4();
    let order = sample_order(owner, Uuid::new_v4(), crate::domain::order::OrderStatus::Pending);
    let id = order.id;
    h.orders.orders.lock().unwrap().push(order);
    let other = send(&h.app, get(&format!("/api/v1/orders/{id}"), Some(&token(Uuid::new_v4(), Role::Buyer)))).await;
    assert_eq!(other.status, StatusCode::NOT_FOUND, "IDOR returns 404, not 403");
    let mine = send(&h.app, get(&format!("/api/v1/orders/{id}"), Some(&token(owner, Role::Buyer)))).await;
    assert_eq!(mine.status, StatusCode::OK);
}

#[tokio::test]
async fn placing_an_order_is_idempotent() {
    let h = harness();
    let buyer = Uuid::new_v4();
    let auth = token(buyer, Role::Buyer);
    let product = sample_product(Uuid::new_v4());
    let variant = product.variants[0].id;
    h.catalog.products.lock().unwrap().push(product);
    h.carts.insert(buyer, variant, 1);
    let address = h.addresses.insert(buyer, sample_address("Hà Nội"));
    let body = json!({ "address_id": address.id });

    let missing = send(&h.app, post("/api/v1/orders", Some(&auth), body.clone(), &[])).await;
    assert_eq!(missing.status, StatusCode::BAD_REQUEST, "Idempotency-Key is required");

    let key = [("idempotency-key", "order-key-0001")];
    let first = send(&h.app, post("/api/v1/orders", Some(&auth), body.clone(), &key)).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    let second = send(&h.app, post("/api/v1/orders", Some(&auth), body.clone(), &key)).await;
    assert_eq!(second.status, StatusCode::CREATED);
    assert_eq!(second.body, first.body, "duplicate returns the original result");
    assert_eq!(second.headers["idempotent-replayed"], "true");
    assert_eq!(h.orders.orders.lock().unwrap().len(), 1, "only one order was created");

    let other_body = json!({ "address_id": address.id, "coupon_code": "WELCOME10" });
    let reused = send(&h.app, post("/api/v1/orders", Some(&auth), other_body, &key)).await;
    assert_eq!(reused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_envelope(&reused, "IDEMPOTENCY_KEY_REUSED");
}

#[tokio::test]
async fn login_is_rate_limited_with_retry_after() {
    let h = harness();
    let body = json!({ "email": "nobody@example.com", "password": "wrong-password" });
    for _ in 0..5 {
        let reply = send(&h.app, post("/api/v1/auth/login", None, body.clone(), &[])).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
    let limited = send(&h.app, post("/api/v1/auth/login", None, body, &[])).await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.headers["retry-after"], "42");
    assert_envelope(&limited, "RATE_LIMITED");
}

#[tokio::test]
async fn session_cookies_are_secure_and_refresh_needs_csrf() {
    let h = harness();
    let body = json!({ "email": "an@example.com", "password": "mat-khau-dai", "full_name": "An" });
    let reply = send(&h.app, post("/api/v1/auth/register", None, body, &[])).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert!(reply.body["access_token"].is_string());
    let cookies: Vec<String> =
        reply.headers.get_all("set-cookie").iter().map(|v| v.to_str().unwrap().to_string()).collect();
    let refresh = cookies.iter().find(|c| c.starts_with("refresh_token=")).expect("refresh cookie");
    assert!(refresh.contains("HttpOnly") && refresh.contains("Secure") && refresh.contains("SameSite=Strict"), "{refresh}");
    assert!(refresh.contains("Path=/api/v1/auth"));
    let csrf = cookies.iter().find(|c| c.starts_with("csrf_token=")).expect("csrf cookie");
    assert!(csrf.contains("Secure") && !csrf.contains("HttpOnly"));
    assert_eq!(h.users.users.lock().unwrap().len(), 1);

    let cookie_header = cookies.iter().map(|c| c.split(';').next().unwrap()).collect::<Vec<_>>().join("; ");
    let no_csrf = Request::post("/api/v1/auth/refresh").header("cookie", &cookie_header).body(Body::empty()).unwrap();
    let rejected = send(&h.app, no_csrf).await;
    assert_eq!(rejected.status, StatusCode::FORBIDDEN);

    let csrf_value = csrf.split(';').next().unwrap().trim_start_matches("csrf_token=").to_string();
    let ok = Request::post("/api/v1/auth/refresh")
        .header("cookie", &cookie_header)
        .header("x-csrf-token", csrf_value)
        .body(Body::empty())
        .unwrap();
    let refreshed = send(&h.app, ok).await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
}

#[tokio::test]
async fn webhook_with_bad_signature_is_rejected() {
    let h = harness();
    let request = Request::post("/api/v1/payments/webhook/fake")
        .header("x-test-signature", "forged")
        .body(Body::from(r#"{"event_id":"e1","status":"succeeded"}"#))
        .unwrap();
    let reply = send(&h.app, request).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&reply, "INVALID_SIGNATURE");
}

#[tokio::test]
async fn oversized_bodies_are_rejected() {
    let h = harness();
    let huge = "x".repeat(super::router::MAX_BODY_BYTES + 10);
    let request = Request::post("/api/v1/auth/login").header("content-type", "application/json").body(Body::from(huge)).unwrap();
    let reply = send(&h.app, request).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(reply.body["error"]["code"].is_string());
}
