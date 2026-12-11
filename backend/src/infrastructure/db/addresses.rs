use async_trait::async_trait;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::domain::error::AppResult;
use crate::domain::order::{Address, AddressInput};
use crate::domain::ports::AddressRepository;

const COLS: &str = "id, recipient_name, phone, line1, ward, district, province, is_default";

#[derive(FromRow)]
struct AddressRow {
    id: Uuid,
    recipient_name: String,
    phone: String,
    line1: String,
    ward: String,
    district: String,
    province: String,
    is_default: bool,
}

impl From<AddressRow> for Address {
    fn from(r: AddressRow) -> Self {
        Self {
            id: r.id,
            recipient_name: r.recipient_name,
            phone: r.phone,
            line1: r.line1,
            ward: r.ward,
            district: r.district,
            province: r.province,
            is_default: r.is_default,
        }
    }
}

pub struct PgAddressRepository {
    pool: PgPool,
}

impl PgAddressRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AddressRepository for PgAddressRepository {
    async fn list(&self, user_id: Uuid) -> AppResult<Vec<Address>> {
        let rows: Vec<AddressRow> =
            sqlx::query_as(&format!("SELECT {COLS} FROM addresses WHERE user_id = $1 ORDER BY is_default DESC, created_at"))
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn get(&self, user_id: Uuid, id: Uuid) -> AppResult<Option<Address>> {
        let row: Option<AddressRow> = sqlx::query_as(&format!("SELECT {COLS} FROM addresses WHERE id = $1 AND user_id = $2"))
            .bind(id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(Into::into))
    }

    async fn create(&self, user_id: Uuid, input: &AddressInput) -> AppResult<Address> {
        let mut tx = self.pool.begin().await?;
        let (count,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM addresses WHERE user_id = $1").bind(user_id).fetch_one(&mut *tx).await?;
        let make_default = input.is_default || count == 0;
        if make_default {
            sqlx::query("UPDATE addresses SET is_default = FALSE WHERE user_id = $1 AND is_default")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
        }
        let row: AddressRow = sqlx::query_as(&format!(
            "INSERT INTO addresses (user_id, recipient_name, phone, line1, ward, district, province, is_default) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {COLS}"
        ))
        .bind(user_id)
        .bind(&input.recipient_name)
        .bind(&input.phone)
        .bind(&input.line1)
        .bind(&input.ward)
        .bind(&input.district)
        .bind(&input.province)
        .bind(make_default)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.into())
    }

    async fn update(&self, user_id: Uuid, id: Uuid, input: &AddressInput) -> AppResult<Option<Address>> {
        let mut tx = self.pool.begin().await?;
        if input.is_default {
            sqlx::query("UPDATE addresses SET is_default = FALSE WHERE user_id = $1 AND is_default AND id <> $2")
                .bind(user_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        let row: Option<AddressRow> = sqlx::query_as(&format!(
            "UPDATE addresses SET recipient_name = $3, phone = $4, line1 = $5, ward = $6, district = $7, province = $8, \
             is_default = $9 WHERE id = $1 AND user_id = $2 RETURNING {COLS}"
        ))
        .bind(id)
        .bind(user_id)
        .bind(&input.recipient_name)
        .bind(&input.phone)
        .bind(&input.line1)
        .bind(&input.ward)
        .bind(&input.district)
        .bind(&input.province)
        .bind(input.is_default)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.map(Into::into))
    }

    async fn delete(&self, user_id: Uuid, id: Uuid) -> AppResult<bool> {
        let result = sqlx::query("DELETE FROM addresses WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() == 1)
    }
}
