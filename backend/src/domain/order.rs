use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::catalog::fold_vietnamese;
use super::common::{required_text, PageRequest};
use super::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderStatus {
    Pending,
    Paid,
    Shipped,
    Delivered,
    Cancelled,
}

impl OrderStatus {
    pub const ALL: [OrderStatus; 5] =
        [OrderStatus::Pending, OrderStatus::Paid, OrderStatus::Shipped, OrderStatus::Delivered, OrderStatus::Cancelled];

    pub fn as_str(self) -> &'static str {
        match self {
            OrderStatus::Pending => "PENDING",
            OrderStatus::Paid => "PAID",
            OrderStatus::Shipped => "SHIPPED",
            OrderStatus::Delivered => "DELIVERED",
            OrderStatus::Cancelled => "CANCELLED",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }

    /// The order state machine (FR-040).
    pub fn can_transition_to(self, to: OrderStatus) -> bool {
        use OrderStatus::*;
        matches!(
            (self, to),
            (Pending, Paid) | (Paid, Shipped) | (Shipped, Delivered) | (Pending, Cancelled) | (Paid, Cancelled)
        )
    }
}

pub fn ensure_transition(from: OrderStatus, to: OrderStatus) -> AppResult<()> {
    if from.can_transition_to(to) {
        Ok(())
    } else {
        Err(AppError::InvalidTransition { from: from.as_str().into(), to: to.as_str().into() })
    }
}

// ------------------------------------------------------------------ coupons & pricing

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CouponKind {
    Percent,
    Fixed,
}

