//! `Idempotency-Key` storage (NFR-012, ADR-0004). Keys live 24 hours.

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use sqlx::types::Json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::common::{IdempotencyBegin, IdempotencyState};
use crate::domain::error::AppResult;
use crate::domain::ports::IdempotencyRepository;

const KEY_TTL_HOURS: i64 = 24;

pub struct PgIdempotencyRepository {
    pool: PgPool,
}

impl PgIdempotencyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl IdempotencyRepository for PgIdempotencyRepository {
    async fn begin(&self, r: &IdempotencyBegin) -> AppResult<IdempotencyState> {
        let now = Utc::now();
        // An expired key is replaced as if it had never been used.
        let claimed = sqlx::query(
            "INSERT INTO idempotency_keys (user_id, key, method, path, request_hash, state, expires_at) \
             VALUES ($1, $2, $3, $4, $5, 'IN_PROGRESS', $6) \
             ON CONFLICT (user_id, key) DO UPDATE SET method = EXCLUDED.method, path = EXCLUDED.path, \
               request_hash = EXCLUDED.request_hash, state = 'IN_PROGRESS', response_status = NULL, \
               response_body = NULL, created_at = now(), expires_at = EXCLUDED.expires_at \
             WHERE idempotency_keys.expires_at <= $7",
        )
        .bind(r.user_id)
        .bind(&r.key)
        .bind(&r.method)
        .bind(&r.path)
        .bind(&r.request_hash)
        .bind(now + Duration::hours(KEY_TTL_HOURS))
        .bind(now)
        .execute(&self.pool)
        .await?;
        if claimed.rows_affected() == 1 {
            return Ok(IdempotencyState::Started);
        }

        let existing: Option<(String, String, Vec<u8>, String, Option<i32>, Option<Json<Value>>)> = sqlx::query_as(
            "SELECT method, path, request_hash, state, response_status, response_body FROM idempotency_keys \
             WHERE user_id = $1 AND key = $2",
        )
        .bind(r.user_id)
        .bind(&r.key)
        .fetch_optional(&self.pool)
        .await?;
        let Some((method, path, hash, state, status, body)) = existing else {
            // Released between our insert attempt and this read: the caller may retry.
            return Ok(IdempotencyState::InProgress);
        };
        if method != r.method || path != r.path || hash != r.request_hash {
            return Ok(IdempotencyState::Mismatch);
        }
        match (state.as_str(), status, body) {
            ("COMPLETED", Some(status), Some(body)) => {
                Ok(IdempotencyState::Replay { status: u16::try_from(status).unwrap_or(200), body: body.0 })
            }
            _ => Ok(IdempotencyState::InProgress),
        }
    }

    async fn complete(&self, user_id: Uuid, key: &str, status: u16, body: &Value) -> AppResult<()> {
        sqlx::query(
            "UPDATE idempotency_keys SET state = 'COMPLETED', response_status = $3, response_body = $4 \
             WHERE user_id = $1 AND key = $2",
        )
        .bind(user_id)
        .bind(key)
        .bind(i32::from(status))
        .bind(Json(body))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn release(&self, user_id: Uuid, key: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM idempotency_keys WHERE user_id = $1 AND key = $2 AND state = 'IN_PROGRESS'")
            .bind(user_id)
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn purge_expired(&self, now: DateTime<Utc>) -> AppResult<u64> {
        let result = sqlx::query("DELETE FROM idempotency_keys WHERE expires_at <= $1").bind(now).execute(&self.pool).await?;
        Ok(result.rows_affected())
    }
}
