//! Stripe Checkout (test mode). VND is a zero-decimal currency in Stripe, so amounts are sent as-is.

use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use serde_json::Value;

use super::verify_hmac_sha256_hex;
use crate::domain::error::{AppError, AppResult};
use crate::domain::payment::{PaymentRequest, WebhookEvent, WebhookKind};
use crate::domain::ports::{HeaderPairs, PaymentGateway};

const SIGNATURE_TOLERANCE_SECS: i64 = 300;

pub struct StripeGateway {
    secret_key: String,
    webhook_secret: String,
    frontend_url: String,
    http: reqwest::Client,
}

impl StripeGateway {
    pub fn new(secret_key: &str, webhook_secret: &str, frontend_url: &str) -> AppResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| AppError::Internal(format!("http client: {e}")))?;
        Ok(Self {
            secret_key: secret_key.into(),
            webhook_secret: webhook_secret.into(),
            frontend_url: frontend_url.trim_end_matches('/').into(),
            http,
        })
    }

    /// Verifies a `Stripe-Signature` header (`t=...,v1=...`) against the raw body.
    pub fn verify_signature(&self, header: &str, body: &[u8], now_ts: i64) -> AppResult<()> {
        let mut timestamp = None;
        let mut signatures = Vec::new();
        for part in header.split(',') {
            match part.trim().split_once('=') {
                Some(("t", v)) => timestamp = v.parse::<i64>().ok(),
                Some(("v1", v)) => signatures.push(v.to_string()),
                _ => {}
            }
        }
        let timestamp = timestamp.ok_or(AppError::InvalidSignature)?;
        if (now_ts - timestamp).abs() > SIGNATURE_TOLERANCE_SECS {
            return Err(AppError::InvalidSignature);
        }
        let mut signed = format!("{timestamp}.").into_bytes();
        signed.extend_from_slice(body);
        if signatures.iter().any(|s| verify_hmac_sha256_hex(self.webhook_secret.as_bytes(), &signed, s)) {
            Ok(())
        } else {
            Err(AppError::InvalidSignature)
        }
    }
}

#[async_trait]
impl PaymentGateway for StripeGateway {
    fn provider(&self) -> &'static str {
        "stripe"
    }

    async fn create_checkout(&self, request: &PaymentRequest) -> AppResult<String> {
        let order_url = format!("{}/account/orders/{}", self.frontend_url, request.order_id);
        let payment_id = request.payment_id.to_string();
        let form: Vec<(&str, String)> = vec![
            ("mode", "payment".into()),
            ("success_url", format!("{order_url}?payment=success")),
            ("cancel_url", format!("{order_url}?payment=cancel")),
            ("client_reference_id", payment_id.clone()),
            ("metadata[payment_id]", payment_id),
            ("line_items[0][quantity]", "1".into()),
            ("line_items[0][price_data][currency]", "vnd".into()),
            ("line_items[0][price_data][unit_amount]", request.amount_vnd.to_string()),
            ("line_items[0][price_data][product_data][name]", format!("Đơn hàng {}", request.order_code)),
        ];
        let body = serde_urlencoded::to_string(&form).map_err(|e| AppError::Internal(e.to_string()))?;
        let response = self
            .http
            .post("https://api.stripe.com/v1/checkout/sessions")
            .bearer_auth(&self.secret_key)
            .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|e| AppError::Unavailable(format!("payment gateway unreachable: {e}")))?;
        if !response.status().is_success() {
            tracing::error!(status = %response.status(), "stripe rejected checkout session");
            return Err(AppError::Unavailable("Payment gateway rejected the request".into()));
        }
        let session: Value = response.json().await.map_err(|e| AppError::Unavailable(format!("bad gateway response: {e}")))?;
        session["url"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| AppError::Unavailable("Payment gateway returned no checkout URL".into()))
    }

    fn verify_webhook(&self, headers: &HeaderPairs, _query: &str, body: &[u8]) -> AppResult<WebhookEvent> {
        let header = headers.get("stripe-signature").ok_or(AppError::InvalidSignature)?;
        self.verify_signature(header, body, Utc::now().timestamp())?;
        let payload: Value = serde_json::from_slice(body).map_err(|_| AppError::validation("Malformed webhook payload"))?;
        let object = &payload["data"]["object"];
        let kind = match payload["type"].as_str() {
            Some("checkout.session.completed") if object["payment_status"] == "paid" => WebhookKind::Succeeded,
            Some("checkout.session.async_payment_succeeded") => WebhookKind::Succeeded,
            Some("checkout.session.async_payment_failed" | "checkout.session.expired") => WebhookKind::Failed,
            _ => WebhookKind::Ignored,
        };
        Ok(WebhookEvent {
            provider_event_id: payload["id"].as_str().unwrap_or_default().to_string(),
            payment_id: object["metadata"]["payment_id"].as_str().and_then(|s| s.parse().ok()),
            kind,
            amount_vnd: object["amount_total"].as_i64().unwrap_or(0),
            payload,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::super::hmac_sha256_hex;
    use super::*;

    fn gateway() -> StripeGateway {
        StripeGateway::new("sk_test_x", "whsec_test_secret", "https://shop.example").unwrap()
    }

    fn signed(body: &[u8], ts: i64, secret: &str) -> String {
        let mut data = format!("{ts}.").into_bytes();
        data.extend_from_slice(body);
        format!("t={ts},v1={}", hmac_sha256_hex(secret.as_bytes(), &data))
    }

    #[test]
    fn signature_rules() {
        let g = gateway();
        let body = br#"{"id":"evt_1"}"#;
        let now = 1_800_000_000;
        assert!(g.verify_signature(&signed(body, now, "whsec_test_secret"), body, now).is_ok());
        assert!(g.verify_signature(&signed(body, now, "wrong"), body, now).is_err());
        assert!(g.verify_signature(&signed(body, now - 301, "whsec_test_secret"), body, now).is_err(), "replay window");
        assert!(g.verify_signature("v1=abc", body, now).is_err());
    }

    #[test]
    fn parses_checkout_completed() {
        let g = gateway();
        let payment_id = Uuid::new_v4();
        let body = serde_json::to_vec(&json!({
            "id": "evt_123",
            "type": "checkout.session.completed",
            "data": { "object": { "payment_status": "paid", "amount_total": 179000, "metadata": { "payment_id": payment_id } } }
        }))
        .unwrap();
        let mut headers = HeaderPairs::new();
        headers.insert("stripe-signature".into(), signed(&body, Utc::now().timestamp(), "whsec_test_secret"));
        let event = g.verify_webhook(&headers, "", &body).unwrap();
        assert_eq!(event.kind, WebhookKind::Succeeded);
        assert_eq!(event.payment_id, Some(payment_id));
        assert_eq!(event.amount_vnd, 179_000);
        assert_eq!(event.provider_event_id, "evt_123");
    }
}
