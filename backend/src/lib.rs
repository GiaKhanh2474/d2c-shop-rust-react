//! ecommerce-d2c backend: layered architecture (see docs/adr/0001-layered-architecture.md).
//!
//! - `domain`: entities, value objects, business rules, repository and gateway traits.
//! - `application`: use-case services depending only on domain traits.
//! - `infrastructure`: PostgreSQL, Redis, payment gateways, crypto.
//! - `interface`: Axum HTTP layer and background workers.

pub mod application;
pub mod config;
pub mod domain;
pub mod infrastructure;
pub mod interface;
