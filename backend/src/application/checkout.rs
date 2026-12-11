//! Quote and checkout (FR-033..035). The atomic stock reservation lives in the repository.

use std::sync::Arc;

use chrono::{Duration, Utc};
use uuid::Uuid;

use crate::domain::error::{AppError, AppResult};
use crate::domain::order::{normalize_coupon_code, price_order, Address, Order, PlaceOrder, Quote};
use crate::domain::ports::{AddressRepository, CartRepository, CouponRepository, JobQueue, OrderRepository};
use crate::domain::user::{Actor, Role};

pub struct CheckoutService {
    orders: Arc<dyn OrderRepository>,
    coupons: Arc<dyn CouponRepository>,
    addresses: Arc<dyn AddressRepository>,
    carts: Arc<dyn CartRepository>,
    queue: Arc<dyn JobQueue>,
    expiry: Duration,
}

impl CheckoutService {
    pub fn new(
        orders: Arc<dyn OrderRepository>,
        coupons: Arc<dyn CouponRepository>,
        addresses: Arc<dyn AddressRepository>,
        carts: Arc<dyn CartRepository>,
        queue: Arc<dyn JobQueue>,
        expiry_minutes: i64,
    ) -> Self {
        Self { orders, coupons, addresses, carts, queue, expiry: Duration::minutes(expiry_minutes) }
    }

    /// Prices the current cart without side effects.
    pub async fn quote(&self, actor: &Actor, address_id: Uuid, coupon_code: Option<String>) -> AppResult<Quote> {
        actor.require(&[Role::Buyer])?;
        let address = self.address(actor, address_id).await?;
        let cart = self.carts.get(actor.id).await?;
        if cart.is_empty() {
            return Err(AppError::validation("Your cart is empty"));
        }
        let coupon = match normalize_coupon_code(coupon_code)? {
            Some(code) => Some(
                self.coupons
                    .find_by_code(&code)
                    .await?
                    .ok_or_else(|| AppError::CouponInvalid("Coupon does not exist".into()))?,
            ),
            None => None,
        };
        let rules = self.orders.shipping_rules().await?;
        price_order(cart.subtotal_vnd, coupon.as_ref(), &rules, &address.province, Utc::now())
    }

    /// Creates a PENDING order, reserving stock atomically, then schedules its expiry.
    pub async fn place_order(&self, actor: &Actor, address_id: Uuid, coupon_code: Option<String>) -> AppResult<Order> {
        actor.require(&[Role::Buyer])?;
        let address = self.address(actor, address_id).await?;
        let coupon_code = normalize_coupon_code(coupon_code)?;
        let now = Utc::now();
        let expires_at = now + self.expiry;
        let order = self
            .orders
            .place_order(&PlaceOrder { order_id: Uuid::new_v4(), buyer_id: actor.id, address, coupon_code, now, expires_at })
            .await?;
        if let Err(err) = self.queue.enqueue_order_expiry(order.id, expires_at).await {
            // The periodic sweeper still expires the order (ADR-0005), so this is not fatal.
            tracing::warn!(order_id = %order.id, error = %err, "failed to enqueue order expiry job");
        }
        Ok(order)
    }

    async fn address(&self, actor: &Actor, address_id: Uuid) -> AppResult<Address> {
        self.addresses.get(actor.id, address_id).await?.ok_or_else(|| AppError::not_found("address"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{
        actor, sample_address, sample_coupon, FailingQueue, MemAddresses, MemCarts, MemCoupons, MemOrders, MemQueue,
    };

    struct Setup {
        service: CheckoutService,
        carts: Arc<MemCarts>,
        addresses: Arc<MemAddresses>,
        coupons: Arc<MemCoupons>,
        queue: Arc<MemQueue>,
        orders: Arc<MemOrders>,
    }

    fn setup() -> Setup {
        let orders = Arc::new(MemOrders::default());
        let carts = Arc::new(MemCarts::default());
        let addresses = Arc::new(MemAddresses::default());
        let coupons = Arc::new(MemCoupons::default());
        let queue = Arc::new(MemQueue::default());
        let service =
            CheckoutService::new(orders.clone(), coupons.clone(), addresses.clone(), carts.clone(), queue.clone(), 30);
        Setup { service, carts, addresses, coupons, queue, orders }
    }

    #[tokio::test]
    async fn quote_requires_items_and_own_address() {
        let s = setup();
        let buyer = actor(Role::Buyer);
        let address = s.addresses.insert(buyer.id, sample_address("Hà Nội"));
        assert!(matches!(s.service.quote(&buyer, address.id, None).await, Err(AppError::Validation { .. })));
        s.carts.insert(buyer.id, Uuid::new_v4(), 2);
        let quote = s.service.quote(&buyer, address.id, None).await.unwrap();
        assert_eq!(quote.subtotal_vnd, 200_000);
        assert_eq!(quote.shipping_fee_vnd, 30_000);
        assert_eq!(quote.total_vnd, 230_000);

        let stranger = actor(Role::Buyer);
        assert!(matches!(s.service.quote(&stranger, address.id, None).await, Err(AppError::NotFound(_))));
    }

    #[tokio::test]
    async fn quote_applies_coupons() {
        let s = setup();
        let buyer = actor(Role::Buyer);
        let address = s.addresses.insert(buyer.id, sample_address("Đà Nẵng"));
        s.carts.insert(buyer.id, Uuid::new_v4(), 3);
        s.coupons.coupons.lock().unwrap().push(sample_coupon("GIAM10"));
        let quote = s.service.quote(&buyer, address.id, Some("giam10".into())).await.unwrap();
        assert_eq!(quote.discount_vnd, 30_000);
        assert_eq!(quote.shipping_fee_vnd, 50_000);
        assert_eq!(quote.coupon_code.as_deref(), Some("GIAM10"));
        assert!(matches!(
            s.service.quote(&buyer, address.id, Some("NOPE".into())).await,
            Err(AppError::CouponInvalid(_))
        ));
    }

    #[tokio::test]
    async fn place_order_schedules_expiry() {
        let s = setup();
        let buyer = actor(Role::Buyer);
        let address = s.addresses.insert(buyer.id, sample_address("Hà Nội"));
        let order = s.service.place_order(&buyer, address.id, None).await.unwrap();
        let jobs = s.queue.jobs.lock().unwrap().clone();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].0, order.id);
        assert_eq!(s.orders.orders.lock().unwrap().len(), 1);
        assert!(matches!(s.service.place_order(&actor(Role::Seller), address.id, None).await, Err(AppError::Forbidden(_))));
    }

    #[tokio::test]
    async fn queue_failure_does_not_fail_checkout() {
        let orders = Arc::new(MemOrders::default());
        let addresses = Arc::new(MemAddresses::default());
        let service = CheckoutService::new(
            orders,
            Arc::new(MemCoupons::default()),
            addresses.clone(),
            Arc::new(MemCarts::default()),
            Arc::new(FailingQueue),
            30,
        );
        let buyer = actor(Role::Buyer);
        let address = addresses.insert(buyer.id, sample_address("Hà Nội"));
        assert!(service.place_order(&buyer, address.id, None).await.is_ok());
    }
}
