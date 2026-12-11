//! Order history, visibility rules and status transitions (FR-040..045, A-11, A-12).

use std::sync::Arc;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::common::{char_len, clean_optional, Page, PageRequest};
use crate::domain::error::{AppError, AppResult};
use crate::domain::order::{Dashboard, Order, OrderFilter, OrderStatus, TransitionCmd};
use crate::domain::ports::OrderRepository;
use crate::domain::user::{Actor, Role};

pub struct OrderService {
    orders: Arc<dyn OrderRepository>,
}

impl OrderService {
    pub fn new(orders: Arc<dyn OrderRepository>) -> Self {
        Self { orders }
    }

    pub async fn list(&self, actor: &Actor, status: Option<OrderStatus>, page: PageRequest) -> AppResult<Page<Order>> {
        let (buyer_id, seller_id) = match actor.role {
            Role::Buyer => (Some(actor.id), None),
            Role::Seller => (None, Some(actor.id)),
            Role::Admin => (None, None),
        };
        self.orders.list(&OrderFilter { buyer_id, seller_id, status, page }).await
    }

    pub async fn get(&self, actor: &Actor, id: Uuid) -> AppResult<Order> {
        let order = self.orders.find(id).await?.ok_or_else(|| AppError::not_found("order"))?;
        if is_visible(actor, &order) {
            Ok(order)
        } else {
            // Same response as a missing order, so ids cannot be probed (IDOR).
            Err(AppError::not_found("order"))
        }
    }

    pub async fn cancel(&self, actor: &Actor, id: Uuid, reason: Option<String>) -> AppResult<Order> {
        let note = clean_note(reason)?;
        let (allowed_from, buyer_guard) = match actor.role {
            Role::Buyer => (vec![OrderStatus::Pending], Some(actor.id)),
            Role::Admin => (vec![OrderStatus::Pending, OrderStatus::Paid], None),
            Role::Seller => return Err(AppError::forbidden()),
        };
        self.orders
            .transition(&TransitionCmd {
                order_id: id,
                to: OrderStatus::Cancelled,
                allowed_from,
                actor_id: Some(actor.id),
                buyer_guard,
                seller_guard: None,
                event_type: "CANCELLED".into(),
                note,
            })
            .await
    }

    pub async fn advance(&self, actor: &Actor, id: Uuid, to: OrderStatus, note: Option<String>) -> AppResult<Order> {
        actor.require(&[Role::Seller, Role::Admin])?;
        let allowed_from = match to {
            OrderStatus::Shipped => vec![OrderStatus::Paid],
            OrderStatus::Delivered => vec![OrderStatus::Shipped],
            _ => return Err(AppError::field("status", "must be SHIPPED or DELIVERED")),
        };
        self.orders
            .transition(&TransitionCmd {
                order_id: id,
                to,
                allowed_from,
                actor_id: Some(actor.id),
                buyer_guard: None,
                seller_guard: (!actor.is_admin()).then_some(actor.id),
                event_type: to.as_str().into(),
                note: clean_note(note)?,
            })
            .await
    }

    /// Cancels an unpaid order whose payment window has passed. Returns `false` if it was
    /// already paid, cancelled or missing (the job is then simply acknowledged).
    pub async fn expire(&self, order_id: Uuid) -> AppResult<bool> {
        let result = self
            .orders
            .transition(&TransitionCmd {
                order_id,
                to: OrderStatus::Cancelled,
                allowed_from: vec![OrderStatus::Pending],
                actor_id: None,
                buyer_guard: None,
                seller_guard: None,
                event_type: "EXPIRED".into(),
                note: Some("Payment window expired".into()),
            })
            .await;
        match result {
            Ok(_) => Ok(true),
            Err(AppError::InvalidTransition { .. } | AppError::NotFound(_)) => Ok(false),
            Err(other) => Err(other),
        }
    }

    /// Fallback sweeper for expiry jobs that never ran (ADR-0005).
    pub async fn sweep_expired(&self, now: DateTime<Utc>) -> AppResult<usize> {
        let mut expired = 0;
        for id in self.orders.expired_pending(now, 100).await? {
            if self.expire(id).await? {
                expired += 1;
            }
        }
        Ok(expired)
    }

    pub async fn dashboard(&self, actor: &Actor) -> AppResult<Dashboard> {
        actor.require(&[Role::Admin])?;
        self.orders.dashboard(Utc::now()).await
    }
}

fn is_visible(actor: &Actor, order: &Order) -> bool {
    match actor.role {
        Role::Buyer => order.buyer_id == actor.id,
        Role::Seller => order.involves_seller(actor.id),
        Role::Admin => true,
    }
}

