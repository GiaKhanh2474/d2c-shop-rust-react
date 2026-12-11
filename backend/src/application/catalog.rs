//! Catalog reads with Redis cache-aside, and seller/admin catalog writes (FR-020..027, NFR-016).

use std::future::Future;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domain::admin::AuditEntry;
use crate::domain::catalog::{
    is_valid_slug, slugify, Category, ProductDetail, ProductInput, ProductQuery, ProductStatus, ProductSummary,
    SellerProductQuery,
};
use crate::domain::common::{char_len, clean_optional, required_text, Page, PageRequest};
use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{AuditRepository, Cache, CatalogRepository};
use crate::domain::user::{Actor, Role};

pub struct CatalogService {
    repo: Arc<dyn CatalogRepository>,
    cache: Arc<dyn Cache>,
    audit: Arc<dyn AuditRepository>,
    ttl_secs: u64,
}

impl CatalogService {
    pub fn new(repo: Arc<dyn CatalogRepository>, cache: Arc<dyn Cache>, audit: Arc<dyn AuditRepository>, ttl_secs: u64) -> Self {
        Self { repo, cache, audit, ttl_secs }
    }

    /// Cache-aside: keys embed the catalog version, so one INCR invalidates every entry (T-06).
    async fn cached<T, F, Fut>(&self, suffix: &str, load: F) -> AppResult<T>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: Future<Output = AppResult<T>>,
    {
        let version = self.cache.catalog_version().await;
        let key = format!("catalog:v{version}:{suffix}");
        if let Some(raw) = self.cache.get(&key).await {
            if let Ok(value) = serde_json::from_str(&raw) {
                return Ok(value);
            }
        }
        let value = load().await?;
        if let Ok(raw) = serde_json::to_string(&value) {
            self.cache.set(&key, &raw, self.ttl_secs).await;
        }
        Ok(value)
    }

    pub async fn categories(&self) -> AppResult<Vec<Category>> {
        self.cached("categories", || self.repo.list_categories()).await
    }

    pub async fn search(&self, query: ProductQuery) -> AppResult<Page<ProductSummary>> {
        let query = query.normalize()?;
        let key = format!("products:{}", hex::encode(Sha256::digest(query.cache_key().as_bytes())));
        self.cached(&key, || self.repo.search(&query)).await
    }

    pub async fn product(&self, slug: &str) -> AppResult<ProductDetail> {
        if !is_valid_slug(slug) {
            return Err(AppError::not_found("product"));
        }
        let found: Option<ProductDetail> = self
            .cached(&format!("product:{slug}"), || async {
                Ok(self.repo.find_by_slug(slug).await?.filter(|p| p.status == ProductStatus::Active))
            })
            .await?;
        found.ok_or_else(|| AppError::not_found("product"))
    }

    pub async fn create_category(&self, actor: &Actor, name: &str, parent_id: Option<Uuid>) -> AppResult<Category> {
        actor.require(&[Role::Admin])?;
        let name = required_text("name", name, 1, 100)?;
        let slug = slugify(&name);
        if slug.is_empty() {
            return Err(AppError::field("name", "must contain letters or digits"));
        }
        let category = self.repo.create_category(&name, &slug, parent_id).await.map_err(|e| match e {
            AppError::Conflict(_) => AppError::Conflict("A category with this name already exists".into()),
            other => other,
        })?;
        self.audit
            .record(&AuditEntry::new(actor, "CATEGORY_CREATE", "category", category.id).after(json!(category)))
            .await?;
        self.cache.bump_catalog_version().await;
        Ok(category)
    }

    pub async fn seller_products(
        &self,
        actor: &Actor,
        q: Option<String>,
        status: Option<ProductStatus>,
        page: PageRequest,
    ) -> AppResult<Page<ProductDetail>> {
        actor.require(&[Role::Seller, Role::Admin])?;
        let q = clean_optional(q);
        if q.as_deref().is_some_and(|v| char_len(v) > 100) {
            return Err(AppError::field("q", "must be at most 100 characters"));
        }
        let seller_id = (!actor.is_admin()).then_some(actor.id);
        self.repo.list_for_seller(&SellerProductQuery { seller_id, q, status, page }).await
    }

