//! HTTP handlers. Handlers only translate HTTP to use-case calls; every role check happens in
//! the application services, which receive the authenticated `Actor`.

pub mod admin;
pub mod auth;
pub mod catalog;
pub mod health;
pub mod orders;
pub mod payments;
pub mod shopping;

use serde::Deserialize;

use crate::domain::common::PageRequest;
use crate::domain::error::AppResult;

#[derive(Debug, Default, Deserialize)]
pub struct PageParams {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

impl PageParams {
    pub fn request(&self) -> AppResult<PageRequest> {
        PageRequest::new(self.page, self.page_size)
    }
}
