//! Background workers (ADR-0005): the Redis Streams order-expiry consumer, the periodic sweeper
//! that guarantees expiry even if a job is lost, and the idempotency-key purge.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::task::JoinHandle;

use crate::application::orders::OrderService;
use crate::domain::ports::IdempotencyRepository;
use crate::infrastructure::redis::{ExpiryJob, OrderJobConsumer};

const PENDING_RESCAN: Duration = Duration::from_secs(30);
const SWEEP_INTERVAL: Duration = Duration::from_secs(60);
const PURGE_INTERVAL: Duration = Duration::from_secs(3600);
const RETRY_DELAY: Duration = Duration::from_secs(5);

pub fn spawn_all(
    consumer: OrderJobConsumer,
    orders: Arc<OrderService>,
    idempotency: Arc<dyn IdempotencyRepository>,
) -> Vec<JoinHandle<()>> {
    vec![
        tokio::spawn(expiry_consumer(consumer, orders.clone())),
        tokio::spawn(sweeper(orders)),
        tokio::spawn(purge_idempotency(idempotency)),
    ]
}

/// Handles one job. Returns true when it may be acknowledged (done, or malformed).
async fn handle(orders: &OrderService, job: &ExpiryJob) -> bool {
    let Some(order_id) = job.order_id else {
        tracing::warn!(stream_id = %job.stream_id, "dropping malformed expiry job");
        return true;
    };
    if job.due_at.is_some_and(|due| due > Utc::now()) {
        return false; // Not due yet: stays pending and is re-read later.
    }
    match orders.expire(order_id).await {
        Ok(expired) => {
            if expired {
                tracing::info!(%order_id, "expired unpaid order");
            }
            true
        }
        Err(err) => {
            tracing::warn!(%order_id, error = %err, "order expiry failed; will retry");
            false
        }
    }
}

async fn process(consumer: &OrderJobConsumer, orders: &OrderService, jobs: Vec<ExpiryJob>) {
    for job in jobs {
        if handle(orders, &job).await {
            if let Err(err) = consumer.ack(&job.stream_id).await {
                tracing::warn!(error = %err, "failed to ack expiry job");
            }
        }
    }
}

async fn expiry_consumer(consumer: OrderJobConsumer, orders: Arc<OrderService>) {
    while let Err(err) = consumer.ensure_group().await {
        tracing::warn!(error = %err, "cannot create consumer group; retrying");
        tokio::time::sleep(RETRY_DELAY).await;
    }
    let mut last_rescan = tokio::time::Instant::now();
    loop {
        match consumer.read_new(5_000).await {
            Ok(jobs) => process(&consumer, &orders, jobs).await,
            Err(err) => {
                tracing::warn!(error = %err, "reading order jobs failed");
                tokio::time::sleep(RETRY_DELAY).await;
            }
        }
        if last_rescan.elapsed() >= PENDING_RESCAN {
            last_rescan = tokio::time::Instant::now();
            match consumer.read_pending().await {
                Ok(jobs) => process(&consumer, &orders, jobs).await,
                Err(err) => tracing::warn!(error = %err, "reading pending order jobs failed"),
            }
        }
    }
}

async fn sweeper(orders: Arc<OrderService>) {
    let mut interval = tokio::time::interval(SWEEP_INTERVAL);
    loop {
        interval.tick().await;
        match orders.sweep_expired(Utc::now()).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(count = n, "sweeper expired unpaid orders"),
            Err(err) => tracing::warn!(error = %err, "order sweep failed"),
        }
    }
}

async fn purge_idempotency(repo: Arc<dyn IdempotencyRepository>) {
    let mut interval = tokio::time::interval(PURGE_INTERVAL);
    loop {
        interval.tick().await;
        match repo.purge_expired(Utc::now()).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(count = n, "purged expired idempotency keys"),
            Err(err) => tracing::warn!(error = %err, "idempotency purge failed"),
        }
    }
}
