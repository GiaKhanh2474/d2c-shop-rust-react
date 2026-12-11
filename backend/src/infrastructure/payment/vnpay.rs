//! VNPay sandbox (API 2.1.0): signed redirect URL and HMAC-SHA512 verified IPN.

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{Duration, FixedOffset, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{hmac_sha512_hex, verify_hmac_sha512_hex};
use crate::domain::error::{AppError, AppResult};
use crate::domain::payment::{PaymentRequest, WebhookEvent, WebhookKind};
use crate::domain::ports::{HeaderPairs, PaymentGateway};

pub struct VnpayGateway {
    tmn_code: String,
    hash_secret: String,
    pay_url: String,
    frontend_url: String,
}

impl VnpayGateway {
    pub fn new(tmn_code: &str, hash_secret: &str, pay_url: &str, frontend_url: &str) -> Self {
        Self {
            tmn_code: tmn_code.into(),
            hash_secret: hash_secret.into(),
            pay_url: pay_url.into(),
            frontend_url: frontend_url.trim_end_matches('/').into(),
        }
    }

    fn sign(&self, params: &BTreeMap<String, String>) -> AppResult<String> {
        let data = serde_urlencoded::to_string(params).map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(hmac_sha512_hex(self.hash_secret.as_bytes(), data.as_bytes()))
    }
}

#[async_trait]
impl PaymentGateway for VnpayGateway {
    fn provider(&self) -> &'static str {
        "vnpay"
    }

    async fn create_checkout(&self, request: &PaymentRequest) -> AppResult<String> {
        let vn = FixedOffset::east_opt(7 * 3600).ok_or_else(|| AppError::Internal("timezone".into()))?;
        let now = Utc::now().with_timezone(&vn);
        let mut params = BTreeMap::new();
        params.insert("vnp_Version".to_string(), "2.1.0".to_string());
        params.insert("vnp_Command".into(), "pay".into());
        params.insert("vnp_TmnCode".into(), self.tmn_code.clone());
        params.insert("vnp_Amount".into(), (request.amount_vnd * 100).to_string());
        params.insert("vnp_CurrCode".into(), "VND".into());
        params.insert("vnp_TxnRef".into(), request.payment_id.simple().to_string());
        params.insert("vnp_OrderInfo".into(), format!("Thanh toan don hang {}", request.order_code));
        params.insert("vnp_OrderType".into(), "other".into());
        params.insert("vnp_Locale".into(), "vn".into());
        params.insert(
            "vnp_ReturnUrl".into(),
            format!("{}/account/orders/{}?payment=return", self.frontend_url, request.order_id),
        );
        params.insert("vnp_IpAddr".into(), request.client_ip.clone().unwrap_or_else(|| "127.0.0.1".into()));
        params.insert("vnp_CreateDate".into(), now.format("%Y%m%d%H%M%S").to_string());
        params.insert("vnp_ExpireDate".into(), (now + Duration::minutes(15)).format("%Y%m%d%H%M%S").to_string());
        let hash = self.sign(&params)?;
        let query = serde_urlencoded::to_string(&params).map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(format!("{}?{query}&vnp_SecureHash={hash}", self.pay_url))
    }

    /// VNPay IPN arrives as a GET query string.
    fn verify_webhook(&self, _headers: &HeaderPairs, query: &str, _body: &[u8]) -> AppResult<WebhookEvent> {
        let pairs: BTreeMap<String, String> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        let signature = pairs.get("vnp_SecureHash").ok_or(AppError::InvalidSignature)?;
        let signed: BTreeMap<String, String> = pairs
            .iter()
            .filter(|(k, _)| k.starts_with("vnp_") && *k != "vnp_SecureHash" && *k != "vnp_SecureHashType")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let data = serde_urlencoded::to_string(&signed).map_err(|e| AppError::Internal(e.to_string()))?;
        if !verify_hmac_sha512_hex(self.hash_secret.as_bytes(), data.as_bytes(), signature) {
            return Err(AppError::InvalidSignature);
        }
        if signed.get("vnp_TmnCode") != Some(&self.tmn_code) {
            return Err(AppError::InvalidSignature);
        }
        let get = |k: &str| signed.get(k).cloned().unwrap_or_default();
        let payment_id = Uuid::parse_str(&get("vnp_TxnRef")).ok();
        let amount_vnd = get("vnp_Amount").parse::<i64>().unwrap_or(0) / 100;
        let succeeded = get("vnp_ResponseCode") == "00" && get("vnp_TransactionStatus") == "00";
        let reference = match get("vnp_TransactionNo") {
            no if no.is_empty() || no == "0" => get("vnp_TxnRef"),
            no => no,
        };
        let payload: Value = json!(signed);
        Ok(WebhookEvent {
            provider_event_id: format!("{reference}-{}", get("vnp_ResponseCode")),
            payment_id,
            kind: if succeeded { WebhookKind::Succeeded } else { WebhookKind::Failed },
            amount_vnd,
            payload,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gateway() -> VnpayGateway {
        VnpayGateway::new("TESTCODE", "SECRETKEY", "https://sandbox.vnpayment.vn/paymentv2/vpcpay.html", "https://shop.example")
    }

    #[tokio::test]
    async fn checkout_url_is_signed() {
        let g = gateway();
        let request = PaymentRequest {
            payment_id: Uuid::new_v4(),
            order_id: Uuid::new_v4(),
            order_code: "DH1".into(),
            amount_vnd: 179_000,
            client_ip: Some("1.2.3.4".into()),
        };
        let url = g.create_checkout(&request).await.unwrap();
        assert!(url.starts_with("https://sandbox.vnpayment.vn/paymentv2/vpcpay.html?"));
        assert!(url.contains("vnp_Amount=17900000"));
        assert!(url.contains("vnp_SecureHash="));
    }

    #[test]
    fn ipn_verification() {
        let g = gateway();
        let payment_id = Uuid::new_v4();
        let mut params = BTreeMap::new();
        params.insert("vnp_TmnCode".to_string(), "TESTCODE".to_string());
        params.insert("vnp_TxnRef".into(), payment_id.simple().to_string());
        params.insert("vnp_Amount".into(), "17900000".into());
        params.insert("vnp_ResponseCode".into(), "00".into());
        params.insert("vnp_TransactionStatus".into(), "00".into());
        params.insert("vnp_TransactionNo".into(), "14012345".into());
        params.insert("vnp_OrderInfo".into(), "Thanh toan don hang DH1".into());
        let hash = g.sign(&params).unwrap();
        let query = format!("{}&vnp_SecureHash={hash}", serde_urlencoded::to_string(&params).unwrap());

        let event = g.verify_webhook(&HeaderPairs::new(), &query, b"").unwrap();
        assert_eq!(event.kind, WebhookKind::Succeeded);
        assert_eq!(event.payment_id, Some(payment_id));
        assert_eq!(event.amount_vnd, 179_000);
        assert_eq!(event.provider_event_id, "14012345-00");

        let tampered = query.replace("17900000", "100");
        assert!(matches!(g.verify_webhook(&HeaderPairs::new(), &tampered, b""), Err(AppError::InvalidSignature)));
        assert!(g.verify_webhook(&HeaderPairs::new(), "vnp_Amount=1", b"").is_err());
    }
}
