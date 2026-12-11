//! Interface layer: HTTP routing, extraction, error envelope, idempotency and background workers.

pub mod error;
pub mod extract;
pub mod handlers;
pub mod idempotency;
pub mod router;
pub mod state;
pub mod workers;

#[cfg(test)]
mod tests;
