use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::domain::common::{Page, PageRequest};
use crate::domain::error::AppResult;
use crate::domain::ports::ReviewRepository;
use crate::domain::review::{Review, ReviewInput};

#[derive(FromRow)]
struct ReviewRow {
    id: Uuid,
    product_id: Uuid,
    user_id: Uuid,
    user_name: String,
    rating: i16,
    content: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ReviewPageRow {
    #[sqlx(flatten)]
    review: ReviewRow,
    total: i64,
}

impl From<ReviewRow> for Review {
    fn from(r: ReviewRow) -> Self {
        Self {
            id: r.id,
            product_id: r.product_id,
            user_id: r.user_id,
            user_name: r.user_name,
            rating: r.rating,
            content: r.content,
            created_at: r.created_at,
        }
    }
}

pub struct PgReviewRepository {
    pool: PgPool,
}

impl PgReviewRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ReviewRepository for PgReviewRepository {
    async fn has_delivered_purchase(&self, user_id: Uuid, product_id: Uuid) -> AppResult<bool> {
        let (exists,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM orders o JOIN order_items oi ON oi.order_id = o.id \
             WHERE o.buyer_id = $1 AND oi.product_id = $2 AND o.status = 'DELIVERED')",
        )
        .bind(user_id)
        .bind(product_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(exists)
    }

    async fn create(&self, user_id: Uuid, product_id: Uuid, input: &ReviewInput) -> AppResult<Review> {
        let mut tx = self.pool.begin().await?;
        let (id,): (Uuid,) =
            sqlx::query_as("INSERT INTO reviews (product_id, user_id, rating, content) VALUES ($1, $2, $3, $4) RETURNING id")
                .bind(product_id)
                .bind(user_id)
                .bind(input.rating)
                .bind(&input.content)
                .fetch_one(&mut *tx)
                .await?;
        // Keep the denormalized rating in step, under the product row lock.
        sqlx::query(
            "UPDATE products p SET rating_avg = s.avg, rating_count = s.cnt \
             FROM (SELECT ROUND(AVG(rating)::numeric, 2) AS avg, COUNT(*)::int4 AS cnt FROM reviews WHERE product_id = $1) s \
             WHERE p.id = $1",
        )
        .bind(product_id)
        .execute(&mut *tx)
        .await?;
        let row: ReviewRow = sqlx::query_as(
            "SELECT r.id, r.product_id, r.user_id, u.full_name AS user_name, r.rating, r.content, r.created_at \
             FROM reviews r JOIN users u ON u.id = r.user_id WHERE r.id = $1",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.into())
    }

    async fn list(&self, product_id: Uuid, page: PageRequest) -> AppResult<Page<Review>> {
        let rows: Vec<ReviewPageRow> = sqlx::query_as(
            "SELECT r.id, r.product_id, r.user_id, u.full_name AS user_name, r.rating, r.content, r.created_at, \
             COUNT(*) OVER () AS total \
             FROM reviews r JOIN users u ON u.id = r.user_id WHERE r.product_id = $1 \
             ORDER BY r.created_at DESC, r.id DESC LIMIT $2 OFFSET $3",
        )
        .bind(product_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total = rows.first().map(|r| r.total).unwrap_or(0);
        Ok(Page::new(rows.into_iter().map(|r| r.review.into()).collect(), page, total))
    }
}
