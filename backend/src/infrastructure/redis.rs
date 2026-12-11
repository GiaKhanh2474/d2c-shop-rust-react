//! Redis adapters: cache-aside store, sliding-window rate limiter, Streams job queue (ADR-0005).

use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use redis::aio::ConnectionManager;
use redis::streams::{StreamReadOptions, StreamReadReply};
use redis::{AsyncCommands, RedisResult, Script};
use uuid::Uuid;

use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{Cache, JobQueue, RateLimiter};

pub const CATALOG_VERSION_KEY: &str = "catalog:version";
pub const ORDER_STREAM: &str = "jobs:orders";
pub const CONSUMER_GROUP: &str = "backend";

pub async fn connect(url: &str) -> anyhow::Result<ConnectionManager> {
    let client = redis::Client::open(url)?;
    Ok(ConnectionManager::new(client).await?)
}

// ------------------------------------------------------------------ cache

pub struct RedisCache {
    conn: ConnectionManager,
}

impl RedisCache {
    pub fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }
}

#[async_trait]
impl Cache for RedisCache {
    async fn get(&self, key: &str) -> Option<String> {
        let mut conn = self.conn.clone();
        match conn.get::<_, Option<String>>(key).await {
            Ok(value) => value,
            Err(err) => {
                tracing::warn!(error = %err, "cache get failed; falling back to database");
                None
            }
        }
    }

    async fn set(&self, key: &str, value: &str, ttl_secs: u64) {
        let mut conn = self.conn.clone();
        if let Err(err) = conn.set_ex::<_, _, ()>(key, value, ttl_secs).await {
            tracing::warn!(error = %err, "cache set failed");
        }
    }

    async fn catalog_version(&self) -> u64 {
        let mut conn = self.conn.clone();
        conn.get::<_, Option<u64>>(CATALOG_VERSION_KEY).await.ok().flatten().unwrap_or(0)
    }

    async fn bump_catalog_version(&self) {
        let mut conn = self.conn.clone();
        if let Err(err) = conn.incr::<_, _, i64>(CATALOG_VERSION_KEY, 1).await {
            // Entries still expire by TTL, so staleness is bounded.
            tracing::error!(error = %err, "failed to bump catalog cache version");
        }
    }
}

// ------------------------------------------------------------------ rate limiter

const SLIDING_WINDOW: &str = r#"
local key = KEYS[1]
local now = tonumber(ARGV[1])
local window = tonumber(ARGV[2])
local limit = tonumber(ARGV[3])
local member = ARGV[4]
redis.call('ZREMRANGEBYSCORE', key, 0, now - window)
local count = redis.call('ZCARD', key)
if count >= limit then
  local oldest = redis.call('ZRANGE', key, 0, 0, 'WITHSCORES')
  return {0, tonumber(oldest[2]) + window - now}
end
redis.call('ZADD', key, now, member)
redis.call('PEXPIRE', key, window)
return {1, 0}
"#;

pub struct RedisRateLimiter {
    conn: ConnectionManager,
    script: Script,
}

impl RedisRateLimiter {
    pub fn new(conn: ConnectionManager) -> Self {
        Self { conn, script: Script::new(SLIDING_WINDOW) }
    }
}

#[async_trait]
impl RateLimiter for RedisRateLimiter {
    async fn check(&self, key: &str, limit: u32, window_ms: u64) -> AppResult<()> {
        let mut conn = self.conn.clone();
        let now_ms = Utc::now().timestamp_millis();
        let member = format!("{now_ms}-{}", Uuid::new_v4().simple());
        let result: RedisResult<(i64, i64)> =
            self.script.key(key).arg(now_ms).arg(window_ms).arg(limit).arg(member).invoke_async(&mut conn).await;
        match result {
            Ok((1, _)) => Ok(()),
            Ok((_, retry_ms)) => {
                let retry_after_secs = (retry_ms.max(0) as u64).div_ceil(1000).max(1);
                Err(AppError::RateLimited { retry_after_secs })
            }
            Err(err) => Err(AppError::Unavailable(format!("rate limiter unavailable: {err}"))),
        }
    }
}