fn clean_note(note: Option<String>) -> AppResult<Option<String>> {
    let note = clean_optional(note);
    if note.as_deref().is_some_and(|n| char_len(n) > 500) {
        return Err(AppError::field("note", "must be at most 500 characters"));
    }
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{actor, sample_order, MemOrders};

    fn setup(order: Order) -> (OrderService, Arc<MemOrders>) {
        let repo = Arc::new(MemOrders::default());
        repo.orders.lock().unwrap().push(order);
        (OrderService::new(repo.clone()), repo)
    }

    #[tokio::test]
    async fn visibility_by_role() {
        let buyer = actor(Role::Buyer);
        let seller = actor(Role::Seller);
        let order = sample_order(buyer.id, seller.id, OrderStatus::Paid);
        let id = order.id;
        let (service, _) = setup(order);
        assert!(service.get(&buyer, id).await.is_ok());
        assert!(service.get(&seller, id).await.is_ok());
        assert!(service.get(&actor(Role::Admin), id).await.is_ok());
        assert!(matches!(service.get(&actor(Role::Buyer), id).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.get(&actor(Role::Seller), id).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.get(&buyer, Uuid::new_v4()).await, Err(AppError::NotFound(_))));

        assert_eq!(service.list(&buyer, None, PageRequest::default()).await.unwrap().total, 1);
        assert_eq!(service.list(&actor(Role::Buyer), None, PageRequest::default()).await.unwrap().total, 0);
        assert_eq!(service.list(&seller, None, PageRequest::default()).await.unwrap().total, 1);
        assert_eq!(service.list(&actor(Role::Admin), Some(OrderStatus::Pending), PageRequest::default()).await.unwrap().total, 0);
    }

    #[tokio::test]
    async fn buyer_can_cancel_only_own_pending_orders() {
        let buyer = actor(Role::Buyer);
        let pending = sample_order(buyer.id, Uuid::new_v4(), OrderStatus::Pending);
        let id = pending.id;
        let (service, _) = setup(pending);
        assert!(matches!(service.cancel(&actor(Role::Buyer), id, None).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.cancel(&actor(Role::Seller), id, None).await, Err(AppError::Forbidden(_))));
        let cancelled = service.cancel(&buyer, id, Some(" đổi ý ".into())).await.unwrap();
        assert_eq!(cancelled.status, OrderStatus::Cancelled);
        assert_eq!(cancelled.events.last().unwrap().note.as_deref(), Some("đổi ý"));

        let paid = sample_order(buyer.id, Uuid::new_v4(), OrderStatus::Paid);
        let paid_id = paid.id;
        let (service, _) = setup(paid);
        assert!(matches!(service.cancel(&buyer, paid_id, None).await, Err(AppError::InvalidTransition { .. })));
        assert!(service.cancel(&actor(Role::Admin), paid_id, None).await.is_ok(), "admin may cancel PAID");
        assert!(service.cancel(&buyer, paid_id, Some("x".repeat(501))).await.is_err());
    }

    #[tokio::test]
    async fn fulfilment_transitions() {
        let seller = actor(Role::Seller);
        let order = sample_order(Uuid::new_v4(), seller.id, OrderStatus::Paid);
        let id = order.id;
        let (service, _) = setup(order);
        assert!(matches!(service.advance(&actor(Role::Buyer), id, OrderStatus::Shipped, None).await, Err(AppError::Forbidden(_))));
        assert!(matches!(service.advance(&actor(Role::Seller), id, OrderStatus::Shipped, None).await, Err(AppError::Forbidden(_))));
        assert!(matches!(service.advance(&seller, id, OrderStatus::Delivered, None).await, Err(AppError::InvalidTransition { .. })));
        assert!(service.advance(&seller, id, OrderStatus::Paid, None).await.is_err());
        assert_eq!(service.advance(&seller, id, OrderStatus::Shipped, None).await.unwrap().status, OrderStatus::Shipped);
        let admin = actor(Role::Admin);
        assert_eq!(service.advance(&admin, id, OrderStatus::Delivered, None).await.unwrap().status, OrderStatus::Delivered);
    }

    #[tokio::test]
    async fn expiry_only_affects_pending_orders() {
        let pending = sample_order(Uuid::new_v4(), Uuid::new_v4(), OrderStatus::Pending);
        let id = pending.id;
        let (service, repo) = setup(pending);
        let paid = sample_order(Uuid::new_v4(), Uuid::new_v4(), OrderStatus::Paid);
        let paid_id = paid.id;
        repo.orders.lock().unwrap().push(paid);

        assert!(service.expire(id).await.unwrap());
        assert!(!service.expire(id).await.unwrap(), "second expiry is a no-op");
        assert!(!service.expire(paid_id).await.unwrap());
        assert!(!service.expire(Uuid::new_v4()).await.unwrap());
        let events = &repo.orders.lock().unwrap()[0].events;
        assert_eq!(events.last().unwrap().event_type, "EXPIRED");
    }

    #[tokio::test]
    async fn sweeper_expires_listed_orders_and_dashboard_is_admin_only() {
        let pending = sample_order(Uuid::new_v4(), Uuid::new_v4(), OrderStatus::Pending);
        let id = pending.id;
        let (service, repo) = setup(pending);
        repo.expired.lock().unwrap().push(id);
        assert_eq!(service.sweep_expired(Utc::now()).await.unwrap(), 1);
        assert!(service.dashboard(&actor(Role::Admin)).await.is_ok());
        assert!(matches!(service.dashboard(&actor(Role::Seller)).await, Err(AppError::Forbidden(_))));
    }
}
