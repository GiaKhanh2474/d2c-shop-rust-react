use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::common::{char_len, clean_optional, required_text, PageRequest};
use super::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProductStatus {
    Draft,
    Active,
    Archived,
}

impl ProductStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ProductStatus::Draft => "DRAFT",
            ProductStatus::Active => "ACTIVE",
            ProductStatus::Archived => "ARCHIVED",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "DRAFT" => Some(ProductStatus::Draft),
            "ACTIVE" => Some(ProductStatus::Active),
            "ARCHIVED" => Some(ProductStatus::Archived),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub id: Uuid,
    pub sku: String,
    pub size: Option<String>,
    pub color: Option<String>,
    pub price_vnd: i64,
    pub stock: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductImage {
    pub url: String,
    pub alt: String,
    #[serde(default)]
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductSummary {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub thumbnail_url: Option<String>,
    pub min_price_vnd: i64,
    pub max_price_vnd: i64,
    /// Display value only (0-5). Not money.
    pub rating_avg: f64,
    pub rating_count: i32,
    pub sold_count: i32,
    pub in_stock: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductDetail {
    #[serde(flatten)]
    pub summary: ProductSummary,
    pub description: String,
    pub status: ProductStatus,
    pub category: Category,
    pub seller_id: Uuid,
    pub variants: Vec<Variant>,
    pub images: Vec<ProductImage>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VariantInput {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub sku: String,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    pub price_vnd: i64,
    pub stock: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProductInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub category_id: Uuid,
    pub status: ProductStatus,
    pub variants: Vec<VariantInput>,
    #[serde(default)]
    pub images: Vec<ProductImage>,
}

pub const MAX_PRICE_VND: i64 = 1_000_000_000;
pub const MAX_STOCK: i32 = 1_000_000;

impl ProductInput {
    /// Trims and validates the input, mirroring the OpenAPI contract and DB constraints.
    pub fn normalize(mut self) -> AppResult<Self> {
        self.name = required_text("name", &self.name, 2, 200)?;
        self.description = self.description.trim().to_string();
        if char_len(&self.description) > 10_000 {
            return Err(AppError::field("description", "must be at most 10000 characters"));
        }
        if self.variants.is_empty() || self.variants.len() > 100 {
            return Err(AppError::field("variants", "must contain 1-100 variants"));
        }
        let mut skus = HashSet::new();
        let mut combos = HashSet::new();
        for v in &mut self.variants {
            v.sku = required_text("sku", &v.sku, 1, 64)?;
            v.size = clean_optional(v.size.take());
            v.color = clean_optional(v.color.take());
            if v.size.as_deref().is_some_and(|s| char_len(s) > 20) {
                return Err(AppError::field("size", "must be at most 20 characters"));
            }
            if v.color.as_deref().is_some_and(|c| char_len(c) > 30) {
                return Err(AppError::field("color", "must be at most 30 characters"));
            }
            if !(0..=MAX_PRICE_VND).contains(&v.price_vnd) {
                return Err(AppError::field("price_vnd", "must be between 0 and 1000000000"));
            }
            if !(0..=MAX_STOCK).contains(&v.stock) {
                return Err(AppError::field("stock", "must be between 0 and 1000000"));
            }
            if !skus.insert(v.sku.to_lowercase()) {
                return Err(AppError::field("sku", "must be unique within the product"));
            }
            if !combos.insert((v.size.clone(), v.color.clone())) {
                return Err(AppError::field("variants", "size and color combination must be unique"));
            }
        }
        if self.images.len() > 10 {
            return Err(AppError::field("images", "must contain at most 10 images"));
        }
        for (index, image) in self.images.iter_mut().enumerate() {
            image.url = image.url.trim().to_string();
            if !is_allowed_image_url(&image.url) {
                return Err(AppError::field("images.url", "must be an https:// URL or a site-relative path"));
            }
            image.alt = required_text("images.alt", &image.alt, 1, 200)?;
            image.position = index as i32;
        }
        Ok(self)
    }

    pub fn price_range(&self) -> (i64, i64) {
        let min = self.variants.iter().map(|v| v.price_vnd).min().unwrap_or(0);
        let max = self.variants.iter().map(|v| v.price_vnd).max().unwrap_or(0);
        (min, max)
    }

    pub fn thumbnail(&self) -> Option<String> {
        self.images.first().map(|i| i.url.clone())
    }
}

fn is_allowed_image_url(url: &str) -> bool {
    let ok_prefix = url.starts_with("https://") || (url.starts_with('/') && !url.starts_with("//"));
    ok_prefix
        && url.len() <= 500
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '<' || c == '>')
}

const VN_GROUPS: &[(&str, char)] = &[
    ("àáạảãâầấậẩẫăằắặẳẵ", 'a'),
    ("èéẹẻẽêềếệểễ", 'e'),
    ("ìíịỉĩ", 'i'),
    ("òóọỏõôồốộổỗơờớợởỡ", 'o'),
    ("ùúụủũưừứựửữ", 'u'),
    ("ỳýỵỷỹ", 'y'),
    ("đ", 'd'),
];

/// Lowercases and removes Vietnamese diacritics ("Áo Đẹp" -> "ao dep").
pub fn fold_vietnamese(input: &str) -> String {
    input
        .to_lowercase()
        .chars()
        .map(|c| VN_GROUPS.iter().find(|(group, _)| group.contains(c)).map(|(_, r)| *r).unwrap_or(c))
        .collect()
}

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for c in fold_vietnamese(input).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let truncated: String = out.chars().take(80).collect();
    truncated.trim_end_matches('-').to_string()
}

/// A slug from a URL is only looked up if it has the shape we generate.
pub fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.len() <= 120 && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductSort {
    #[default]
    Newest,
    PriceAsc,
    PriceDesc,
    Rating,
    BestSelling,
}

#[derive(Debug, Clone)]
pub struct ProductQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub min_price: Option<i64>,
    pub max_price: Option<i64>,
    pub min_rating: Option<i16>,
    pub size: Option<String>,
    pub color: Option<String>,
    pub sort: ProductSort,
    pub page: PageRequest,
}

