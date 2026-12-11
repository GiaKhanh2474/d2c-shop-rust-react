//! Payments and the idempotent webhook ledger (FR-051..054). `payments` and `payment_events`
//! are append-only; `UNIQUE (provider, provider_event_id)` makes webhook replays no-ops.

use async_trait::async_trait;
use sqlx::types::Json;
use sqlx::PgPool;
use uuid::Uuid;

use super::orders::{append_event, apply_transition, lock_order_status};
use crate::domain::error::AppResult;
use crate::domain::order::OrderStatus;
use crate::domain::payment::{PaymentRecord, WebhookEvent, WebhookKind, WebhookOutcome};
use crate::domain::ports::PaymentRepository;

pub struct PgPaymentRepository {
    pool: PgPool,
}

impl PgPaymentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PaymentRepository for PgPaymentRepository {
    async fn create_payment(&self, order_id: Uuid, provider: &str, amount_vnd: i64) -> AppResult<Uuid> {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO payments (id, order_id, provider, amount_vnd) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(order_id)
            .bind(provider)
            .bind(amount_vnd)
            .execute(&self.pool)
            .await?;
        Ok(id)
    }

    async fn find_payment(&self, id: Uuid) -> AppResult<Option<PaymentRecord>> {
        let row: Option<(Uuid, Uuid, String, i64)> =
            sqlx::query_as("SELECT id, order_id, provider, amount_vnd FROM payments WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|(id, order_id, provider, amount_vnd)| PaymentRecord { id, order_id, provider, amount_vnd }))
    }

    async fn apply_webhook(&self, provider: &str, event: &WebhookEvent) -> AppResult<WebhookOutcome> {
        let Some(payment_id) = event.payment_id else {
            return Ok(WebhookOutcome::Ignored);
        };
        let mut tx = self.pool.begin().await?;
        let payment: Option<(Uuid, i64)> =
            sqlx::query_as("SELECT order_id, amount_vnd FROM payments WHERE id = $1 AND provider = $2")
                .bind(payment_id)
                .bind(provider)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((order_id, expected_amount)) = payment else {
            tracing::warn!(%payment_id, provider, "verified webhook references an unknown payment");
            return Ok(WebhookOutcome::Ignored);
        };

        // Lock the order first so concurrent deliveries of different events serialize here.
        let Some((status, _)) = lock_order_status(&mut tx, order_id).await? else {
            return Ok(WebhookOutcome::Ignored);
        };

        let amount_ok = event.amount_vnd == expected_amount;
        let event_type = match (event.kind, amount_ok) {
            (WebhookKind::Succeeded, true) => "SUCCEEDED",
            (WebhookKind::Succeeded, false) => "AMOUNT_MISMATCH",
            (WebhookKind::Failed, _) => "FAILED",
            (WebhookKind::Ignored, _) => "IGNORED",
        };
        let inserted: Option<(i64,)> = sqlx::query_as(
            "INSERT INTO payment_events (payment_id, order_id, provider, provider_event_id, type, amount_vnd, payload) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (provider, provider_event_id) DO NOTHING RETURNING id",
        )
        .bind(payment_id)
        .bind(order_id)
        .bind(provider)
        .bind(&event.provider_event_id)
        .bind(event_type)
        .bind(event.amount_vnd)
        .bind(Json(&event.payload))
        .fetch_optional(&mut *tx)
        .await?;
        if inserted.is_none() {
            tx.commit().await?;
            return Ok(WebhookOutcome::Duplicate);
        }

        let outcome = match (event.kind, amount_ok, status) {
            (WebhookKind::Ignored, _, _) => WebhookOutcome::Ignored,
            (WebhookKind::Failed, _, _) => {
                append_event(&mut tx, order_id, "PAYMENT_FAILED", None, None, None, None).await?;
                WebhookOutcome::Failed { order_id }
            }
            (WebhookKind::Succeeded, false, _) => {
                tracing::error!(%order_id, expected_amount, got = event.amount_vnd, "payment amount mismatch");
                append_event(&mut tx, order_id, "PAYMENT_AMOUNT_MISMATCH", None, None, None, None).await?;
                WebhookOutcome::AmountMismatch { order_id }
            }
            (WebhookKind::Succeeded, true, OrderStatus::Pending) => {
                apply_transition(&mut tx, order_id, status, OrderStatus::Paid, None, "PAYMENT_SUCCEEDED", None).await?;
                WebhookOutcome::Paid { order_id }
            }
            (WebhookKind::Succeeded, true, OrderStatus::Cancelled) => {
                append_event(&mut tx, order_id, "REFUND_REQUIRED", None, None, None, Some("Payment arrived after cancellation"))
                    .await?;
                WebhookOutcome::LateAfterCancel { order_id }
            }
            (WebhookKind::Succeeded, true, _) => WebhookOutcome::AlreadyProcessed { order_id },
        };
        tx.commit().await?;
        Ok(outcome)
    }
}
