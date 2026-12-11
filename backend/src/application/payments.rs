//! Payment start and webhook handling behind the `PaymentGateway` trait (FR-050..054).

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use uuid::Uuid;

use crate::domain::error::{AppError, AppResult};
use crate::domain::order::OrderStatus;
use crate::domain::payment::{PaymentRequest, StartedPayment, WebhookKind, WebhookOutcome};
use crate::domain::ports::{HeaderPairs, OrderRepository, PaymentGateway, PaymentRepository};
use crate::domain::user::{Actor, Role};

pub struct PaymentService {
    orders: Arc<dyn OrderRepository>,
    payments: Arc<dyn PaymentRepository>,
    gateways: HashMap<&'static str, Arc<dyn PaymentGateway>>,
    active: &'static str,
}

impl PaymentService {
    /// Only the configured gateway is registered, so e.g. the fake endpoints are
    /// unavailable when Stripe is active.
    pub fn new(orders: Arc<dyn OrderRepository>, payments: Arc<dyn PaymentRepository>, gateway: Arc<dyn PaymentGateway>) -> Self {
        let active = gateway.provider();
        let mut gateways: HashMap<&'static str, Arc<dyn PaymentGateway>> = HashMap::new();
        gateways.insert(active, gateway);
        Self { orders, payments, gateways, active }
    }