// ------------------------------------------------------------------ job queue

pub struct RedisJobQueue {
    conn: ConnectionManager,
}

impl RedisJobQueue {
    pub fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }
}

#[async_trait]
impl JobQueue for RedisJobQueue {
    async fn enqueue_order_expiry(&self, order_id: Uuid, due_at: DateTime<Utc>) -> AppResult<()> {
        let mut conn = self.conn.clone();
        let _: String = redis::cmd("XADD")
            .arg(ORDER_STREAM)
            .arg("MAXLEN")
            .arg("~")
            .arg(100_000)
            .arg("*")
            .arg("type")
            .arg("expire_order")
            .arg("order_id")
            .arg(order_id.to_string())
            .arg("due_at")
            .arg(due_at.timestamp())
            .query_async(&mut conn)
            .await
            .map_err(|e| AppError::Unavailable(format!("job queue unavailable: {e}")))?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExpiryJob {
    pub stream_id: String,
    /// `None` when the message is malformed; it is acknowledged and dropped.
    pub order_id: Option<Uuid>,
    pub due_at: Option<DateTime<Utc>>,
}

/// Consumer-group reader used by the expiry worker.
pub struct OrderJobConsumer {
    conn: ConnectionManager,
    consumer: String,
}

impl OrderJobConsumer {
    pub fn new(conn: ConnectionManager, consumer: String) -> Self {
        Self { conn, consumer }
    }

    pub async fn ensure_group(&self) -> RedisResult<()> {
        let mut conn = self.conn.clone();
        let result: RedisResult<String> = redis::cmd("XGROUP")
            .arg("CREATE")
            .arg(ORDER_STREAM)
            .arg(CONSUMER_GROUP)
            .arg("$")
            .arg("MKSTREAM")
            .query_async(&mut conn)
            .await;
        match result {
            Ok(_) => Ok(()),
            Err(err) if err.to_string().contains("BUSYGROUP") => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// New messages for this consumer (blocks up to `block_ms`).
    pub async fn read_new(&self, block_ms: usize) -> RedisResult<Vec<ExpiryJob>> {
        self.read(">", Some(block_ms)).await
    }

    /// Messages delivered to this consumer but not yet acknowledged (not due yet, or crashed mid-way).
    pub async fn read_pending(&self) -> RedisResult<Vec<ExpiryJob>> {
        self.read("0", None).await
    }

    async fn read(&self, id: &str, block_ms: Option<usize>) -> RedisResult<Vec<ExpiryJob>> {
        let mut conn = self.conn.clone();
        let mut options = StreamReadOptions::default().group(CONSUMER_GROUP, &self.consumer).count(100);
        if let Some(ms) = block_ms {
            options = options.block(ms);
        }
        let reply: Option<StreamReadReply> = conn.xread_options(&[ORDER_STREAM], &[id], &options).await?;
        Ok(reply.map(parse_jobs).unwrap_or_default())
    }

    pub async fn ack(&self, stream_id: &str) -> RedisResult<()> {
        let mut conn = self.conn.clone();
        let _: i64 = conn.xack(ORDER_STREAM, CONSUMER_GROUP, &[stream_id]).await?;
        Ok(())
    }
}

fn parse_jobs(reply: StreamReadReply) -> Vec<ExpiryJob> {
    reply
        .keys
        .into_iter()
        .flat_map(|key| key.ids)
        .map(|entry| ExpiryJob {
            order_id: entry.get::<String>("order_id").and_then(|v| v.parse().ok()),
            due_at: entry.get::<i64>("due_at").and_then(|ts| Utc.timestamp_opt(ts, 0).single()),
            stream_id: entry.id,
        })
        .collect()
}
