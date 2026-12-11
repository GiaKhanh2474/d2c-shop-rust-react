//! PostgreSQL repositories. Every query is parameterized (`bind` / `push_bind`), never string-built
//! from input (NFR-002).

pub mod addresses;
pub mod audit;
pub mod carts;
pub mod catalog;
pub mod coupons;
pub mod idempotency;
pub mod orders;
pub mod payments;
pub mod reviews;
pub mod tokens;
pub mod users;

use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::domain::error::{AppError, AppResult};

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &err {
            match db.code().as_deref() {
                Some("23505") => return AppError::Conflict("A resource with the same unique value already exists".into()),
                Some("23503") => return AppError::validation("A referenced resource does not exist"),
                Some("23514") => return AppError::Conflict("The change violates a data constraint".into()),
                Some("23001") => return AppError::Conflict("This record is immutable".into()),
                _ => {}
            }
        }
        match err {
            sqlx::Error::PoolTimedOut => AppError::Unavailable("Database is busy, please retry".into()),
            other => AppError::Internal(format!("database error: {other}")),
        }
    }
}

pub async fn connect(url: &str, max_connections: u32) -> anyhow::Result<PgPool> {
    Ok(PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(url)
        .await?)
}

/// Escapes `%`, `_` and `\` for use inside an ILIKE pattern.
pub(crate) fn escape_like(value: &str) -> String {
    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

pub(crate) fn invalid_data(what: &str) -> AppError {
    AppError::Internal(format!("invalid {what} stored in database"))
}

/// Appends one row to the append-only inventory ledger (FR-062).
pub(crate) async fn record_movement(
    conn: &mut PgConnection,
    variant_id: Uuid,
    order_id: Option<Uuid>,
    actor_id: Option<Uuid>,
    delta: i32,
    reason: &str,
) -> AppResult<()> {
    sqlx::query("INSERT INTO inventory_movements (variant_id, order_id, actor_id, delta, reason) VALUES ($1, $2, $3, $4, $5)")
        .bind(variant_id)
        .bind(order_id)
        .bind(actor_id)
        .bind(delta)
        .bind(reason)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_patterns_are_escaped() {
        assert_eq!(escape_like("50%_off\\"), "50\\%\\_off\\\\");
        assert_eq!(escape_like("áo"), "áo");
    }
}
