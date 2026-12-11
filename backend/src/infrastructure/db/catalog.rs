use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use sqlx::{FromRow, PgConnection, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::{escape_like, invalid_data, record_movement};
use crate::domain::catalog::{
    Category, ProductDetail, ProductImage, ProductInput, ProductQuery, ProductSort, ProductStatus, ProductSummary,
    SellerProductQuery, Variant, VariantInfo, VariantInput,
};
use crate::domain::common::Page;
use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::CatalogRepository;

const SUMMARY_COLS: &str = "p.id, p.slug, p.name, p.thumbnail_url, p.min_price_vnd, p.max_price_vnd, \
    p.rating_avg::float8 AS rating_avg, p.rating_count, p.sold_count, \
    EXISTS (SELECT 1 FROM product_variants iv WHERE iv.product_id = p.id AND iv.is_active AND iv.stock > 0) AS in_stock";

const DETAIL_COLS: &str = "p.description, p.status, p.seller_id, c.id AS category_id, \
    c.parent_id AS category_parent_id, c.name AS category_name, c.slug AS category_slug";

#[derive(FromRow)]
struct SummaryRow {
    id: Uuid,
    slug: String,
    name: String,
    thumbnail_url: Option<String>,
    min_price_vnd: i64,
    max_price_vnd: i64,
    rating_avg: f64,
    rating_count: i32,
    sold_count: i32,
    in_stock: bool,
}

impl From<SummaryRow> for ProductSummary {
    fn from(r: SummaryRow) -> Self {
        Self {
            id: r.id,
            slug: r.slug,
            name: r.name,
            thumbnail_url: r.thumbnail_url,
            min_price_vnd: r.min_price_vnd,
            max_price_vnd: r.max_price_vnd,
            rating_avg: r.rating_avg,
            rating_count: r.rating_count,
            sold_count: r.sold_count,
            in_stock: r.in_stock,
        }
    }
}

#[derive(FromRow)]
struct SearchRow {
    #[sqlx(flatten)]
    summary: SummaryRow,
    total: i64,
}

#[derive(FromRow)]
struct ProductRow {
    #[sqlx(flatten)]
    summary: SummaryRow,
    description: String,
    status: String,
    seller_id: Uuid,
    category_id: Uuid,
    category_parent_id: Option<Uuid>,
    category_name: String,
    category_slug: String,
}

#[derive(FromRow)]
struct ProductPageRow {
    #[sqlx(flatten)]
    product: ProductRow,
    total: i64,
}

#[derive(FromRow)]
struct VariantRow {
    id: Uuid,
    product_id: Uuid,
    sku: String,
    size: Option<String>,
    color: Option<String>,
    price_vnd: i64,
    stock: i32,
}

#[derive(FromRow)]
struct ImageRow {
    product_id: Uuid,
    url: String,
    alt: String,
    position: i32,
}

#[derive(FromRow)]
struct CategoryRow {
    id: Uuid,
    parent_id: Option<Uuid>,
    name: String,
    slug: String,
}

impl From<CategoryRow> for Category {
    fn from(r: CategoryRow) -> Self {
        Self { id: r.id, parent_id: r.parent_id, name: r.name, slug: r.slug }
    }
}

#[derive(FromRow)]
struct VariantInfoRow {
    variant_id: Uuid,
    product_id: Uuid,
    sellable: bool,
    price_vnd: i64,
    stock: i32,
}

pub struct PgCatalogRepository {
    pool: PgPool,
}

impl PgCatalogRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn detail_select() -> String {
        format!("SELECT {SUMMARY_COLS}, {DETAIL_COLS} FROM products p JOIN categories c ON c.id = p.category_id")
    }

    /// Loads variants and images for many products with two queries (no N+1).
    async fn hydrate(&self, rows: Vec<ProductRow>) -> AppResult<Vec<ProductDetail>> {
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<Uuid> = rows.iter().map(|r| r.summary.id).collect();
        let variants: Vec<VariantRow> = sqlx::query_as(
            "SELECT id, product_id, sku, size, color, price_vnd, stock FROM product_variants \
             WHERE product_id = ANY($1) AND is_active ORDER BY product_id, price_vnd, sku",
        )
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        let images: Vec<ImageRow> = sqlx::query_as(
            "SELECT product_id, url, alt, position FROM product_images WHERE product_id = ANY($1) ORDER BY product_id, position",
        )
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;

        let mut variant_map: HashMap<Uuid, Vec<Variant>> = HashMap::new();
        for v in variants {
            variant_map.entry(v.product_id).or_default().push(Variant {
                id: v.id,
                sku: v.sku,
                size: v.size,
                color: v.color,
                price_vnd: v.price_vnd,
                stock: v.stock,
            });
        }
        let mut image_map: HashMap<Uuid, Vec<ProductImage>> = HashMap::new();
        for i in images {
            image_map.entry(i.product_id).or_default().push(ProductImage { url: i.url, alt: i.alt, position: i.position });
        }

        rows.into_iter()
            .map(|r| {
                let id = r.summary.id;
                Ok(ProductDetail {
                    summary: r.summary.into(),
                    description: r.description,
                    status: ProductStatus::parse(&r.status).ok_or_else(|| invalid_data("product status"))?,
                    category: Category {
                        id: r.category_id,
                        parent_id: r.category_parent_id,
                        name: r.category_name,
                        slug: r.category_slug,
                    },
                    seller_id: r.seller_id,
                    variants: variant_map.remove(&id).unwrap_or_default(),
                    images: image_map.remove(&id).unwrap_or_default(),
                })
            })
            .collect()
    }

    async fn first_detail(&self, row: Option<ProductRow>) -> AppResult<Option<ProductDetail>> {
        match row {
            Some(row) => Ok(self.hydrate(vec![row]).await?.into_iter().next()),
            None => Ok(None),
        }
    }
}

