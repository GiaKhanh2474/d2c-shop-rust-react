//! Local fake gateway: no external calls, but webhooks are still HMAC-SHA256 signed and verified.

use async_trait::async_trait;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{hmac_sha256_hex, verify_hmac_sha256_hex};
use crate::domain::error::{AppError, AppResult};
use crate::domain::payment::{PaymentRequest, WebhookEvent, WebhookKind};
use crate::domain::ports::{HeaderPairs, PaymentGateway};

pub const SIGNATURE_HEADER: &str = "x-fake-signature";

pub struct FakeGateway {
    secret: Vec<u8>,
    frontend_url: String,
}

impl FakeGateway {
    pub fn new(secret: &str, frontend_url: &str) -> Self {
        Self { secret: secret.as_bytes().to_vec(), frontend_url: frontend_url.trim_end_matches('/').to_string() }
    }

    pub fn sign(&self, body: &[u8]) -> String {
        hmac_sha256_hex(&self.secret, body)
    }
}

#[async_trait]
impl PaymentGateway for FakeGateway {
    fn provider(&self) -> &'static str {
        "fake"
    }

    async fn create_checkout(&self, request: &PaymentRequest) -> AppResult<String> {
        Ok(format!(
            "{}/fake-pay/{}?amount={}&order={}",
            self.frontend_url, request.payment_id, request.amount_vnd, request.order_code
        ))
    }

    fn verify_webhook(&self, headers: &HeaderPairs, _query: &str, body: &[u8]) -> AppResult<WebhookEvent> {
        let signature = headers.get(SIGNATURE_HEADER).ok_or(AppError::InvalidSignature)?;
        if !verify_hmac_sha256_hex(&self.secret, body, signature) {
            return Err(AppError::InvalidSignature);
        }
        let payload: Value = serde_json::from_slice(body).map_err(|_| AppError::validation("Malformed webhook payload"))?;
        let event_id = payload["event_id"].as_str().ok_or_else(|| AppError::validation("Missing event_id"))?.to_string();
        let kind = match payload["status"].as_str() {
            Some("succeeded") => WebhookKind::Succeeded,
            Some("failed") => WebhookKind::Failed,
            _ => WebhookKind::Ignored,
        };
        Ok(WebhookEvent {
            provider_event_id: event_id,
            payment_id: payload["payment_id"].as_str().and_then(|s| s.parse().ok()),
            kind,
            amount_vnd: payload["amount_vnd"].as_i64().unwrap_or(0),
            payload,
        })
    }

    fn simulate_completion(&self, payment_id: Uuid, amount_vnd: i64, success: bool) -> Option<(HeaderPairs, Vec<u8>)> {
        let body = json!({
            "event_id": format!("fake_{payment_id}"),
            "payment_id": payment_id,
            "status": if success { "succeeded" } else { "failed" },
            "amount_vnd": amount_vnd,
        });
        let body = serde_json::to_vec(&body).ok()?;
        let mut headers = HeaderPairs::new();
        headers.insert(SIGNATURE_HEADER.into(), self.sign(&body));
        Some((headers, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_webhook_verifies_and_tampering_fails() {
        let gateway = FakeGateway::new("fake-secret-for-tests", "https://localhost/");
        let payment_id = Uuid::new_v4();
        let (headers, body) = gateway.simulate_completion(payment_id, 179_000, true).unwrap();
        let event = gateway.verify_webhook(&headers, "", &body).unwrap();
        assert_eq!(event.kind, WebhookKind::Succeeded);
        assert_eq!(event.payment_id, Some(payment_id));
        assert_eq!(event.amount_vnd, 179_000);

        let mut tampered = body.clone();
        tampered[5] ^= 1;
        assert!(matches!(gateway.verify_webhook(&headers, "", &tampered), Err(AppError::InvalidSignature)));
        assert!(matches!(gateway.verify_webhook(&HeaderPairs::new(), "", &body), Err(AppError::InvalidSignature)));
        let other = FakeGateway::new("different-secret-xxxx", "https://localhost");
        assert!(other.verify_webhook(&headers, "", &body).is_err());
    }

    #[tokio::test]
    async fn checkout_url_points_to_frontend() {
        let gateway = FakeGateway::new("fake-secret-for-tests", "https://shop.example/");
        let request = PaymentRequest {
            payment_id: Uuid::nil(),
            order_id: Uuid::nil(),
            order_code: "DH1".into(),
            amount_vnd: 5,
            client_ip: None,
        };
        let url = gateway.create_checkout(&request).await.unwrap();
        assert_eq!(url, format!("https://shop.example/fake-pay/{}?amount=5&order=DH1", Uuid::nil()));
    }
}
