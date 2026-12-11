//! Domain layer: entities, value objects, pure business rules and the ports (traits)
//! that infrastructure implements. No database, HTTP or Redis code lives here.

pub mod admin;
pub mod cart;
pub mod catalog;
pub mod common;
pub mod error;
pub mod order;
pub mod payment;
pub mod ports;
pub mod review;
pub mod user;
