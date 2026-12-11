use async_trait::async_trait;
use sqlx::PgPool;

use super::orders::{CouponRow, COUPON_COLS};
use crate::domain::error::AppResult;
use crate::domain::order::{Coupon, CouponInput};
use crate::domain::ports::CouponRepository;

pub struct PgCouponRepository {
    pool: PgPool,
}

impl PgCouponRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CouponRepository for PgCouponRepository {
    async fn find_by_code(&self, code: &str) -> AppResult<Option<Coupon>> {
        let row: Option<CouponRow> = sqlx::query_as(&format!("SELECT {COUPON_COLS} FROM coupons WHERE code = $1"))
            .bind(code)
            .fetch_optional(&self.pool)
            .await?;
        row.map(CouponRow::into_coupon).transpose()
    }

    async fn list(&self) -> AppResult<Vec<Coupon>> {
        let rows: Vec<CouponRow> = sqlx::query_as(&format!("SELECT {COUPON_COLS} FROM coupons ORDER BY created_at DESC, id"))
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(CouponRow::into_coupon).collect()
    }

    async fn create(&self, input: &CouponInput) -> AppResult<Coupon> {
        let row: CouponRow = sqlx::query_as(&format!(
            "INSERT INTO coupons (code, kind, value, min_order_vnd, max_discount_vnd, starts_at, ends_at, usage_limit) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {COUPON_COLS}"
        ))
        .bind(&input.code)
        .bind(input.kind.as_str())
        .bind(input.value)
        .bind(input.min_order_vnd)
        .bind(input.max_discount_vnd)
        .bind(input.starts_at)
        .bind(input.ends_at)
        .bind(input.usage_limit)
        .fetch_one(&self.pool)
        .await?;
        row.into_coupon()
    }
}
