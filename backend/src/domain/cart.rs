use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CartItem {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub product_id: Uuid,
    pub product_name: String,
    pub product_slug: String,
    pub thumbnail_url: Option<String>,
    pub size: Option<String>,
    pub color: Option<String>,
    pub quantity: i32,
    pub unit_price_vnd: i64,
    pub line_total_vnd: i64,
    pub available_stock: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cart {
    pub items: Vec<CartItem>,
    pub subtotal_vnd: i64,
}

impl Cart {
    /// Builds a cart and computes line totals and subtotal with integer arithmetic.
    pub fn from_items(mut items: Vec<CartItem>) -> Self {
        for item in &mut items {
            item.line_total_vnd = item.unit_price_vnd.saturating_mul(i64::from(item.quantity));
        }
        let subtotal_vnd = items.iter().fold(0i64, |acc, i| acc.saturating_add(i.line_total_vnd));
        Self { items, subtotal_vnd }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

pub const MAX_CART_QUANTITY: i32 = 999;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_are_integer_sums() {
        let item = |price: i64, qty: i32| CartItem {
            id: Uuid::new_v4(),
            variant_id: Uuid::new_v4(),
            product_id: Uuid::new_v4(),
            product_name: "x".into(),
            product_slug: "x".into(),
            thumbnail_url: None,
            size: None,
            color: None,
            quantity: qty,
            unit_price_vnd: price,
            line_total_vnd: 0,
            available_stock: 10,
        };
        let cart = Cart::from_items(vec![item(149_000, 2), item(35_500, 3)]);
        assert_eq!(cart.items[0].line_total_vnd, 298_000);
        assert_eq!(cart.subtotal_vnd, 298_000 + 106_500);
        assert!(!cart.is_empty());
        assert!(Cart::from_items(vec![]).is_empty());
    }
}
