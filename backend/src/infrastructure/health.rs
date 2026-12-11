//! Readiness: PostgreSQL and Redis must both answer (NFR-010).

use async_trait::async_trait;
use redis::aio::ConnectionManager;
use sqlx::PgPool;

use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::HealthCheck;

pub struct DependencyHealth {
    pool: PgPool,
    redis: ConnectionManager,
}

impl DependencyHealth {
    pub fn new(pool: PgPool, redis: ConnectionManager) -> Self {
        Self { pool, redis }
    }
}

#[async_trait]
impl HealthCheck for DependencyHealth {
    async fn ready(&self) -> AppResult<()> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Unavailable(format!("database not ready: {e}")))?;
        let mut conn = self.redis.clone();
        let _: String = redis::cmd("PING")
            .query_async(&mut conn)
            .await
            .map_err(|e| AppError::Unavailable(format!("redis not ready: {e}")))?;
        Ok(())
    }
}