    pub fn active_provider(&self) -> &'static str {
        self.active
    }

    pub async fn start(&self, actor: &Actor, order_id: Uuid) -> AppResult<StartedPayment> {
        actor.require(&[Role::Buyer])?;
        let order = self
            .orders
            .find(order_id)
            .await?
            .filter(|o| o.buyer_id == actor.id)
            .ok_or_else(|| AppError::not_found("order"))?;
        if order.status != OrderStatus::Pending {
            return Err(AppError::InvalidTransition { from: order.status.as_str().into(), to: "PAID".into() });
        }
        if order.expires_at.is_some_and(|e| e <= Utc::now()) {
            return Err(AppError::Conflict("The payment window for this order has expired".into()));
        }
        let gateway = self.gateway(self.active)?;
        let payment_id = self.payments.create_payment(order.id, gateway.provider(), order.total_vnd).await?;
        let redirect_url = gateway
            .create_checkout(&PaymentRequest {
                payment_id,
                order_id: order.id,
                order_code: order.code.clone(),
                amount_vnd: order.total_vnd,
                client_ip: actor.ip.clone(),
            })
            .await?;
        Ok(StartedPayment { payment_id, provider: gateway.provider().into(), redirect_url })
    }

    /// Verifies the signature first; nothing is read or written for an invalid one.
    pub async fn handle_webhook(&self, provider: &str, headers: &HeaderPairs, query: &str, body: &[u8]) -> AppResult<WebhookOutcome> {
        let gateway = self.gateway(provider)?;
        let event = gateway.verify_webhook(headers, query, body)?;
        if event.kind == WebhookKind::Ignored || event.payment_id.is_none() {
            return Ok(WebhookOutcome::Ignored);
        }
        let outcome = self.payments.apply_webhook(gateway.provider(), &event).await?;
        tracing::info!(provider, event_id = %event.provider_event_id, outcome = ?outcome, "payment webhook processed");
        Ok(outcome)
    }

    /// Local fake gateway: produce a correctly signed webhook and process it like a real one.
    pub async fn complete_fake(&self, payment_id: Uuid, success: bool) -> AppResult<Uuid> {
        let gateway = self.gateway("fake")?;
        let payment = self.payments.find_payment(payment_id).await?.ok_or_else(|| AppError::not_found("payment"))?;
        let (headers, body) = gateway
            .simulate_completion(payment_id, payment.amount_vnd, success)
            .ok_or_else(|| AppError::not_found("payment provider"))?;
        self.handle_webhook("fake", &headers, "", &body).await?;
        Ok(payment.order_id)
    }

    fn gateway(&self, provider: &str) -> AppResult<&Arc<dyn PaymentGateway>> {
        self.gateways.get(provider).ok_or_else(|| AppError::not_found("payment provider"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{actor, sample_order, signed_stub_webhook, MemOrders, MemPayments, StubGateway};
    use crate::domain::payment::PaymentRecord;

    fn setup() -> (PaymentService, Arc<MemOrders>, Arc<MemPayments>) {
        let orders = Arc::new(MemOrders::default());
        let payments = Arc::new(MemPayments::default());
        (PaymentService::new(orders.clone(), payments.clone(), Arc::new(StubGateway)), orders, payments)
    }

    #[tokio::test]
    async fn start_requires_own_pending_order() {
        let (service, orders, payments) = setup();
        let buyer = actor(Role::Buyer);
        let order = sample_order(buyer.id, Uuid::new_v4(), OrderStatus::Pending);
        let id = order.id;
        orders.orders.lock().unwrap().push(order);

        let started = service.start(&buyer, id).await.unwrap();
        assert_eq!(started.provider, "fake");
        assert!(started.redirect_url.contains(&started.payment_id.to_string()));
        assert_eq!(payments.payments.lock().unwrap().len(), 1);

        assert!(matches!(service.start(&actor(Role::Buyer), id).await, Err(AppError::NotFound(_))));
        assert!(matches!(service.start(&actor(Role::Admin), id).await, Err(AppError::Forbidden(_))));
        orders.orders.lock().unwrap()[0].status = OrderStatus::Paid;
        assert!(matches!(service.start(&buyer, id).await, Err(AppError::InvalidTransition { .. })));
        orders.orders.lock().unwrap()[0].status = OrderStatus::Pending;
        orders.orders.lock().unwrap()[0].expires_at = Some(Utc::now() - chrono::Duration::minutes(1));
        assert!(matches!(service.start(&buyer, id).await, Err(AppError::Conflict(_))));
        assert_eq!(service.active_provider(), "fake");
    }

    #[tokio::test]
    async fn webhook_signature_is_checked_before_anything_else() {
        let (service, _, payments) = setup();
        let payment_id = Uuid::new_v4();
        let (mut headers, body) = signed_stub_webhook("evt_1", payment_id, "succeeded", 100);
        headers.insert("x-test-signature".into(), "forged".into());
        let err = service.handle_webhook("fake", &headers, "", &body).await.unwrap_err();
        assert!(matches!(err, AppError::InvalidSignature));
        assert!(payments.applied.lock().unwrap().is_empty());
        assert!(matches!(service.handle_webhook("stripe", &headers, "", &body).await, Err(AppError::NotFound(_))));
    }

    #[tokio::test]
    async fn webhook_is_applied_once() {
        let (service, _, payments) = setup();
        let order_id = Uuid::new_v4();
        let payment_id = Uuid::new_v4();
        payments.payments.lock().unwrap().push(PaymentRecord { id: payment_id, order_id, provider: "fake".into(), amount_vnd: 100 });
        let (headers, body) = signed_stub_webhook("evt_1", payment_id, "succeeded", 100);
        assert_eq!(service.handle_webhook("fake", &headers, "", &body).await.unwrap(), WebhookOutcome::Paid { order_id });
        assert_eq!(service.handle_webhook("fake", &headers, "", &body).await.unwrap(), WebhookOutcome::Duplicate);

        let (headers, body) = signed_stub_webhook("evt_2", payment_id, "other", 100);
        assert_eq!(service.handle_webhook("fake", &headers, "", &body).await.unwrap(), WebhookOutcome::Ignored);
    }

    #[tokio::test]
    async fn fake_completion_round_trip() {
        let (service, _, payments) = setup();
        let order_id = Uuid::new_v4();
        let payment_id = Uuid::new_v4();
        payments.payments.lock().unwrap().push(PaymentRecord { id: payment_id, order_id, provider: "fake".into(), amount_vnd: 5 });
        assert_eq!(service.complete_fake(payment_id, true).await.unwrap(), order_id);
        assert_eq!(payments.applied.lock().unwrap().len(), 1);
        assert!(matches!(service.complete_fake(Uuid::new_v4(), true).await, Err(AppError::NotFound(_))));
    }
}
