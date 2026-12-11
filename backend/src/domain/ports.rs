//! Ports: traits the application layer depends on and infrastructure implements (ADR-0001).

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use super::admin::{AuditEntry, AuditLog, AuditQuery};
use super::cart::Cart;
use super::catalog::{Category, ProductDetail, ProductInput, ProductQuery, ProductSummary, SellerProductQuery, VariantInfo};
use super::common::{IdempotencyBegin, IdempotencyState, Page, PageRequest};
use super::error::AppResult;
use super::order::{
    Address, AddressInput, Coupon, CouponInput, Dashboard, Order, OrderFilter, PlaceOrder, ShippingRules, TransitionCmd,
};
use super::payment::{PaymentRecord, PaymentRequest, WebhookEvent, WebhookOutcome};
use super::review::{Review, ReviewInput};
use super::user::{AccessClaims, NewUser, RefreshTokenRecord, Role, User, UserQuery};

pub type HeaderPairs = HashMap<String, String>;

#[async_trait]
pub trait UserRepository: Send + Sync {
    /// Returns the user and the stored password hash.
    async fn find_credentials_by_email(&self, email: &str) -> AppResult<Option<(User, String)>>;
    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<User>>;
    async fn create(&self, new_user: NewUser) -> AppResult<User>;
    async fn list(&self, query: &UserQuery) -> AppResult<Page<User>>;
    async fn set_active(&self, id: Uuid, active: bool) -> AppResult<Option<User>>;
    async fn set_role(&self, id: Uuid, role: Role) -> AppResult<Option<User>>;
}

#[async_trait]
pub trait RefreshTokenRepository: Send + Sync {
    async fn insert(&self, record: &RefreshTokenRecord) -> AppResult<()>;
    async fn find_by_hash(&self, hash: &[u8]) -> AppResult<Option<RefreshTokenRecord>>;
    /// Atomically revokes `old_id` (only if still active) and inserts `new`.
    /// Returns `false` when `old_id` had already been revoked (reuse).
    async fn rotate(&self, old_id: Uuid, new: &RefreshTokenRecord) -> AppResult<bool>;
    async fn revoke_family(&self, family_id: Uuid) -> AppResult<()>;
    async fn revoke_all_for_user(&self, user_id: Uuid) -> AppResult<()>;
}

/// CPU-bound; callers run it on a blocking thread.
pub trait PasswordHasher: Send + Sync {
    fn hash(&self, password: &str) -> AppResult<String>;
    fn verify(&self, password: &str, hash: &str) -> bool;
}

pub trait AccessTokenSigner: Send + Sync {
    /// Returns the token and its lifetime in seconds.
    fn issue(&self, user: &User) -> AppResult<(String, i64)>;
    fn verify(&self, token: &str) -> AppResult<AccessClaims>;
}

#[async_trait]
pub trait CatalogRepository: Send + Sync {
    async fn list_categories(&self) -> AppResult<Vec<Category>>;
    async fn create_category(&self, name: &str, slug: &str, parent_id: Option<Uuid>) -> AppResult<Category>;
    async fn search(&self, query: &ProductQuery) -> AppResult<Page<ProductSummary>>;
    async fn find_by_slug(&self, slug: &str) -> AppResult<Option<ProductDetail>>;
    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<ProductDetail>>;
    async fn list_for_seller(&self, query: &SellerProductQuery) -> AppResult<Page<ProductDetail>>;
    async fn create_product(&self, actor_id: Uuid, slug: &str, input: &ProductInput) -> AppResult<ProductDetail>;
    async fn update_product(&self, actor_id: Uuid, product_id: Uuid, input: &ProductInput) -> AppResult<ProductDetail>;
    async fn variant_info(&self, variant_id: Uuid) -> AppResult<Option<VariantInfo>>;
}

#[async_trait]
pub trait CartRepository: Send + Sync {
    async fn get(&self, user_id: Uuid) -> AppResult<Cart>;
    /// Variant id of a cart item owned by the user.
    async fn item_variant(&self, user_id: Uuid, item_id: Uuid) -> AppResult<Option<Uuid>>;
    async fn quantity_of(&self, user_id: Uuid, variant_id: Uuid) -> AppResult<i32>;
    async fn add(&self, user_id: Uuid, variant_id: Uuid, quantity: i32) -> AppResult<()>;
    async fn set_quantity(&self, user_id: Uuid, item_id: Uuid, quantity: i32) -> AppResult<bool>;
    async fn remove(&self, user_id: Uuid, item_id: Uuid) -> AppResult<bool>;
}

