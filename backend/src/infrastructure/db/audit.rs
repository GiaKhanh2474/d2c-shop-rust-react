use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::domain::admin::{AuditEntry, AuditLog, AuditQuery};
use crate::domain::common::Page;
use crate::domain::error::AppResult;
use crate::domain::ports::AuditRepository;

#[derive(FromRow)]
struct AuditRow {
    id: Uuid,
    actor_id: Uuid,
    actor_email: String,
    action: String,
    target_type: String,
    target_id: Option<String>,
    before: Option<Json<Value>>,
    after: Option<Json<Value>>,
    ip: Option<String>,
    created_at: DateTime<Utc>,
    total: i64,
}

pub struct PgAuditRepository {
    pool: PgPool,
}

impl PgAuditRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AuditRepository for PgAuditRepository {
    async fn record(&self, e: &AuditEntry) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO audit_logs (actor_id, action, target_type, target_id, before, after, ip) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(e.actor_id)
        .bind(&e.action)
        .bind(&e.target_type)
        .bind(&e.target_id)
        .bind(e.before.as_ref().map(Json))
        .bind(e.after.as_ref().map(Json))
        .bind(&e.ip)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list(&self, query: &AuditQuery) -> AppResult<Page<AuditLog>> {
        let mut qb = QueryBuilder::<Postgres>::new(
            "SELECT a.id, a.actor_id, u.email AS actor_email, a.action, a.target_type, a.target_id, a.before, a.after, \
             a.ip, a.created_at, COUNT(*) OVER () AS total FROM audit_logs a JOIN users u ON u.id = a.actor_id WHERE TRUE",
        );
        if let Some(actor) = query.actor_id {
            qb.push(" AND a.actor_id = ").push_bind(actor);
        }
        if let Some(action) = &query.action {
            qb.push(" AND a.action = ").push_bind(action.clone());
        }
        if let Some(from) = query.from {
            qb.push(" AND a.created_at >= ").push_bind(from);
        }
        if let Some(to) = query.to {
            qb.push(" AND a.created_at < ").push_bind(to);
        }
        qb.push(" ORDER BY a.created_at DESC, a.id DESC LIMIT ")
            .push_bind(query.page.limit())
            .push(" OFFSET ")
            .push_bind(query.page.offset());
        let rows: Vec<AuditRow> = qb.build_query_as().fetch_all(&self.pool).await?;
        let total = rows.first().map(|r| r.total).unwrap_or(0);
        let items = rows
            .into_iter()
            .map(|r| AuditLog {
                id: r.id,
                actor_id: r.actor_id,
                actor_email: r.actor_email,
                action: r.action,
                target_type: r.target_type,
                target_id: r.target_id,
                before: r.before.map(|j| j.0),
                after: r.after.map(|j| j.0),
                ip: r.ip,
                created_at: r.created_at,
            })
            .collect();
        Ok(Page::new(items, query.page, total))
    }
}