impl ProductQuery {
    pub fn normalize(mut self) -> AppResult<Self> {
        self.q = clean_optional(self.q.take());
        self.category = clean_optional(self.category.take());
        self.size = clean_optional(self.size.take());
        self.color = clean_optional(self.color.take());
        if self.q.as_deref().is_some_and(|q| char_len(q) > 100) {
            return Err(AppError::field("q", "must be at most 100 characters"));
        }
        if self.category.as_deref().is_some_and(|c| !is_valid_slug(c)) {
            return Err(AppError::field("category", "must be a category slug"));
        }
        if self.size.as_deref().is_some_and(|s| char_len(s) > 20) {
            return Err(AppError::field("size", "must be at most 20 characters"));
        }
        if self.color.as_deref().is_some_and(|c| char_len(c) > 30) {
            return Err(AppError::field("color", "must be at most 30 characters"));
        }
        for (name, value) in [("min_price", self.min_price), ("max_price", self.max_price)] {
            if value.is_some_and(|v| !(0..=MAX_PRICE_VND).contains(&v)) {
                return Err(AppError::field(name, "must be between 0 and 1000000000"));
            }
        }
        if let (Some(min), Some(max)) = (self.min_price, self.max_price) {
            if min > max {
                return Err(AppError::field("min_price", "must not exceed max_price"));
            }
        }
        if self.min_rating.is_some_and(|r| !(1..=5).contains(&r)) {
            return Err(AppError::field("min_rating", "must be between 1 and 5"));
        }
        Ok(self)
    }

    /// Canonical string used to derive the cache key (hashed by the service).
    pub fn cache_key(&self) -> String {
        format!(
            "q={:?}|c={:?}|min={:?}|max={:?}|r={:?}|s={:?}|col={:?}|sort={:?}|p={}|ps={}",
            self.q, self.category, self.min_price, self.max_price, self.min_rating, self.size, self.color,
            self.sort, self.page.page, self.page.page_size
        )
    }
}

