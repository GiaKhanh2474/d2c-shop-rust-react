//! Integration tests against a real PostgreSQL 16 (P0 risks R-01..R-03).
//!
//! They run only when `TEST_DATABASE_URL` is set, e.g. with the compose stack:
//! `TEST_DATABASE_URL=postgres://app:<password>@localhost:5432/app_test cargo test --test db_integration`
//! Without it each test prints a skip notice and passes, so `cargo test` works offline.

use std::sync::Arc;

use backend::domain::error::AppError;
use backend::domain::order::{Address, OrderStatus, PlaceOrder, TransitionCmd};
use backend::domain::payment::{WebhookEvent, WebhookKind, WebhookOutcome};
use backend::domain::ports::{OrderRepository, PaymentRepository};
use backend::infrastructure::db::orders::PgOrderRepository;
use backend::infrastructure::db::payments::PgPaymentRepository;
use chrono::{Duration, Utc};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL not set; skipping database integration test");
        return None;
    };
    let pool = backend::infrastructure::db::connect(&url, 60).await.expect("connect to TEST_DATABASE_URL");
    sqlx::migrate!("./migrations").run(&pool).await.expect("migrations");
    Some(pool)
}

async fn user(pool: &PgPool, role: &str) -> Uuid {
    let (id,): (Uuid,) =
        sqlx::query_as("INSERT INTO users (email, password_hash, full_name, role) VALUES ($1, 'x', 'Test', $2) RETURNING id")
            .bind(format!("{}@test.example", Uuid::new_v4()))
            .bind(role)
            .fetch_one(pool)
            .await
            .unwrap();
    id
}