    pub async fn seller_product(&self, actor: &Actor, id: Uuid) -> AppResult<ProductDetail> {
        actor.require(&[Role::Seller, Role::Admin])?;
        let product = self.repo.find_by_id(id).await?.ok_or_else(|| AppError::not_found("product"))?;
        ensure_owner(actor, &product)?;
        Ok(product)
    }

    pub async fn create_product(&self, actor: &Actor, input: ProductInput) -> AppResult<ProductDetail> {
        actor.require(&[Role::Seller, Role::Admin])?;
        let input = input.normalize()?;
        let base = match slugify(&input.name) {
            s if s.is_empty() => "san-pham".to_string(),
            s => s,
        };
        let slug = format!("{base}-{}", &Uuid::new_v4().simple().to_string()[..6]);
        let product = self.repo.create_product(actor.id, &slug, &input).await?;
        if actor.is_admin() {
            self.audit
                .record(
                    &AuditEntry::new(actor, "PRODUCT_CREATE", "product", product.summary.id)
                        .after(json!({ "name": product.summary.name, "status": product.status })),
                )
                .await?;
        }
        self.cache.bump_catalog_version().await;
        Ok(product)
    }

    pub async fn update_product(&self, actor: &Actor, id: Uuid, input: ProductInput) -> AppResult<ProductDetail> {
        actor.require(&[Role::Seller, Role::Admin])?;
        let existing = self.repo.find_by_id(id).await?.ok_or_else(|| AppError::not_found("product"))?;
        ensure_owner(actor, &existing)?;
        let input = input.normalize()?;
        let product = self.repo.update_product(actor.id, id, &input).await?;
        if actor.is_admin() {
            self.audit
                .record(
                    &AuditEntry::new(actor, "PRODUCT_UPDATE", "product", id)
                        .before(json!({ "name": existing.summary.name, "status": existing.status }))
                        .after(json!({ "name": product.summary.name, "status": product.status })),
                )
                .await?;
        }
        self.cache.bump_catalog_version().await;
        Ok(product)
    }
}

