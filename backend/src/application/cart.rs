//! Persistent server-side cart (FR-030, FR-031).

use std::sync::Arc;

use uuid::Uuid;

use crate::domain::cart::{Cart, MAX_CART_QUANTITY};
use crate::domain::catalog::VariantInfo;
use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{CartRepository, CatalogRepository};
use crate::domain::user::{Actor, Role};

pub struct CartService {
    carts: Arc<dyn CartRepository>,
    catalog: Arc<dyn CatalogRepository>,
}

impl CartService {
    pub fn new(carts: Arc<dyn CartRepository>, catalog: Arc<dyn CatalogRepository>) -> Self {
        Self { carts, catalog }
    }

    pub async fn get(&self, actor: &Actor) -> AppResult<Cart> {
        actor.require(&[Role::Buyer])?;
        self.carts.get(actor.id).await
    }

    pub async fn add(&self, actor: &Actor, variant_id: Uuid, quantity: i32) -> AppResult<Cart> {
        actor.require(&[Role::Buyer])?;
        validate_quantity(quantity)?;
        let info = self.sellable_variant(variant_id).await?;
        let wanted = self.carts.quantity_of(actor.id, variant_id).await? + quantity;
        if wanted > MAX_CART_QUANTITY {
            return Err(AppError::field("quantity", "total quantity per item must be at most 999"));
        }
        if wanted > info.stock {
            return Err(AppError::OutOfStock { variant_ids: vec![variant_id] });
        }
        self.carts.add(actor.id, variant_id, quantity).await?;
        self.carts.get(actor.id).await
    }

    pub async fn set_quantity(&self, actor: &Actor, item_id: Uuid, quantity: i32) -> AppResult<Cart> {
        actor.require(&[Role::Buyer])?;
        validate_quantity(quantity)?;
        let variant_id =
            self.carts.item_variant(actor.id, item_id).await?.ok_or_else(|| AppError::not_found("cart item"))?;
        let info = self.sellable_variant(variant_id).await?;
        if quantity > info.stock {
            return Err(AppError::OutOfStock { variant_ids: vec![variant_id] });
        }
        if !self.carts.set_quantity(actor.id, item_id, quantity).await? {
            return Err(AppError::not_found("cart item"));
        }
        self.carts.get(actor.id).await
    }

    pub async fn remove(&self, actor: &Actor, item_id: Uuid) -> AppResult<Cart> {
        actor.require(&[Role::Buyer])?;
        if !self.carts.remove(actor.id, item_id).await? {
            return Err(AppError::not_found("cart item"));
        }
        self.carts.get(actor.id).await
    }

    async fn sellable_variant(&self, variant_id: Uuid) -> AppResult<VariantInfo> {
        self.catalog
            .variant_info(variant_id)
            .await?
            .filter(|v| v.sellable)
            .ok_or_else(|| AppError::not_found("product variant"))
    }
}

fn validate_quantity(quantity: i32) -> AppResult<()> {
    if (1..=MAX_CART_QUANTITY).contains(&quantity) {
        Ok(())
    } else {
        Err(AppError::field("quantity", "must be between 1 and 999"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{actor, MemCarts, MemCatalog};

    fn setup(stock: i32, sellable: bool) -> (CartService, Uuid) {
        let catalog = Arc::new(MemCatalog::default());
        let variant_id = Uuid::new_v4();
        catalog.variants.lock().unwrap().insert(
            variant_id,
            VariantInfo { variant_id, product_id: Uuid::new_v4(), sellable, price_vnd: 100_000, stock },
        );
        (CartService::new(Arc::new(MemCarts::default()), catalog), variant_id)
    }

    #[tokio::test]
    async fn add_merges_quantities_within_stock() {
        let (service, variant) = setup(5, true);
        let buyer = actor(Role::Buyer);
        service.add(&buyer, variant, 2).await.unwrap();
        let cart = service.add(&buyer, variant, 3).await.unwrap();
        assert_eq!(cart.items.len(), 1);
        assert_eq!(cart.items[0].quantity, 5);
        assert_eq!(cart.subtotal_vnd, 500_000);
        assert!(matches!(service.add(&buyer, variant, 1).await, Err(AppError::OutOfStock { .. })));
    }

    #[tokio::test]
    async fn rejects_unsellable_variants_bad_quantities_and_non_buyers() {
        let (service, variant) = setup(5, false);
        let buyer = actor(Role::Buyer);
        assert!(matches!(service.add(&buyer, variant, 1).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.add(&buyer, Uuid::new_v4(), 1).await, Err(AppError::NotFound(_))));
        assert!(service.add(&buyer, variant, 0).await.is_err());
        assert!(service.add(&buyer, variant, 1000).await.is_err());
        assert!(matches!(service.get(&actor(Role::Seller)).await, Err(AppError::Forbidden(_))));
    }

    #[tokio::test]
    async fn update_and_remove_items() {
        let (service, variant) = setup(10, true);
        let buyer = actor(Role::Buyer);
        let cart = service.add(&buyer, variant, 1).await.unwrap();
        let item = cart.items[0].id;
        assert_eq!(service.set_quantity(&buyer, item, 4).await.unwrap().items[0].quantity, 4);
        assert!(matches!(service.set_quantity(&buyer, item, 11).await, Err(AppError::OutOfStock { .. })));

        let other = actor(Role::Buyer);
        assert!(matches!(service.set_quantity(&other, item, 1).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.remove(&other, item).await, Err(AppError::NotFound(_))));

        assert!(service.remove(&buyer, item).await.unwrap().is_empty());
        assert!(service.get(&buyer).await.unwrap().is_empty());
    }
}