impl CouponKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CouponKind::Percent => "PERCENT",
            CouponKind::Fixed => "FIXED",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "PERCENT" => Some(CouponKind::Percent),
            "FIXED" => Some(CouponKind::Fixed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coupon {
    pub id: Uuid,
    pub code: String,
    pub kind: CouponKind,
    pub value: i64,
    pub min_order_vnd: i64,
    pub max_discount_vnd: Option<i64>,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub usage_limit: Option<i32>,
    pub used_count: i32,
    pub is_active: bool,
}

impl Coupon {
    /// Discount on the item subtotal (A-09). Never exceeds the subtotal.
    pub fn discount_for(&self, subtotal_vnd: i64, now: DateTime<Utc>) -> AppResult<i64> {
        if !self.is_active {
            return Err(AppError::CouponInvalid("Coupon is not active".into()));
        }
        if self.starts_at.is_some_and(|s| now < s) {
            return Err(AppError::CouponInvalid("Coupon is not valid yet".into()));
        }
        if self.ends_at.is_some_and(|e| now > e) {
            return Err(AppError::CouponInvalid("Coupon has expired".into()));
        }
        if self.usage_limit.is_some_and(|limit| self.used_count >= limit) {
            return Err(AppError::CouponInvalid("Coupon usage limit reached".into()));
        }
        if subtotal_vnd < self.min_order_vnd {
            return Err(AppError::CouponInvalid(format!("Minimum order for this coupon is {} VND", self.min_order_vnd)));
        }
        let raw = match self.kind {
            CouponKind::Percent => ((i128::from(subtotal_vnd) * i128::from(self.value)) / 100) as i64,
            CouponKind::Fixed => self.value,
        };
        let capped = match self.max_discount_vnd {
            Some(max) => raw.min(max),
            None => raw,
        };
        Ok(capped.clamp(0, subtotal_vnd))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CouponInput {
    pub code: String,
    pub kind: CouponKind,
    pub value: i64,
    #[serde(default)]
    pub min_order_vnd: i64,
    #[serde(default)]
    pub max_discount_vnd: Option<i64>,
    #[serde(default)]
    pub starts_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub ends_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub usage_limit: Option<i32>,
}

impl CouponInput {
    pub fn normalize(mut self) -> AppResult<Self> {
        self.code = normalize_coupon_code(Some(self.code))?.ok_or_else(|| AppError::field("code", "is required"))?;
        if self.value <= 0 || (self.kind == CouponKind::Percent && self.value > 100) {
            return Err(AppError::field("value", "must be 1-100 for PERCENT or positive for FIXED"));
        }
        if self.min_order_vnd < 0 || self.max_discount_vnd.is_some_and(|m| m < 0) {
            return Err(AppError::field("min_order_vnd", "amounts must not be negative"));
        }
        if self.usage_limit.is_some_and(|u| u <= 0) {
            return Err(AppError::field("usage_limit", "must be positive"));
        }
        if let (Some(s), Some(e)) = (self.starts_at, self.ends_at) {
            if s >= e {
                return Err(AppError::field("ends_at", "must be after starts_at"));
            }
        }
        Ok(self)
    }
}

pub fn normalize_coupon_code(raw: Option<String>) -> AppResult<Option<String>> {
    let Some(code) = raw.map(|c| c.trim().to_uppercase()).filter(|c| !c.is_empty()) else {
        return Ok(None);
    };
    let valid = (3..=40).contains(&code.len())
        && code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !valid {
        return Err(AppError::CouponInvalid("Coupon code format is invalid".into()));
    }
    Ok(Some(code))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShippingRules {
    pub metro_fee_vnd: i64,
    pub other_fee_vnd: i64,
    pub free_over_vnd: i64,
}

impl ShippingRules {
    /// Shipping fee (A-08): free above the threshold, otherwise metro or other-province fee.
    pub fn fee(&self, province: &str, amount_after_discount: i64) -> i64 {
        if amount_after_discount >= self.free_over_vnd {
            0
        } else if is_metro_province(province) {
            self.metro_fee_vnd
        } else {
            self.other_fee_vnd
        }
    }
}

pub fn is_metro_province(province: &str) -> bool {
    let compact: String = fold_vietnamese(province).chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    ["hanoi", "hochiminh", "tphcm", "saigon"].iter().any(|m| compact.contains(m)) || compact == "hcm"
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub subtotal_vnd: i64,
    pub discount_vnd: i64,
    pub shipping_fee_vnd: i64,
    pub total_vnd: i64,
    pub coupon_code: Option<String>,
}

pub fn price_order(
    subtotal_vnd: i64,
    coupon: Option<&Coupon>,
    rules: &ShippingRules,
    province: &str,
    now: DateTime<Utc>,
) -> AppResult<Quote> {
    if subtotal_vnd < 0 {
        return Err(AppError::validation("Subtotal cannot be negative"));
    }
    let discount_vnd = match coupon {
        Some(c) => c.discount_for(subtotal_vnd, now)?,
        None => 0,
    };
    let after_discount = subtotal_vnd - discount_vnd;
    let shipping_fee_vnd = rules.fee(province, after_discount);
    let total_vnd =
        after_discount.checked_add(shipping_fee_vnd).ok_or_else(|| AppError::validation("Order total is too large"))?;
    Ok(Quote { subtotal_vnd, discount_vnd, shipping_fee_vnd, total_vnd, coupon_code: coupon.map(|c| c.code.clone()) })
}

// ------------------------------------------------------------------ addresses

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Address {
    pub id: Uuid,
    pub recipient_name: String,
    pub phone: String,
    pub line1: String,
    pub ward: String,
    pub district: String,
    pub province: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddressInput {
    pub recipient_name: String,
    pub phone: String,
    pub line1: String,
    pub ward: String,
    pub district: String,
    pub province: String,
    #[serde(default)]
    pub is_default: bool,
}

impl AddressInput {
    pub fn normalize(mut self) -> AppResult<Self> {
        self.recipient_name = required_text("recipient_name", &self.recipient_name, 1, 100)?;
        self.phone = self.phone.trim().replace([' ', '.'], "");
        if !is_valid_phone(&self.phone) {
            return Err(AppError::field("phone", "must be a Vietnamese phone number (0xxxxxxxxx or +84xxxxxxxxx)"));
        }
        self.line1 = required_text("line1", &self.line1, 1, 200)?;
        self.ward = required_text("ward", &self.ward, 1, 100)?;
        self.district = required_text("district", &self.district, 1, 100)?;
        self.province = required_text("province", &self.province, 1, 100)?;
        Ok(self)
    }
}

pub fn is_valid_phone(phone: &str) -> bool {
    let digits = if let Some(rest) = phone.strip_prefix("+84") {
        rest
    } else if let Some(rest) = phone.strip_prefix('0') {
        rest
    } else {
        return false;
    };
    (9..=10).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

// ------------------------------------------------------------------ orders

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderItem {
    pub variant_id: Uuid,
    pub product_id: Uuid,
    pub seller_id: Uuid,
    pub product_name: String,
    pub sku: String,
    pub size: Option<String>,
    pub color: Option<String>,
    pub quantity: i32,
    pub unit_price_vnd: i64,
    pub line_total_vnd: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub from_status: Option<OrderStatus>,
    pub to_status: Option<OrderStatus>,
    pub actor_id: Option<Uuid>,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub id: Uuid,
    pub code: String,
    pub buyer_id: Uuid,
    pub status: OrderStatus,
    pub items: Vec<OrderItem>,
    pub subtotal_vnd: i64,
    pub discount_vnd: i64,
    pub shipping_fee_vnd: i64,
    pub total_vnd: i64,
    pub coupon_code: Option<String>,
    pub shipping_address: Address,
    pub events: Vec<OrderEvent>,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl Order {
    pub fn involves_seller(&self, seller_id: Uuid) -> bool {
        self.items.iter().any(|i| i.seller_id == seller_id)
    }
}

/// Human-readable order code, e.g. `DH20261211-8F3K2A9C01`.
pub fn order_code(now: DateTime<Utc>, id: Uuid) -> String {
    let simple = id.simple().to_string().to_uppercase();
    format!("DH{}-{}", now.format("%Y%m%d"), &simple[..10])
}

#[derive(Debug, Clone)]
pub struct OrderFilter {
    pub buyer_id: Option<Uuid>,
    pub seller_id: Option<Uuid>,
    pub status: Option<OrderStatus>,
    pub page: PageRequest,
}

#[derive(Debug, Clone)]
pub struct PlaceOrder {
    pub order_id: Uuid,
    pub buyer_id: Uuid,
    pub address: Address,
    pub coupon_code: Option<String>,
    pub now: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct TransitionCmd {
    pub order_id: Uuid,
    pub to: OrderStatus,
    /// The order must currently be in one of these states (role-specific rules).
    pub allowed_from: Vec<OrderStatus>,
    pub actor_id: Option<Uuid>,
    /// When set, the order must belong to this buyer (otherwise NOT_FOUND).
    pub buyer_guard: Option<Uuid>,
    /// When set, every item in the order must belong to this seller (A-12).
    pub seller_guard: Option<Uuid>,
    pub event_type: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LowStockItem {
    pub variant_id: Uuid,
    pub product_name: String,
    pub sku: String,
    pub stock: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dashboard {
    pub orders_by_status: BTreeMap<String, i64>,
    pub revenue_today_vnd: i64,
    pub revenue_7d_vnd: i64,
    pub revenue_30d_vnd: i64,
    pub low_stock: Vec<LowStockItem>,
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};

    use super::*;

    fn coupon(kind: CouponKind, value: i64) -> Coupon {
        Coupon {
            id: Uuid::new_v4(),
            code: "TEST".into(),
            kind,
            value,
            min_order_vnd: 0,
            max_discount_vnd: None,
            starts_at: None,
            ends_at: None,
            usage_limit: None,
            used_count: 0,
            is_active: true,
        }
    }

    const RULES: ShippingRules = ShippingRules { metro_fee_vnd: 30_000, other_fee_vnd: 50_000, free_over_vnd: 500_000 };

    #[test]
    fn state_machine_allows_only_spec_transitions() {
        use OrderStatus::*;
        let allowed = [(Pending, Paid), (Paid, Shipped), (Shipped, Delivered), (Pending, Cancelled), (Paid, Cancelled)];
        for from in OrderStatus::ALL {
            for to in OrderStatus::ALL {
                assert_eq!(from.can_transition_to(to), allowed.contains(&(from, to)), "{from:?} -> {to:?}");
            }
        }
        assert!(ensure_transition(Delivered, Cancelled).is_err());
        assert!(ensure_transition(Pending, Paid).is_ok());
        for s in OrderStatus::ALL {
            assert_eq!(OrderStatus::parse(s.as_str()), Some(s));
        }
    }

    #[test]
    fn percent_coupon_is_capped() {
        let now = Utc::now();
        let mut c = coupon(CouponKind::Percent, 10);
        assert_eq!(c.discount_for(333_333, now).unwrap(), 33_333);
        c.max_discount_vnd = Some(20_000);
        assert_eq!(c.discount_for(333_333, now).unwrap(), 20_000);
    }

    #[test]
    fn fixed_coupon_never_exceeds_subtotal() {
        let c = coupon(CouponKind::Fixed, 50_000);
        assert_eq!(c.discount_for(30_000, Utc::now()).unwrap(), 30_000);
    }

    #[test]
    fn coupon_validity_rules() {
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 10, 0, 0).unwrap();
        let mut c = coupon(CouponKind::Fixed, 10_000);
        c.is_active = false;
        assert!(c.discount_for(100_000, now).is_err());
        c.is_active = true;
        c.starts_at = Some(now + Duration::hours(1));
        assert!(c.discount_for(100_000, now).is_err());
        c.starts_at = None;
        c.ends_at = Some(now - Duration::hours(1));
        assert!(c.discount_for(100_000, now).is_err());
        c.ends_at = None;
        c.usage_limit = Some(3);
        c.used_count = 3;
        assert!(c.discount_for(100_000, now).is_err());
        c.used_count = 0;
        c.min_order_vnd = 200_000;
        assert!(matches!(c.discount_for(100_000, now), Err(AppError::CouponInvalid(_))));
    }

    #[test]
    fn coupon_code_normalization() {
        assert_eq!(normalize_coupon_code(Some(" welcome10 ".into())).unwrap(), Some("WELCOME10".into()));
        assert_eq!(normalize_coupon_code(Some("  ".into())).unwrap(), None);
        assert!(normalize_coupon_code(Some("A".into())).is_err());
        assert!(normalize_coupon_code(Some("BAD CODE".into())).is_err());
    }

    #[test]
    fn coupon_input_validation() {
        let input = |kind, value| CouponInput {
            code: "sale".into(),
            kind,
            value,
            min_order_vnd: 0,
            max_discount_vnd: None,
            starts_at: None,
            ends_at: None,
            usage_limit: None,
        };
        assert_eq!(input(CouponKind::Percent, 10).normalize().unwrap().code, "SALE");
        assert!(input(CouponKind::Percent, 101).normalize().is_err());
        assert!(input(CouponKind::Fixed, 0).normalize().is_err());
        let now = Utc::now();
        let mut bad_window = input(CouponKind::Fixed, 1);
        bad_window.starts_at = Some(now);
        bad_window.ends_at = Some(now);
        assert!(bad_window.normalize().is_err());
    }

    #[test]
    fn shipping_fee_rules() {
        assert!(is_metro_province("TP. Hồ Chí Minh"));
        assert!(is_metro_province("Hà Nội"));
        assert!(is_metro_province("HCM"));
        assert!(!is_metro_province("Đà Nẵng"));
        assert_eq!(RULES.fee("Hà Nội", 100_000), 30_000);
        assert_eq!(RULES.fee("Cần Thơ", 100_000), 50_000);
        assert_eq!(RULES.fee("Cần Thơ", 500_000), 0);
    }

    #[test]
    fn price_order_applies_discount_before_free_shipping_threshold() {
        let now = Utc::now();
        let c = coupon(CouponKind::Fixed, 50_000);
        let q = price_order(520_000, Some(&c), &RULES, "Hà Nội", now).unwrap();
        assert_eq!(q.discount_vnd, 50_000);
        assert_eq!(q.shipping_fee_vnd, 30_000, "470k after discount is below the free threshold");
        assert_eq!(q.total_vnd, 500_000);
        assert_eq!(q.coupon_code.as_deref(), Some("TEST"));
        let no_coupon = price_order(600_000, None, &RULES, "Huế", now).unwrap();
        assert_eq!(no_coupon.total_vnd, 600_000);
        assert!(price_order(-1, None, &RULES, "Huế", now).is_err());
    }

    #[test]
    fn address_validation() {
        let input = |phone: &str| AddressInput {
            recipient_name: " Nguyễn An ".into(),
            phone: phone.into(),
            line1: "12 Lý Thường Kiệt".into(),
            ward: "Phường 1".into(),
            district: "Quận 10".into(),
            province: "TP. Hồ Chí Minh".into(),
            is_default: true,
        };
        let ok = input("0901 234 567").normalize().unwrap();
        assert_eq!(ok.phone, "0901234567");
        assert_eq!(ok.recipient_name, "Nguyễn An");
        assert!(input("+84901234567").normalize().is_ok());
        assert!(input("12345").normalize().is_err());
        assert!(input("0901abc567").normalize().is_err());
    }

    #[test]
    fn order_code_format() {
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap();
        let code = order_code(now, Uuid::nil());
        assert_eq!(code, "DH20261211-0000000000");
    }
}
