use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::error::{AppError, AppResult};

/// Page-based pagination (FR-026, T-13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub page: u32,
    pub page_size: u32,
}

impl PageRequest {
    pub const MAX_PAGE_SIZE: u32 = 100;

    pub fn new(page: Option<u32>, page_size: Option<u32>) -> AppResult<Self> {
        let page = page.unwrap_or(1);
        let page_size = page_size.unwrap_or(20);
        if !(1..=10_000).contains(&page) {
            return Err(AppError::field("page", "must be between 1 and 10000"));
        }
        if !(1..=Self::MAX_PAGE_SIZE).contains(&page_size) {
            return Err(AppError::field("page_size", "must be between 1 and 100"));
        }
        Ok(Self { page, page_size })
    }

    pub fn limit(&self) -> i64 {
        i64::from(self.page_size)
    }

    pub fn offset(&self) -> i64 {
        i64::from(self.page - 1) * i64::from(self.page_size)
    }
}

impl Default for PageRequest {
    fn default() -> Self {
        Self { page: 1, page_size: 20 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u32,
    pub page_size: u32,
    pub total: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, req: PageRequest, total: i64) -> Self {
        Self { items, page: req.page, page_size: req.page_size, total }
    }
}

#[derive(Debug, Clone)]
pub struct IdempotencyBegin {
    pub user_id: Uuid,
    pub key: String,
    pub method: String,
    pub path: String,
    pub request_hash: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IdempotencyState {
    /// First time this key is seen: run the handler.
    Started,
    /// Completed before: replay the stored response.
    Replay { status: u16, body: Value },
    /// Same key, different request body.
    Mismatch,
    /// Same key still being processed.
    InProgress,
}

/// Trims an optional string and turns empty strings into `None`.
pub fn clean_optional(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub fn char_len(value: &str) -> usize {
    value.chars().count()
}

/// Validates a trimmed required text field by character count.
pub fn required_text(field: &str, value: &str, min: usize, max: usize) -> AppResult<String> {
    let trimmed = value.trim().to_string();
    let len = char_len(&trimmed);
    if len < min || len > max {
        return Err(AppError::field(field, &format!("must be {min}-{max} characters")));
    }
    if trimmed.chars().any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t') {
        return Err(AppError::field(field, "must not contain control characters"));
    }
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_request_defaults_and_bounds() {
        let p = PageRequest::new(None, None).unwrap();
        assert_eq!((p.page, p.page_size), (1, 20));
        assert_eq!(PageRequest::new(Some(3), Some(10)).unwrap().offset(), 20);
        assert!(PageRequest::new(Some(0), None).is_err());
        assert!(PageRequest::new(None, Some(101)).is_err());
        assert!(PageRequest::new(None, Some(0)).is_err());
    }

    #[test]
    fn clean_optional_trims_and_drops_empty() {
        assert_eq!(clean_optional(Some("  a ".into())), Some("a".into()));
        assert_eq!(clean_optional(Some("   ".into())), None);
        assert_eq!(clean_optional(None), None);
    }

    #[test]
    fn required_text_counts_characters_not_bytes() {
        assert_eq!(required_text("name", " Áo thun ", 2, 8).unwrap(), "Áo thun");
        assert!(required_text("name", "", 1, 10).is_err());
        assert!(required_text("name", "a\u{0007}b", 1, 10).is_err());
    }
}