#[derive(Debug, Clone)]
pub struct SellerProductQuery {
    /// `None` means all sellers (admin).
    pub seller_id: Option<Uuid>,
    pub q: Option<String>,
    pub status: Option<ProductStatus>,
    pub page: PageRequest,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantInfo {
    pub variant_id: Uuid,
    pub product_id: Uuid,
    pub sellable: bool,
    pub price_vnd: i64,
    pub stock: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variant(sku: &str, size: Option<&str>, price: i64) -> VariantInput {
        VariantInput { id: None, sku: sku.into(), size: size.map(Into::into), color: None, price_vnd: price, stock: 5 }
    }

    fn input() -> ProductInput {
        ProductInput {
            name: "  Áo thun cotton  ".into(),
            description: " Mềm mại ".into(),
            category_id: Uuid::new_v4(),
            status: ProductStatus::Active,
            variants: vec![variant("AT-S", Some("S"), 149_000), variant("AT-M", Some("M"), 159_000)],
            images: vec![ProductImage { url: "/img/placeholder/fashion.svg".into(), alt: "Áo".into(), position: 9 }],
        }
    }

    #[test]
    fn normalize_trims_and_computes_ranges() {
        let p = input().normalize().unwrap();
        assert_eq!(p.name, "Áo thun cotton");
        assert_eq!(p.description, "Mềm mại");
        assert_eq!(p.price_range(), (149_000, 159_000));
        assert_eq!(p.images[0].position, 0);
        assert_eq!(p.thumbnail().as_deref(), Some("/img/placeholder/fashion.svg"));
    }

    #[test]
    fn normalize_rejects_bad_input() {
        let mut dup_sku = input();
        dup_sku.variants.push(variant("at-s", Some("L"), 1));
        assert!(dup_sku.normalize().is_err());

        let mut dup_combo = input();
        dup_combo.variants.push(variant("AT-X", Some("S"), 1));
        assert!(dup_combo.normalize().is_err());

        let mut negative = input();
        negative.variants[0].price_vnd = -1;
        assert!(negative.normalize().is_err());

        let mut no_variants = input();
        no_variants.variants.clear();
        assert!(no_variants.normalize().is_err());

        for url in ["javascript:alert(1)", "http://insecure.example/a.png", "//evil.example/x.png", "/a b.png"] {
            let mut bad = input();
            bad.images[0].url = url.into();
            assert!(bad.normalize().is_err(), "{url} should be rejected");
        }
    }

    #[test]
    fn vietnamese_folding_and_slugs() {
        assert_eq!(fold_vietnamese("Đồng Hồ Đẹp"), "dong ho dep");
        assert_eq!(slugify("Áo thun   nam -- Cổ tròn!"), "ao-thun-nam-co-tron");
        assert_eq!(slugify("***"), "");
        assert!(is_valid_slug("ao-thun-1a2b"));
        assert!(!is_valid_slug("Ao thun"));
        assert!(!is_valid_slug(""));
    }

    #[test]
    fn product_query_validation() {
        let base = ProductQuery {
            q: Some("  áo  ".into()),
            category: None,
            min_price: Some(100),
            max_price: Some(50),
            min_rating: None,
            size: None,
            color: None,
            sort: ProductSort::Newest,
            page: PageRequest::default(),
        };
        assert!(base.clone().normalize().is_err());
        let ok = ProductQuery { max_price: Some(500), ..base.clone() }.normalize().unwrap();
        assert_eq!(ok.q.as_deref(), Some("áo"));
        assert!(ProductQuery { min_rating: Some(6), max_price: None, ..base.clone() }.normalize().is_err());
        assert!(ProductQuery { category: Some("Bad Slug".into()), max_price: None, ..base }.normalize().is_err());
    }

    #[test]
    fn cache_key_differs_by_page() {
        let a = ProductQuery {
            q: None,
            category: None,
            min_price: None,
            max_price: None,
            min_rating: None,
            size: None,
            color: None,
            sort: ProductSort::Newest,
            page: PageRequest::default(),
        };
        let b = ProductQuery { page: PageRequest::new(Some(2), None).unwrap(), ..a.clone() };
        assert_ne!(a.cache_key(), b.cache_key());
    }
}
