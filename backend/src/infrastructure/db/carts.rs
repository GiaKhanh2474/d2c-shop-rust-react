use async_trait::async_trait;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::domain::cart::{Cart, CartItem};
use crate::domain::error::AppResult;
use crate::domain::ports::CartRepository;

#[derive(FromRow)]
struct CartRow {
    id: Uuid,
    variant_id: Uuid,
    product_id: Uuid,
    product_name: String,
    product_slug: String,
    thumbnail_url: Option<String>,
    size: Option<String>,
    color: Option<String>,
    quantity: i32,
    unit_price_vnd: i64,
    available_stock: i32,
}

pub struct PgCartRepository {
    pool: PgPool,
}

impl PgCartRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CartRepository for PgCartRepository {
    async fn get(&self, user_id: Uuid) -> AppResult<Cart> {
        let rows: Vec<CartRow> = sqlx::query_as(
            "SELECT ci.id, ci.variant_id, p.id AS product_id, p.name AS product_name, p.slug AS product_slug, \
             p.thumbnail_url, v.size, v.color, ci.quantity, v.price_vnd AS unit_price_vnd, \
             CASE WHEN v.is_active AND p.status = 'ACTIVE' THEN v.stock ELSE 0 END AS available_stock \
             FROM cart_items ci \
             JOIN product_variants v ON v.id = ci.variant_id \
             JOIN products p ON p.id = v.product_id \
             WHERE ci.user_id = $1 ORDER BY ci.created_at, ci.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(Cart::from_items(
            rows.into_iter()
                .map(|r| CartItem {
                    id: r.id,
                    variant_id: r.variant_id,
                    product_id: r.product_id,
                    product_name: r.product_name,
                    product_slug: r.product_slug,
                    thumbnail_url: r.thumbnail_url,
                    size: r.size,
                    color: r.color,
                    quantity: r.quantity,
                    unit_price_vnd: r.unit_price_vnd,
                    line_total_vnd: 0,
                    available_stock: r.available_stock,
                })
                .collect(),
        ))
    }

    async fn item_variant(&self, user_id: Uuid, item_id: Uuid) -> AppResult<Option<Uuid>> {
        let row: Option<(Uuid,)> = sqlx::query_as("SELECT variant_id FROM cart_items WHERE id = $1 AND user_id = $2")
            .bind(item_id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| r.0))
    }

    async fn quantity_of(&self, user_id: Uuid, variant_id: Uuid) -> AppResult<i32> {
        let row: Option<(i32,)> = sqlx::query_as("SELECT quantity FROM cart_items WHERE user_id = $1 AND variant_id = $2")
            .bind(user_id)
            .bind(variant_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| r.0).unwrap_or(0))
    }

    async fn add(&self, user_id: Uuid, variant_id: Uuid, quantity: i32) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO cart_items (user_id, variant_id, quantity) VALUES ($1, $2, $3) \
             ON CONFLICT (user_id, variant_id) DO UPDATE \
             SET quantity = cart_items.quantity + EXCLUDED.quantity, updated_at = now()",
        )
        .bind(user_id)
        .bind(variant_id)
        .bind(quantity)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn set_quantity(&self, user_id: Uuid, item_id: Uuid, quantity: i32) -> AppResult<bool> {
        let result = sqlx::query("UPDATE cart_items SET quantity = $3, updated_at = now() WHERE id = $1 AND user_id = $2")
            .bind(item_id)
            .bind(user_id)
            .bind(quantity)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() == 1)
    }

    async fn remove(&self, user_id: Uuid, item_id: Uuid) -> AppResult<bool> {
        let result = sqlx::query("DELETE FROM cart_items WHERE id = $1 AND user_id = $2")
            .bind(item_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() == 1)
    }
}
