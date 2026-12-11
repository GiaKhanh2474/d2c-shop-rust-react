use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::common::{char_len, clean_optional};
use super::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub id: Uuid,
    pub product_id: Uuid,
    pub user_id: Uuid,
    pub user_name: String,
    pub rating: i16,
    /// Stored raw; rendered escaped by the client (FR-071, NFR-003).
    pub content: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviewInput {
    pub rating: i16,
    #[serde(default)]
    pub content: Option<String>,
}

impl ReviewInput {
    pub fn normalize(mut self) -> AppResult<Self> {
        if !(1..=5).contains(&self.rating) {
            return Err(AppError::field("rating", "must be between 1 and 5"));
        }
        self.content = clean_optional(self.content.take());
        if let Some(content) = &self.content {
            if char_len(content) > 2000 {
                return Err(AppError::field("content", "must be at most 2000 characters"));
            }
            if content.chars().any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t') {
                return Err(AppError::field("content", "must not contain control characters"));
            }
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_input_rules() {
        let ok = ReviewInput { rating: 5, content: Some("  <b>Tốt</b>  ".into()) }.normalize().unwrap();
        assert_eq!(ok.content.as_deref(), Some("<b>Tốt</b>"), "HTML is kept raw and escaped on render");
        assert!(ReviewInput { rating: 0, content: None }.normalize().is_err());
        assert!(ReviewInput { rating: 6, content: None }.normalize().is_err());
        assert!(ReviewInput { rating: 3, content: Some("x".repeat(2001)) }.normalize().is_err());
        assert_eq!(ReviewInput { rating: 3, content: Some("   ".into()) }.normalize().unwrap().content, None);
    }
}
