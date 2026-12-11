//! Application layer: use-case services. Each depends only on domain ports.

pub mod addresses;
pub mod admin;
pub mod auth;
pub mod cart;
pub mod catalog;
pub mod checkout;
pub mod orders;
pub mod payments;
pub mod reviews;

#[cfg(test)]
pub mod testing;

use crate::domain::error::{AppError, AppResult};

/// Runs CPU-heavy work (Argon2) off the async executor.
pub(crate) async fn blocking<T, F>(f: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    tokio::task::spawn_blocking(f).await.map_err(|e| AppError::Internal(format!("blocking task failed: {e}")))
}