async fn insert_variant(conn: &mut PgConnection, product_id: Uuid, actor_id: Uuid, v: &VariantInput) -> AppResult<()> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO product_variants (id, product_id, sku, size, color, price_vnd, stock) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(product_id)
    .bind(&v.sku)
    .bind(&v.size)
    .bind(&v.color)
    .bind(v.price_vnd)
    .bind(v.stock)
    .execute(&mut *conn)
    .await?;
    if v.stock > 0 {
        record_movement(conn, id, None, Some(actor_id), v.stock, "INITIAL").await?;
    }
    Ok(())
}

async fn insert_images(conn: &mut PgConnection, product_id: Uuid, images: &[ProductImage]) -> AppResult<()> {
    for image in images {
        sqlx::query("INSERT INTO product_images (product_id, url, alt, position) VALUES ($1, $2, $3, $4)")
            .bind(product_id)
            .bind(&image.url)
            .bind(&image.alt)
            .bind(image.position)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[async_trait]
impl CatalogRepository for PgCatalogRepository {
    async fn list_categories(&self) -> AppResult<Vec<Category>> {
        let rows: Vec<CategoryRow> =
            sqlx::query_as("SELECT id, parent_id, name, slug FROM categories ORDER BY name").fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn create_category(&self, name: &str, slug: &str, parent_id: Option<Uuid>) -> AppResult<Category> {
        let row: CategoryRow = sqlx::query_as(
            "INSERT INTO categories (name, slug, parent_id) VALUES ($1, $2, $3) RETURNING id, parent_id, name, slug",
        )
        .bind(name)
        .bind(slug)
        .bind(parent_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }

    async fn search(&self, query: &ProductQuery) -> AppResult<Page<ProductSummary>> {
        let mut qb = QueryBuilder::<Postgres>::new(format!(
            "SELECT {SUMMARY_COLS}, COUNT(*) OVER () AS total FROM products p WHERE p.status = 'ACTIVE'"
        ));
        if let Some(q) = &query.q {
            qb.push(" AND p.search_vector @@ plainto_tsquery('simple', f_unaccent(").push_bind(q.clone()).push("))");
        }
        if let Some(category) = &query.category {
            qb.push(
                " AND p.category_id IN (WITH RECURSIVE sub AS (SELECT id FROM categories WHERE slug = ",
            )
            .push_bind(category.clone())
            .push(" UNION ALL SELECT ch.id FROM categories ch JOIN sub ON ch.parent_id = sub.id) SELECT id FROM sub)");
        }
        if let Some(min) = query.min_price {
            qb.push(" AND p.max_price_vnd >= ").push_bind(min);
        }
        if let Some(max) = query.max_price {
            qb.push(" AND p.min_price_vnd <= ").push_bind(max);
        }
        if let Some(rating) = query.min_rating {
            qb.push(" AND p.rating_avg >= ").push_bind(i32::from(rating));
        }
        if let Some(size) = &query.size {
            qb.push(" AND EXISTS (SELECT 1 FROM product_variants v WHERE v.product_id = p.id AND v.is_active AND v.size = ")
                .push_bind(size.clone())
                .push(")");
        }
        if let Some(color) = &query.color {
            qb.push(" AND EXISTS (SELECT 1 FROM product_variants v WHERE v.product_id = p.id AND v.is_active AND v.color = ")
                .push_bind(color.clone())
                .push(")");
        }
        qb.push(match query.sort {
            ProductSort::Newest => " ORDER BY p.created_at DESC, p.id DESC",
            ProductSort::PriceAsc => " ORDER BY p.min_price_vnd ASC, p.id ASC",
            ProductSort::PriceDesc => " ORDER BY p.min_price_vnd DESC, p.id DESC",
            ProductSort::Rating => " ORDER BY p.rating_avg DESC, p.id DESC",
            ProductSort::BestSelling => " ORDER BY p.sold_count DESC, p.id DESC",
        });
        qb.push(" LIMIT ").push_bind(query.page.limit()).push(" OFFSET ").push_bind(query.page.offset());
        let rows: Vec<SearchRow> = qb.build_query_as().fetch_all(&self.pool).await?;
        let total = rows.first().map(|r| r.total).unwrap_or(0);
        Ok(Page::new(rows.into_iter().map(|r| r.summary.into()).collect(), query.page, total))
    }

    async fn find_by_slug(&self, slug: &str) -> AppResult<Option<ProductDetail>> {
        let row: Option<ProductRow> = sqlx::query_as(&format!("{} WHERE p.slug = $1", Self::detail_select()))
            .bind(slug)
            .fetch_optional(&self.pool)
            .await?;
        self.first_detail(row).await
    }

    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<ProductDetail>> {
        let row: Option<ProductRow> = sqlx::query_as(&format!("{} WHERE p.id = $1", Self::detail_select()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        self.first_detail(row).await
    }

    async fn list_for_seller(&self, query: &SellerProductQuery) -> AppResult<Page<ProductDetail>> {
        let mut qb = QueryBuilder::<Postgres>::new(format!(
            "SELECT {SUMMARY_COLS}, {DETAIL_COLS}, COUNT(*) OVER () AS total \
             FROM products p JOIN categories c ON c.id = p.category_id WHERE TRUE"
        ));
        if let Some(seller) = query.seller_id {
            qb.push(" AND p.seller_id = ").push_bind(seller);
        }
        if let Some(q) = &query.q {
            qb.push(" AND p.name ILIKE ").push_bind(format!("%{}%", escape_like(q)));
        }
        if let Some(status) = query.status {
            qb.push(" AND p.status = ").push_bind(status.as_str());
        }
        qb.push(" ORDER BY p.created_at DESC, p.id DESC LIMIT ")
            .push_bind(query.page.limit())
            .push(" OFFSET ")
            .push_bind(query.page.offset());
        let rows: Vec<ProductPageRow> = qb.build_query_as().fetch_all(&self.pool).await?;
        let total = rows.first().map(|r| r.total).unwrap_or(0);
        let items = self.hydrate(rows.into_iter().map(|r| r.product).collect()).await?;
        Ok(Page::new(items, query.page, total))
    }

    async fn create_product(&self, actor_id: Uuid, slug: &str, input: &ProductInput) -> AppResult<ProductDetail> {
        let product_id = Uuid::new_v4();
        let (min, max) = input.price_range();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO products (id, seller_id, category_id, name, slug, description, status, thumbnail_url, \
             min_price_vnd, max_price_vnd) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(product_id)
        .bind(actor_id)
        .bind(input.category_id)
        .bind(&input.name)
        .bind(slug)
        .bind(&input.description)
        .bind(input.status.as_str())
        .bind(input.thumbnail())
        .bind(min)
        .bind(max)
        .execute(&mut *tx)
        .await?;
        for variant in &input.variants {
            insert_variant(&mut tx, product_id, actor_id, variant).await?;
        }
        insert_images(&mut tx, product_id, &input.images).await?;
        tx.commit().await?;
        self.find_by_id(product_id).await?.ok_or_else(|| AppError::Internal("product missing after insert".into()))
    }

    async fn update_product(&self, actor_id: Uuid, product_id: Uuid, input: &ProductInput) -> AppResult<ProductDetail> {
        let (min, max) = input.price_range();
        let mut tx = self.pool.begin().await?;
        let locked: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM products WHERE id = $1 FOR UPDATE")
            .bind(product_id)
            .fetch_optional(&mut *tx)
            .await?;
        if locked.is_none() {
            return Err(AppError::not_found("product"));
        }
        sqlx::query(
            "UPDATE products SET category_id = $2, name = $3, description = $4, status = $5, thumbnail_url = $6, \
             min_price_vnd = $7, max_price_vnd = $8, updated_at = now() WHERE id = $1",
        )
        .bind(product_id)
        .bind(input.category_id)
        .bind(&input.name)
        .bind(&input.description)
        .bind(input.status.as_str())
        .bind(input.thumbnail())
        .bind(min)
        .bind(max)
        .execute(&mut *tx)
        .await?;

        let existing: HashMap<Uuid, i32> = sqlx::query_as::<_, (Uuid, i32)>(
            "SELECT id, stock FROM product_variants WHERE product_id = $1 AND is_active ORDER BY id FOR UPDATE",
        )
        .bind(product_id)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();

        let mut kept = HashSet::new();
        for variant in &input.variants {
            match variant.id {
                Some(id) => {
                    let old_stock = *existing
                        .get(&id)
                        .ok_or_else(|| AppError::field("variants.id", "does not belong to this product"))?;
                    sqlx::query(
                        "UPDATE product_variants SET sku = $2, size = $3, color = $4, price_vnd = $5, stock = $6, \
                         updated_at = now() WHERE id = $1",
                    )
                    .bind(id)
                    .bind(&variant.sku)
                    .bind(&variant.size)
                    .bind(&variant.color)
                    .bind(variant.price_vnd)
                    .bind(variant.stock)
                    .execute(&mut *tx)
                    .await?;
                    let delta = variant.stock - old_stock;
                    if delta != 0 {
                        record_movement(&mut tx, id, None, Some(actor_id), delta, "ADJUSTMENT").await?;
                    }
                    kept.insert(id);
                }
                None => insert_variant(&mut tx, product_id, actor_id, variant).await?,
            }
        }
        let removed: Vec<Uuid> = existing.keys().filter(|id| !kept.contains(*id)).copied().collect();
        if !removed.is_empty() {
            sqlx::query("UPDATE product_variants SET is_active = FALSE, updated_at = now() WHERE id = ANY($1)")
                .bind(&removed)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM product_images WHERE product_id = $1").bind(product_id).execute(&mut *tx).await?;
        insert_images(&mut tx, product_id, &input.images).await?;
        tx.commit().await?;
        self.find_by_id(product_id).await?.ok_or_else(|| AppError::not_found("product"))
    }

    async fn variant_info(&self, variant_id: Uuid) -> AppResult<Option<VariantInfo>> {
        let row: Option<VariantInfoRow> = sqlx::query_as(
            "SELECT v.id AS variant_id, v.product_id, (v.is_active AND p.status = 'ACTIVE') AS sellable, v.price_vnd, v.stock \
             FROM product_variants v JOIN products p ON p.id = v.product_id WHERE v.id = $1",
        )
        .bind(variant_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| VariantInfo {
            variant_id: r.variant_id,
            product_id: r.product_id,
            sellable: r.sellable,
            price_vnd: r.price_vnd,
            stock: r.stock,
        }))
    }
}
