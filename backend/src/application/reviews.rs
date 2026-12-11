//! Reviews by verified buyers only (FR-070..072).

use std::sync::Arc;

use uuid::Uuid;

use crate::domain::common::{Page, PageRequest};
use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{Cache, ReviewRepository};
use crate::domain::review::{Review, ReviewInput};
use crate::domain::user::{Actor, Role};

pub struct ReviewService {
    reviews: Arc<dyn ReviewRepository>,
    cache: Arc<dyn Cache>,
}

impl ReviewService {
    pub fn new(reviews: Arc<dyn ReviewRepository>, cache: Arc<dyn Cache>) -> Self {
        Self { reviews, cache }
    }

    pub async fn create(&self, actor: &Actor, product_id: Uuid, input: ReviewInput) -> AppResult<Review> {
        actor.require(&[Role::Buyer])?;
        let input = input.normalize()?;
        if !self.reviews.has_delivered_purchase(actor.id, product_id).await? {
            return Err(AppError::ReviewNotAllowed);
        }
        let review = self.reviews.create(actor.id, product_id, &input).await.map_err(|e| match e {
            AppError::Conflict(_) => AppError::Conflict("You have already reviewed this product".into()),
            other => other,
        })?;
        // Rating average and count changed, so cached catalog pages are stale.
        self.cache.bump_catalog_version().await;
        Ok(review)
    }

    pub async fn list(&self, product_id: Uuid, page: PageRequest) -> AppResult<Page<Review>> {
        self.reviews.list(product_id, page).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{actor, MemCache, MemReviews};

    #[tokio::test]
    async fn only_buyers_with_delivered_orders_can_review_once() {
        let reviews = Arc::new(MemReviews::default());
        let cache = Arc::new(MemCache::default());
        let service = ReviewService::new(reviews.clone(), cache.clone());
        let buyer = actor(Role::Buyer);
        let product = Uuid::new_v4();
        let input = || ReviewInput { rating: 5, content: Some("Rất tốt".into()) };

        assert!(matches!(service.create(&buyer, product, input()).await, Err(AppError::ReviewNotAllowed)));
        reviews.delivered.lock().unwrap().push((buyer.id, product));
        let review = service.create(&buyer, product, input()).await.unwrap();
        assert_eq!(review.rating, 5);
        assert_eq!(cache.catalog_version().await, 1);
        assert!(matches!(service.create(&buyer, product, input()).await, Err(AppError::Conflict(_))));
        assert!(matches!(service.create(&actor(Role::Seller), product, input()).await, Err(AppError::Forbidden(_))));
        assert!(service.create(&buyer, product, ReviewInput { rating: 9, content: None }).await.is_err());
        assert_eq!(service.list(product, PageRequest::default()).await.unwrap().total, 1);
    }
}
