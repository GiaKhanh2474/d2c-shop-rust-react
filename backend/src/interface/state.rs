use std::sync::Arc;

use crate::application::addresses::AddressService;
use crate::application::admin::AdminService;
use crate::application::auth::AuthService;
use crate::application::cart::CartService;
use crate::application::catalog::CatalogService;
use crate::application::checkout::CheckoutService;
use crate::application::orders::OrderService;
use crate::application::payments::PaymentService;
use crate::application::reviews::ReviewService;
use crate::domain::ports::{AccessTokenSigner, HealthCheck, IdempotencyRepository, RateLimiter};

/// HTTP-level settings. The site is HTTPS-only, so cookies are always `Secure`.
#[derive(Debug, Clone)]
pub struct HttpSettings {
    /// Trust `X-Real-IP` set by nginx (only when the backend is reachable solely through it).
    pub trust_proxy: bool,
    /// Absolute `https://` URL of the SPA, used for payment redirects.
    pub frontend_url: String,
    pub refresh_ttl_secs: i64,
}

#[derive(Clone)]
pub struct AppState {
    pub auth: Arc<AuthService>,
    pub catalog: Arc<CatalogService>,
    pub cart: Arc<CartService>,
    pub addresses: Arc<AddressService>,
    pub checkout: Arc<CheckoutService>,
    pub orders: Arc<OrderService>,
    pub payments: Arc<PaymentService>,
    pub reviews: Arc<ReviewService>,
    pub admin: Arc<AdminService>,
    pub signer: Arc<dyn AccessTokenSigner>,
    pub limiter: Arc<dyn RateLimiter>,
    pub idempotency: Arc<dyn IdempotencyRepository>,
    pub health: Arc<dyn HealthCheck>,
    pub settings: HttpSettings,
}