#[async_trait]
pub trait AddressRepository: Send + Sync {
    async fn list(&self, user_id: Uuid) -> AppResult<Vec<Address>>;
    async fn get(&self, user_id: Uuid, id: Uuid) -> AppResult<Option<Address>>;
    async fn create(&self, user_id: Uuid, input: &AddressInput) -> AppResult<Address>;
    async fn update(&self, user_id: Uuid, id: Uuid, input: &AddressInput) -> AppResult<Option<Address>>;
    async fn delete(&self, user_id: Uuid, id: Uuid) -> AppResult<bool>;
}

#[async_trait]
pub trait OrderRepository: Send + Sync {
    /// Checkout in one transaction with row locks (ADR-0002).
    async fn place_order(&self, cmd: &PlaceOrder) -> AppResult<Order>;
    async fn find(&self, id: Uuid) -> AppResult<Option<Order>>;
    async fn list(&self, filter: &OrderFilter) -> AppResult<Page<Order>>;
    /// Locked, validated status transition plus append-only event.
    async fn transition(&self, cmd: &TransitionCmd) -> AppResult<Order>;
    async fn shipping_rules(&self) -> AppResult<ShippingRules>;
    async fn expired_pending(&self, now: DateTime<Utc>, limit: i64) -> AppResult<Vec<Uuid>>;
    async fn dashboard(&self, now: DateTime<Utc>) -> AppResult<Dashboard>;
}

#[async_trait]
pub trait CouponRepository: Send + Sync {
    async fn find_by_code(&self, code: &str) -> AppResult<Option<Coupon>>;
    async fn list(&self) -> AppResult<Vec<Coupon>>;
    async fn create(&self, input: &CouponInput) -> AppResult<Coupon>;
}

#[async_trait]
pub trait PaymentRepository: Send + Sync {
    async fn create_payment(&self, order_id: Uuid, provider: &str, amount_vnd: i64) -> AppResult<Uuid>;
    async fn find_payment(&self, id: Uuid) -> AppResult<Option<PaymentRecord>>;
    /// Records the event idempotently and moves the order to PAID exactly once (FR-053).
    async fn apply_webhook(&self, provider: &str, event: &WebhookEvent) -> AppResult<WebhookOutcome>;
}

#[async_trait]
pub trait ReviewRepository: Send + Sync {
    async fn has_delivered_purchase(&self, user_id: Uuid, product_id: Uuid) -> AppResult<bool>;
    async fn create(&self, user_id: Uuid, product_id: Uuid, input: &ReviewInput) -> AppResult<Review>;
    async fn list(&self, product_id: Uuid, page: PageRequest) -> AppResult<Page<Review>>;
}

#[async_trait]
pub trait AuditRepository: Send + Sync {
    async fn record(&self, entry: &AuditEntry) -> AppResult<()>;
    async fn list(&self, query: &AuditQuery) -> AppResult<Page<AuditLog>>;
}

#[async_trait]
pub trait IdempotencyRepository: Send + Sync {
    async fn begin(&self, request: &IdempotencyBegin) -> AppResult<IdempotencyState>;
    async fn complete(&self, user_id: Uuid, key: &str, status: u16, body: &Value) -> AppResult<()>;
    async fn release(&self, user_id: Uuid, key: &str) -> AppResult<()>;
    async fn purge_expired(&self, now: DateTime<Utc>) -> AppResult<u64>;
}

/// Cache-aside store (ADR-0005). Failures degrade to cache misses.
#[async_trait]
pub trait Cache: Send + Sync {
    async fn get(&self, key: &str) -> Option<String>;
    async fn set(&self, key: &str, value: &str, ttl_secs: u64);
    async fn catalog_version(&self) -> u64;
    async fn bump_catalog_version(&self);
}

#[async_trait]
pub trait RateLimiter: Send + Sync {
    /// `Err(RateLimited)` when over the limit, `Err(Unavailable)` when the store is down.
    async fn check(&self, key: &str, limit: u32, window_ms: u64) -> AppResult<()>;
}

#[async_trait]
pub trait JobQueue: Send + Sync {
    async fn enqueue_order_expiry(&self, order_id: Uuid, due_at: DateTime<Utc>) -> AppResult<()>;
}

#[async_trait]
pub trait HealthCheck: Send + Sync {
    async fn ready(&self) -> AppResult<()>;
}

#[async_trait]
pub trait PaymentGateway: Send + Sync {
    fn provider(&self) -> &'static str;
    /// Creates a checkout at the gateway and returns the URL to redirect the buyer to.
    async fn create_checkout(&self, request: &PaymentRequest) -> AppResult<String>;
    /// Verifies the HMAC signature (constant time) and parses the event (FR-052).
    fn verify_webhook(&self, headers: &HeaderPairs, query: &str, body: &[u8]) -> AppResult<WebhookEvent>;
    /// Only the local fake gateway can produce a signed completion webhook.
    fn simulate_completion(&self, _payment_id: Uuid, _amount_vnd: i64, _success: bool) -> Option<(HeaderPairs, Vec<u8>)> {
        None
    }
}
