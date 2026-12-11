# ADR-0001: Layered (clean) architecture for the Rust backend

Status: Accepted (2026-12-11)

## Context
The spec requires clean boundaries (domain, application, infrastructure, interface), trait-based repositories and payment gateway, and testable services with ≥ 70% coverage.

## Decision
One Cargo crate `backend` with four top-level modules:

- `domain`: entities, value objects (`Money(i64)`, `Email`, `Role`, `OrderStatus`), the order state machine, domain errors, and repository / gateway **traits**. No sqlx, axum or redis imports.
- `application`: services (`AuthService`, `CatalogService`, `CartService`, `CheckoutService`, `OrderService`, `PaymentService`, `ReviewService`, `AdminService`). They depend only on domain traits, received as `Arc<dyn Trait>`.
- `infrastructure`: sqlx Postgres repositories, Redis cache / rate limiter / stream queue, payment adapters, Argon2 hasher, JWT issuer, config from env.
- `interface`: Axum router, handlers, DTOs, extractors (`AuthUser`, `RequireRole`), middleware (request id, rate limit, idempotency), error envelope, OpenAPI.

Transactional use cases (checkout, payment confirmation, status transitions) are methods on repository traits that the Postgres implementation runs inside one sqlx transaction with row locks. Business rules (state machine, stock check, pricing) are pure domain functions called from both the services and the repositories, so they are tested once without a database.

## Consequences
- Services are unit-testable with in-memory fakes, which do not need Docker.
- A single crate keeps build times and wiring simple; it can be split into a workspace later.
- Slight boilerplate for traits and DTO mapping.
