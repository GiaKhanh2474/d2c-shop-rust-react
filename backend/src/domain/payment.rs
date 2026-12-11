use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct PaymentRecord {
    pub id: Uuid,
    pub order_id: Uuid,
    pub provider: String,
    pub amount_vnd: i64,
}

#[derive(Debug, Clone)]
pub struct PaymentRequest {
    pub payment_id: Uuid,
    pub order_id: Uuid,
    pub order_code: String,
    pub amount_vnd: i64,
    pub client_ip: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebhookKind {
    Succeeded,
    Failed,
    /// A verified event we do not act on (other event types).
    Ignored,
}

/// A webhook whose signature has already been verified by the gateway adapter.
#[derive(Debug, Clone)]
pub struct WebhookEvent {
    pub provider_event_id: String,
    pub payment_id: Option<Uuid>,
    pub kind: WebhookKind,
    pub amount_vnd: i64,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebhookOutcome {
    Paid { order_id: Uuid },
    AlreadyProcessed { order_id: Uuid },
    Failed { order_id: Uuid },
    Duplicate,
    LateAfterCancel { order_id: Uuid },
    AmountMismatch { order_id: Uuid },
    Ignored,
}

#[derive(Debug, Clone, Serialize)]
pub struct StartedPayment {
    pub payment_id: Uuid,
    pub provider: String,
    pub redirect_url: String,
}