/// Sellers only see their own products; others look like they do not exist (no IDOR).
fn ensure_owner(actor: &Actor, product: &ProductDetail) -> AppResult<()> {
    if actor.is_admin() || product.seller_id == actor.id {
        Ok(())
    } else {
        Err(AppError::not_found("product"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::application::testing::{actor, product_input, sample_product, MemAudit, MemCache, MemCatalog};
    use crate::domain::catalog::ProductSort;

    fn setup() -> (CatalogService, Arc<MemCatalog>, Arc<MemCache>, Arc<MemAudit>) {
        let repo = Arc::new(MemCatalog::default());
        let cache = Arc::new(MemCache::default());
        let audit = Arc::new(MemAudit::default());
        (CatalogService::new(repo.clone(), cache.clone(), audit.clone(), 300), repo, cache, audit)
    }

    fn query() -> ProductQuery {
        ProductQuery {
            q: None,
            category: None,
            min_price: None,
            max_price: None,
            min_rating: None,
            size: None,
            color: None,
            sort: ProductSort::Newest,
            page: PageRequest::default(),
        }
    }

    #[tokio::test]
    async fn search_is_cached_until_catalog_changes() {
        let (service, repo, _cache, _) = setup();
        service.search(query()).await.unwrap();
        service.search(query()).await.unwrap();
        assert_eq!(repo.search_calls.load(Ordering::SeqCst), 1, "second read must hit the cache");

        let seller = actor(Role::Seller);
        service.create_product(&seller, product_input()).await.unwrap();
        service.search(query()).await.unwrap();
        assert_eq!(repo.search_calls.load(Ordering::SeqCst), 2, "a write must invalidate cached pages");
    }

    #[tokio::test]
    async fn invalid_query_is_rejected_before_cache() {
        let (service, repo, _, _) = setup();
        let bad = ProductQuery { min_price: Some(10), max_price: Some(1), ..query() };
        assert!(service.search(bad).await.is_err());
        assert_eq!(repo.search_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn product_detail_hides_non_active_products() {
        let (service, repo, _, _) = setup();
        let seller = actor(Role::Seller);
        let mut draft = sample_product(seller.id);
        draft.status = ProductStatus::Draft;
        let slug = draft.summary.slug.clone();
        repo.products.lock().unwrap().push(draft);
        assert!(matches!(service.product(&slug).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.product("Bad Slug!").await, Err(AppError::NotFound(_))));

        let active = sample_product(seller.id);
        let slug = active.summary.slug.clone();
        repo.products.lock().unwrap().push(active);
        // Cached negative result for the draft must not affect another slug.
        assert_eq!(service.product(&slug).await.unwrap().summary.slug, slug);
    }

    #[tokio::test]
    async fn categories_are_cached_and_admin_only_to_create() {
        let (service, _, _, audit) = setup();
        assert!(service.categories().await.unwrap().is_empty());
        let buyer = actor(Role::Buyer);
        assert!(matches!(service.create_category(&buyer, "Sách", None).await, Err(AppError::Forbidden(_))));
        let admin = actor(Role::Admin);
        let created = service.create_category(&admin, "Sách & Truyện", None).await.unwrap();
        assert_eq!(created.slug, "sach-truyen");
        assert_eq!(audit.entries.lock().unwrap()[0].action, "CATEGORY_CREATE");
        assert_eq!(service.categories().await.unwrap().len(), 1, "cache invalidated after create");
        assert!(service.create_category(&admin, "!!!", None).await.is_err());
    }

    #[tokio::test]
    async fn sellers_can_only_touch_their_own_products() {
        let (service, repo, _, audit) = setup();
        let owner = actor(Role::Seller);
        let other = actor(Role::Seller);
        let product = sample_product(owner.id);
        let id = product.summary.id;
        repo.products.lock().unwrap().push(product);

        assert!(service.seller_product(&owner, id).await.is_ok());
        assert!(matches!(service.seller_product(&other, id).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.update_product(&other, id, product_input()).await, Err(AppError::NotFound(_))));
        assert!(service.update_product(&owner, id, product_input()).await.is_ok());
        assert!(audit.entries.lock().unwrap().is_empty(), "seller edits are not admin actions");

        let admin = actor(Role::Admin);
        service.update_product(&admin, id, product_input()).await.unwrap();
        assert_eq!(audit.entries.lock().unwrap()[0].action, "PRODUCT_UPDATE");

        let buyer = actor(Role::Buyer);
        assert!(matches!(service.create_product(&buyer, product_input()).await, Err(AppError::Forbidden(_))));
    }

    #[tokio::test]
    async fn seller_listing_scopes_to_owner() {
        let (service, repo, _, _) = setup();
        let seller = actor(Role::Seller);
        repo.products.lock().unwrap().push(sample_product(seller.id));
        repo.products.lock().unwrap().push(sample_product(Uuid::new_v4()));
        let mine = service.seller_products(&seller, None, None, PageRequest::default()).await.unwrap();
        assert_eq!(mine.total, 1);
        let all = service.seller_products(&actor(Role::Admin), None, None, PageRequest::default()).await.unwrap();
        assert_eq!(all.total, 2);
        assert!(service.seller_products(&seller, Some("x".repeat(101)), None, PageRequest::default()).await.is_err());
    }

    #[tokio::test]
    async fn create_product_generates_unique_slug() {
        let (service, _, _, audit) = setup();
        let admin = actor(Role::Admin);
        let a = service.create_product(&admin, product_input()).await.unwrap();
        let b = service.create_product(&admin, product_input()).await.unwrap();
        assert!(a.summary.slug.starts_with("ao-thun-cotton-"));
        assert_ne!(a.summary.slug, b.summary.slug);
        assert_eq!(audit.entries.lock().unwrap().len(), 2);
    }
}