/// Creates an ACTIVE product with one variant and returns the variant id.
async fn variant(pool: &PgPool, seller: Uuid, price: i64, stock: i32) -> Uuid {
    let tag = Uuid::new_v4().simple().to_string();
    let (category,): (Uuid,) = sqlx::query_as("INSERT INTO categories (name, slug) VALUES ('Test', $1) RETURNING id")
        .bind(format!("cat-{tag}"))
        .fetch_one(pool)
        .await
        .unwrap();
    let (product,): (Uuid,) = sqlx::query_as(
        "INSERT INTO products (seller_id, category_id, name, slug, status, min_price_vnd, max_price_vnd) \
         VALUES ($1, $2, 'Test product', $3, 'ACTIVE', $4, $4) RETURNING id",
    )
    .bind(seller)
    .bind(category)
    .bind(format!("p-{tag}"))
    .bind(price)
    .fetch_one(pool)
    .await
    .unwrap();
    let (variant,): (Uuid,) = sqlx::query_as(
        "INSERT INTO product_variants (product_id, sku, price_vnd, stock) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(product)
    .bind(format!("SKU-{tag}"))
    .bind(price)
    .bind(stock)
    .fetch_one(pool)
    .await
    .unwrap();
    variant
}

fn address() -> Address {
    Address {
        id: Uuid::new_v4(),
        recipient_name: "Nguyễn Văn An".into(),
        phone: "0901234567".into(),
        line1: "1 Lê Lợi".into(),
        ward: "Bến Nghé".into(),
        district: "Quận 1".into(),
        province: "TP. Hồ Chí Minh".into(),
        is_default: true,
    }
}

fn place(buyer: Uuid) -> PlaceOrder {
    let now = Utc::now();
    PlaceOrder { order_id: Uuid::new_v4(), buyer_id: buyer, address: address(), coupon_code: None, now, expires_at: now + Duration::minutes(30) }
}

async fn add_to_cart(pool: &PgPool, buyer: Uuid, variant: Uuid, quantity: i32) {
    sqlx::query("INSERT INTO cart_items (user_id, variant_id, quantity) VALUES ($1, $2, $3)")
        .bind(buyer)
        .bind(variant)
        .bind(quantity)
        .execute(pool)
        .await
        .unwrap();
}

async fn stock(pool: &PgPool, variant: Uuid) -> i32 {
    sqlx::query_as::<_, (i32,)>("SELECT stock FROM product_variants WHERE id = $1").bind(variant).fetch_one(pool).await.unwrap().0
}

/// R-01 / FR-060: 40 buyers race for 10 units; exactly 10 orders succeed and stock ends at 0.
#[tokio::test]
async fn concurrent_checkout_never_oversells() {
    let Some(pool) = pool().await else { return };
    let seller = user(&pool, "SELLER").await;
    let v = variant(&pool, seller, 100_000, 10).await;
    let repo = Arc::new(PgOrderRepository::new(pool.clone()));
    let mut buyers = Vec::new();
    for _ in 0..40 {
        let b = user(&pool, "BUYER").await;
        add_to_cart(&pool, b, v, 1).await;
        buyers.push(b);
    }
    let tasks: Vec<_> = buyers
        .into_iter()
        .map(|b| {
            let repo = repo.clone();
            tokio::spawn(async move { repo.place_order(&place(b)).await })
        })
        .collect();
    let mut ok = 0;
    let mut out_of_stock = 0;
    for t in tasks {
        match t.await.unwrap() {
            Ok(_) => ok += 1,
            Err(AppError::OutOfStock { .. }) => out_of_stock += 1,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    assert_eq!(ok, 10);
    assert_eq!(out_of_stock, 30);
    assert_eq!(stock(&pool, v).await, 0);
    let (ledger,): (i64,) =
        sqlx::query_as("SELECT COALESCE(SUM(delta), 0)::int8 FROM inventory_movements WHERE variant_id = $1 AND reason = 'CHECKOUT'")
            .bind(v)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ledger, -10, "ledger matches the stock change");
}

/// R-02 / FR-053: the same webhook delivered 5 times concurrently pays the order exactly once.
#[tokio::test]
async fn webhook_replays_are_idempotent() {
    let Some(pool) = pool().await else { return };
    let seller = user(&pool, "SELLER").await;
    let buyer = user(&pool, "BUYER").await;
    let v = variant(&pool, seller, 200_000, 5).await;
    add_to_cart(&pool, buyer, v, 1).await;
    let orders = PgOrderRepository::new(pool.clone());
    let order = orders.place_order(&place(buyer)).await.unwrap();
    let payments = Arc::new(PgPaymentRepository::new(pool.clone()));
    let payment_id = payments.create_payment(order.id, "fake", order.total_vnd).await.unwrap();
    let event = WebhookEvent {
        provider_event_id: format!("evt_{}", Uuid::new_v4()),
        payment_id: Some(payment_id),
        kind: WebhookKind::Succeeded,
        amount_vnd: order.total_vnd,
        payload: json!({}),
    };
    let tasks: Vec<_> = (0..5)
        .map(|_| {
            let payments = payments.clone();
            let event = event.clone();
            tokio::spawn(async move { payments.apply_webhook("fake", &event).await.unwrap() })
        })
        .collect();
    let mut outcomes = Vec::new();
    for t in tasks {
        outcomes.push(t.await.unwrap());
    }
    assert_eq!(outcomes.iter().filter(|o| matches!(o, WebhookOutcome::Paid { .. })).count(), 1, "{outcomes:?}");
    assert_eq!(outcomes.iter().filter(|o| **o == WebhookOutcome::Duplicate).count(), 4);
    let paid = orders.find(order.id).await.unwrap().unwrap();
    assert_eq!(paid.status, OrderStatus::Paid);
    assert_eq!(paid.events.iter().filter(|e| e.event_type == "PAYMENT_SUCCEEDED").count(), 1);

    let wrong_amount = WebhookEvent { provider_event_id: format!("evt_{}", Uuid::new_v4()), amount_vnd: 1, ..event };
    assert_eq!(payments.apply_webhook("fake", &wrong_amount).await.unwrap(), WebhookOutcome::AmountMismatch { order_id: order.id });
}

/// R-03 / NFR-013: financial records reject UPDATE and DELETE at the database level.
#[tokio::test]
async fn financial_tables_are_append_only() {
    let Some(pool) = pool().await else { return };
    let seller = user(&pool, "SELLER").await;
    let buyer = user(&pool, "BUYER").await;
    let v = variant(&pool, seller, 150_000, 3).await;
    add_to_cart(&pool, buyer, v, 1).await;
    let order = PgOrderRepository::new(pool.clone()).place_order(&place(buyer)).await.unwrap();

    let forbidden = [
        "UPDATE order_items SET quantity = 2 WHERE order_id = $1",
        "DELETE FROM order_items WHERE order_id = $1",
        "UPDATE order_events SET note = 'x' WHERE order_id = $1",
        "DELETE FROM order_events WHERE order_id = $1",
        "UPDATE inventory_movements SET delta = 5 WHERE order_id = $1",
        "UPDATE orders SET total_vnd = 1, subtotal_vnd = 1, discount_vnd = 0, shipping_fee_vnd = 0 WHERE id = $1",
        "DELETE FROM orders WHERE id = $1",
    ];
    for sql in forbidden {
        let err = sqlx::query(sql).bind(order.id).execute(&pool).await.expect_err(sql);
        let code = err.as_database_error().and_then(|d| d.code()).map(|c| c.to_string());
        assert_eq!(code.as_deref(), Some("23001"), "{sql}: {err}");
    }
    // Status changes on orders are still allowed (they are recorded as events).
    sqlx::query("UPDATE orders SET status = status WHERE id = $1").bind(order.id).execute(&pool).await.unwrap();
}

/// FR-041 / FR-061: cancelling returns stock and writes a CANCEL movement; invalid transitions fail.
#[tokio::test]
async fn cancel_restores_stock_and_rejects_invalid_transitions() {
    let Some(pool) = pool().await else { return };
    let seller = user(&pool, "SELLER").await;
    let buyer = user(&pool, "BUYER").await;
    let v = variant(&pool, seller, 90_000, 4).await;
    add_to_cart(&pool, buyer, v, 3).await;
    let repo = PgOrderRepository::new(pool.clone());
    let order = repo.place_order(&place(buyer)).await.unwrap();
    assert_eq!(stock(&pool, v).await, 1);

    let cmd = |to: OrderStatus, from: Vec<OrderStatus>| TransitionCmd {
        order_id: order.id,
        to,
        allowed_from: from,
        actor_id: Some(buyer),
        buyer_guard: Some(buyer),
        seller_guard: None,
        event_type: to.as_str().into(),
        note: None,
    };
    let shipped = repo.transition(&cmd(OrderStatus::Shipped, vec![OrderStatus::Pending])).await;
    assert!(matches!(shipped, Err(AppError::InvalidTransition { .. })), "PENDING cannot jump to SHIPPED");

    let cancelled = repo.transition(&cmd(OrderStatus::Cancelled, vec![OrderStatus::Pending])).await.unwrap();
    assert_eq!(cancelled.status, OrderStatus::Cancelled);
    assert_eq!(stock(&pool, v).await, 4);
    let again = repo.transition(&cmd(OrderStatus::Cancelled, vec![OrderStatus::Pending])).await;
    assert!(matches!(again, Err(AppError::InvalidTransition { .. })), "double cancel is rejected");
    assert_eq!(stock(&pool, v).await, 4, "stock restored exactly once");
}
