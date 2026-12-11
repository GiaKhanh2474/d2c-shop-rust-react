use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::{escape_like, invalid_data};
use crate::domain::common::Page;
use crate::domain::error::AppResult;
use crate::domain::ports::UserRepository;
use crate::domain::user::{NewUser, Role, User, UserQuery};

const COLS: &str = "id, email, full_name, role, is_active, created_at";

#[derive(FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    full_name: String,
    role: String,
    is_active: bool,
    created_at: DateTime<Utc>,
}

impl UserRow {
    fn into_user(self) -> AppResult<User> {
        Ok(User {
            id: self.id,
            email: self.email,
            full_name: self.full_name,
            role: Role::parse(&self.role).ok_or_else(|| invalid_data("role"))?,
            is_active: self.is_active,
            created_at: self.created_at,
        })
    }
}

#[derive(FromRow)]
struct CredentialRow {
    #[sqlx(flatten)]
    user: UserRow,
    password_hash: String,
}

#[derive(FromRow)]
struct UserPageRow {
    #[sqlx(flatten)]
    user: UserRow,
    total: i64,
}

pub struct PgUserRepository {
    pool: PgPool,
}

impl PgUserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl UserRepository for PgUserRepository {
    async fn find_credentials_by_email(&self, email: &str) -> AppResult<Option<(User, String)>> {
        let row: Option<CredentialRow> = sqlx::query_as(&format!("SELECT {COLS}, password_hash FROM users WHERE email = $1"))
            .bind(email)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|r| Ok((r.user.into_user()?, r.password_hash))).transpose()
    }

    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<User>> {
        let row: Option<UserRow> = sqlx::query_as(&format!("SELECT {COLS} FROM users WHERE id = $1"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(UserRow::into_user).transpose()
    }

    async fn create(&self, new_user: NewUser) -> AppResult<User> {
        let row: UserRow = sqlx::query_as(&format!(
            "INSERT INTO users (email, password_hash, full_name, role) VALUES ($1, $2, $3, $4) RETURNING {COLS}"
        ))
        .bind(&new_user.email)
        .bind(&new_user.password_hash)
        .bind(&new_user.full_name)
        .bind(new_user.role.as_str())
        .fetch_one(&self.pool)
        .await?;
        row.into_user()
    }

    async fn list(&self, query: &UserQuery) -> AppResult<Page<User>> {
        let mut qb = QueryBuilder::<Postgres>::new(format!("SELECT {COLS}, COUNT(*) OVER () AS total FROM users WHERE TRUE"));
        if let Some(text) = &query.q {
            let pattern = format!("%{}%", escape_like(text.trim()));
            qb.push(" AND (email ILIKE ").push_bind(pattern.clone()).push(" OR full_name ILIKE ").push_bind(pattern).push(")");
        }
        if let Some(role) = query.role {
            qb.push(" AND role = ").push_bind(role.as_str());
        }
        qb.push(" ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(query.page.limit())
            .push(" OFFSET ")
            .push_bind(query.page.offset());
        let rows: Vec<UserPageRow> = qb.build_query_as().fetch_all(&self.pool).await?;
        let total = rows.first().map(|r| r.total).unwrap_or(0);
        let items = rows.into_iter().map(|r| r.user.into_user()).collect::<AppResult<Vec<_>>>()?;
        Ok(Page::new(items, query.page, total))
    }

    async fn set_active(&self, id: Uuid, active: bool) -> AppResult<Option<User>> {
        let row: Option<UserRow> =
            sqlx::query_as(&format!("UPDATE users SET is_active = $2, updated_at = now() WHERE id = $1 RETURNING {COLS}"))
                .bind(id)
                .bind(active)
                .fetch_optional(&self.pool)
                .await?;
        row.map(UserRow::into_user).transpose()
    }

    async fn set_role(&self, id: Uuid, role: Role) -> AppResult<Option<User>> {
        let row: Option<UserRow> =
            sqlx::query_as(&format!("UPDATE users SET role = $2, updated_at = now() WHERE id = $1 RETURNING {COLS}"))
                .bind(id)
                .bind(role.as_str())
                .fetch_optional(&self.pool)
                .await?;
        row.map(UserRow::into_user).transpose()
    }
}
