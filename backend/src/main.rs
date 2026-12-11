//! Composition root: reads configuration from the environment, connects PostgreSQL and Redis,
//! runs migrations and seed data, wires adapters into services, then serves the API.
//!
//! The process speaks plain HTTP only on the private Docker network; nginx terminates TLS and is
//! the only public entry point (HTTPS-only, NFR-007).

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Context;
use backend::application::addresses::AddressService;
use backend::application::admin::AdminService;
use backend::application::auth::AuthService;
use backend::application::cart::CartService;
use backend::application::catalog::CatalogService;
use backend::application::checkout::CheckoutService;
use backend::application::orders::OrderService;
use backend::application::payments::PaymentService;
use backend::application::reviews::ReviewService;
use backend::config::{Config, PaymentProvider};
use backend::domain::ports::{
    AccessTokenSigner, AuditRepository, Cache, CatalogRepository, IdempotencyRepository, OrderRepository, PasswordHasher,
    PaymentGateway, UserRepository,
};
use backend::infrastructure::db::{
    addresses::PgAddressRepository, audit::PgAuditRepository, carts::PgCartRepository, catalog::PgCatalogRepository,
    coupons::PgCouponRepository, idempotency::PgIdempotencyRepository, orders::PgOrderRepository,
    payments::PgPaymentRepository, reviews::PgReviewRepository, tokens::PgRefreshTokenRepository, users::PgUserRepository,
};
use backend::infrastructure::health::DependencyHealth;
use backend::infrastructure::payment::{fake::FakeGateway, stripe::StripeGateway, vnpay::VnpayGateway};
use backend::infrastructure::redis::{OrderJobConsumer, RedisCache, RedisJobQueue, RedisRateLimiter};
use backend::infrastructure::security::{Argon2Hasher, JwtSigner};
use backend::infrastructure::{db, redis, seed};
use backend::interface::state::{AppState, HttpSettings};
use backend::interface::{router, workers};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn")))
        .init();

    let config = Config::from_env().context("invalid configuration")?;
    let pool = db::connect(&config.database_url, config.db_max_connections).await.context("connecting to PostgreSQL")?;
    let redis_conn = redis::connect(&config.redis_url).await.context("connecting to Redis")?;

    if config.run_migrations {
        sqlx::migrate!("./migrations").run(&pool).await.context("running migrations")?;
    }

    let hasher: Arc<dyn PasswordHasher> = Arc::new(Argon2Hasher::new()?);
    seed::run(
        &pool,
        hasher.as_ref(),
        &seed::SeedConfig {
            admin_email: config.seed_admin_email.clone(),
            admin_password: config.seed_admin_password.clone(),
            demo_data: config.seed_demo_data,
            demo_password: config.seed_demo_password.clone(),
            bulk_products: config.seed_bulk_products,
        },
    )
    .await
    .context("seeding data")?;

    let signer: Arc<dyn AccessTokenSigner> = Arc::new(JwtSigner::new(&config.jwt_secret, config.access_ttl_secs));
    let users: Arc<dyn UserRepository> = Arc::new(PgUserRepository::new(pool.clone()));
    let tokens = Arc::new(PgRefreshTokenRepository::new(pool.clone()));
    let catalog_repo: Arc<dyn CatalogRepository> = Arc::new(PgCatalogRepository::new(pool.clone()));
    let audit: Arc<dyn AuditRepository> = Arc::new(PgAuditRepository::new(pool.clone()));
    let orders_repo: Arc<dyn OrderRepository> = Arc::new(PgOrderRepository::new(pool.clone()));
    let carts = Arc::new(PgCartRepository::new(pool.clone()));
    let addresses = Arc::new(PgAddressRepository::new(pool.clone()));
    let coupons = Arc::new(PgCouponRepository::new(pool.clone()));
    let idempotency: Arc<dyn IdempotencyRepository> = Arc::new(PgIdempotencyRepository::new(pool.clone()));
    let cache: Arc<dyn Cache> = Arc::new(RedisCache::new(redis_conn.clone()));

    let gateway: Arc<dyn PaymentGateway> = match config.payment_provider {
        PaymentProvider::Fake => {
            let secret = config.fake_webhook_secret.as_deref().context("FAKE_WEBHOOK_SECRET is required")?;
            Arc::new(FakeGateway::new(secret, &config.frontend_url))
        }
        PaymentProvider::Stripe => {
            let stripe = config.stripe.as_ref().context("Stripe settings are required")?;
            Arc::new(StripeGateway::new(&stripe.secret_key, &stripe.webhook_secret, &config.frontend_url)?)
        }
        PaymentProvider::Vnpay => {
            let vnpay = config.vnpay.as_ref().context("VNPay settings are required")?;
            Arc::new(VnpayGateway::new(&vnpay.tmn_code, &vnpay.hash_secret, &vnpay.pay_url, &config.frontend_url))
        }
    };

    let orders = Arc::new(OrderService::new(orders_repo.clone()));
    let state = AppState {
        auth: Arc::new(AuthService::new(
            users.clone(),
            tokens.clone(),
            hasher.clone(),
            signer.clone(),
            config.refresh_ttl_secs,
        )?),
        catalog: Arc::new(CatalogService::new(catalog_repo.clone(), cache.clone(), audit.clone(), config.cache_ttl_secs)),
        cart: Arc::new(CartService::new(carts.clone(), catalog_repo)),
        addresses: Arc::new(AddressService::new(addresses.clone())),
        checkout: Arc::new(CheckoutService::new(
            orders_repo.clone(),
            coupons.clone(),
            addresses,
            carts,
            Arc::new(RedisJobQueue::new(redis_conn.clone())),
            config.order_expiry_minutes,
        )),
        orders: orders.clone(),
        payments: Arc::new(PaymentService::new(orders_repo, Arc::new(PgPaymentRepository::new(pool.clone())), gateway)),
        reviews: Arc::new(ReviewService::new(Arc::new(PgReviewRepository::new(pool.clone())), cache)),
        admin: Arc::new(AdminService::new(users, tokens, hasher, audit, coupons)),
        signer,
        limiter: Arc::new(RedisRateLimiter::new(redis_conn.clone())),
        idempotency: idempotency.clone(),
        health: Arc::new(DependencyHealth::new(pool.clone(), redis_conn.clone())),
        settings: HttpSettings {
            trust_proxy: config.trust_proxy,
            frontend_url: config.frontend_url.clone(),
            refresh_ttl_secs: config.refresh_ttl_secs,
        },
    };

    let worker_handles = if config.run_workers {
        // The consumer issues blocking XREADGROUP calls. On the shared multiplexed connection every
        // cache and rate-limit command would queue behind them (BUG-005), so it gets its own connection.
        let worker_conn = redis::connect(&config.redis_url).await.context("connecting the worker to Redis")?;
        workers::spawn_all(OrderJobConsumer::new(worker_conn, config.consumer_name.clone()), orders, idempotency)
    } else {
        Vec::new()
    };

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await.with_context(|| format!("binding {}", config.bind_addr))?;
    tracing::info!(addr = %config.bind_addr, provider = config.payment_provider.as_str(), "backend listening");
    axum::serve(listener, router::build(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    for handle in worker_handles {
        handle.abort();
    }
    pool.close().await;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutting down");
}
