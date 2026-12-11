# Software Requirements Specification: ecommerce-d2c

Version 1.0 (Phase 1 MVP). Owner: Role 1 (Planning, Architecture, Review).

## 1. Purpose and scope

A direct-to-consumer e-commerce web platform. Buyers browse a catalog, buy products and leave reviews. Sellers manage their own products. Admins manage accounts, catalog and orders. The UI patterns follow common marketplace conventions (as on Shopee and Amazon), with original branding.

Phase 1 is the MVP below. Phase 2 (notification queue consumers, seller analytics) starts only after every Phase 1 gate passes.

## 2. Actors

| Actor | Description |
|---|---|
| Guest | Unauthenticated visitor. Can browse and search the catalog. |
| BUYER | Registered customer. Cart, checkout, orders, reviews. |
| SELLER | Manages own products, variants, stock; sees orders containing own items. |
| ADMIN | Manages users, roles, all products, all orders; reads the audit log. |
| Payment gateway | External sandbox (Stripe test mode / VNPay sandbox), calls the webhook. |

## 3. Functional requirements

### Auth (FR-AUTH)
| ID | Requirement | Priority |
|---|---|---|
| FR-001 | A guest can register with email, password (min 8 chars, max 128) and full name. New accounts get role BUYER. | P0 |
| FR-002 | A user can log in with email and password and receives a JWT access token (15 min) and a refresh token (7 days). | P0 |
| FR-003 | The refresh token is rotated on every use. Reusing a rotated refresh token revokes the whole token family. | P0 |
| FR-004 | A user can log out, which revokes the current refresh token family. | P1 |
| FR-005 | Disabled accounts cannot log in or refresh. | P0 |
| FR-006 | Every endpoint declares its allowed roles; the server enforces them (RBAC). Resource ownership is checked (no IDOR). | P0 |

### Admin account management (FR-ADM)
| ID | Requirement | Priority |
|---|---|---|
| FR-010 | Admin can list and search users (paginated). | P0 |
| FR-011 | Admin can create an account with any role. | P0 |
| FR-012 | Admin can disable and re-enable an account. Disabling revokes its refresh tokens. | P0 |
| FR-013 | Admin can assign roles to a user. | P0 |
| FR-014 | Every admin mutation writes an append-only audit log entry (actor, action, target, before/after, IP, time). | P0 |
| FR-015 | Admin can read the audit log (paginated, filter by actor/action/date). | P1 |

### Catalog (FR-CAT)
| ID | Requirement | Priority |
|---|---|---|
| FR-020 | Categories form a tree (parent/child). Admin manages categories. | P0 |
| FR-021 | A product has name, slug, description, category, seller, images, status (DRAFT/ACTIVE/ARCHIVED). | P0 |
| FR-022 | A product has 1..n variants (SKU, size, color, price in integer VND, stock). | P0 |
| FR-023 | Sellers create/update/archive their own products; admins can manage any product. | P0 |
| FR-024 | Full-text search over product name and description (Vietnamese text, accent-insensitive). | P0 |
| FR-025 | Filter by category, price range, rating, size, color; sort by newest, price asc/desc, rating, best-selling. | P0 |
| FR-026 | Listing endpoints are paginated (page, page_size ≤ 100) and return total count. | P0 |
| FR-027 | Product detail shows variants, stock availability, images, average rating and review count. | P0 |

### Cart and checkout (FR-CART)
| ID | Requirement | Priority |
|---|---|---|
| FR-030 | A buyer's cart is persisted server-side and survives logout/login. | P0 |
| FR-031 | Buyer can add, update quantity, and remove cart items; quantity cannot exceed available stock. | P0 |
| FR-032 | Buyer manages shipping addresses (name, phone, address line, ward, district, province). | P0 |
| FR-033 | Shipping fee is computed from a flat rule table (see ASSUMPTIONS A-08). | P0 |
| FR-034 | Buyer can apply one coupon (percent or fixed amount, min order, max discount, validity window, usage limit). | P1 |
| FR-035 | Checkout creates an order from the cart in one transaction, reserves stock atomically, and clears the cart. | P0 |

### Orders (FR-ORD)
| ID | Requirement | Priority |
|---|---|---|
| FR-040 | Order states: PENDING → PAID → SHIPPED → DELIVERED; PENDING or PAID → CANCELLED. No other transitions. | P0 |
| FR-041 | Cancelling restores reserved stock. | P0 |
| FR-042 | Unpaid PENDING orders expire after 30 minutes and are cancelled automatically. | P1 |
| FR-043 | Buyer sees own order history and detail; seller sees orders containing own items; admin sees all. | P0 |
| FR-044 | Admin (or seller for own items) can mark PAID orders SHIPPED and SHIPPED orders DELIVERED. | P0 |
| FR-045 | Every state change is recorded as an append-only order event. | P0 |

### Payment (FR-PAY)
| ID | Requirement | Priority |
|---|---|---|
| FR-050 | Payment runs through a `PaymentGateway` trait with Stripe test mode and VNPay sandbox adapters plus a local fake adapter for tests. | P0 |
| FR-051 | Starting a payment returns a redirect/checkout URL from the gateway. | P0 |
| FR-052 | The gateway webhook is verified with HMAC (constant-time compare) before any processing. Invalid signatures return 401 and change nothing. | P0 |
| FR-053 | A successful payment webhook moves the order PENDING → PAID exactly once, even if delivered several times. | P0 |
| FR-054 | Every payment attempt and webhook is recorded in an append-only payment event table. | P0 |

### Inventory (FR-INV)
| ID | Requirement | Priority |
|---|---|---|
| FR-060 | Stock is decremented atomically at checkout (row lock on variant). Stock can never go below 0. | P0 |
| FR-061 | Concurrent checkouts for the last unit: exactly one succeeds; others get 409 OUT_OF_STOCK. | P0 |
| FR-062 | Sellers/admins can adjust stock; every adjustment is logged. | P1 |

### Reviews (FR-REV)
| ID | Requirement | Priority |
|---|---|---|
| FR-070 | A buyer can review a product only if they have a DELIVERED order containing it. One review per buyer per product. | P0 |
| FR-071 | A review has rating 1–5 and optional text (≤ 2000 chars). Text is stored raw and rendered escaped. | P0 |
| FR-072 | Product average rating and review count are kept up to date. | P1 |

### Admin dashboard (FR-DASH)
| ID | Requirement | Priority |
|---|---|---|
| FR-080 | Dashboard overview: order counts by status, revenue (PAID+) for today / 7 days / 30 days, low-stock variants. | P1 |
| FR-081 | Admin screens to manage products, orders (with status actions) and users. | P0 |

## 4. Non-functional requirements

| ID | Requirement | Verification |
|---|---|---|
| NFR-001 | Passwords hashed with Argon2id (m=19456 KiB, t=2, p=1, OWASP). | Unit test on hash prefix `$argon2id$` |
| NFR-002 | All SQL via sqlx parameterized queries; no string-built SQL. | Code review + grep gate + SQLi tests |
| NFR-003 | Output XSS-safe: API returns JSON only; React escapes; no `dangerouslySetInnerHTML`; CSP header. | Lint rule + XSS test |
| NFR-004 | CSRF: refresh token in `HttpOnly; Secure; SameSite=Strict` cookie, refresh/logout require `X-CSRF-Token` double-submit header. | Integration test |
| NFR-005 | Rate limit (Redis sliding window): login 5/min per IP+email, checkout 10/min per user. 429 with `Retry-After`. | Integration test |
| NFR-006 | Secrets only from env vars; `.env.example` committed with placeholders; secret scan clean. | Repo scan |
| NFR-007 | HTTPS terminates at nginx; backend only on internal network; HSTS header. | Config review |
| NFR-008 | Role check on every endpoint (confidentiality). | Route table test |
| NFR-009 | Integrity: transactions, CHECK/FK/UNIQUE constraints. | Migration review + tests |
| NFR-010 | Availability: `/health/live` and `/health/ready` (DB + Redis); 2 backend replicas behind nginx. | docker compose |
| NFR-011 | Every order/payment POST accepts `Idempotency-Key`; duplicates return the stored original response (24h). | Integration test |
| NFR-012 | Payment/order events append-only: DB triggers reject UPDATE/DELETE on event tables. | Migration test |
| NFR-013 | Money stored as `BIGINT` VND; no floats for money anywhere (Rust `i64`, TS integer `number`). | Code review |
| NFR-014 | Inventory and order status changes use `SELECT ... FOR UPDATE`. | Concurrency test |
| NFR-015 | Catalog read p95 < 200 ms at 100 VUs (k6, local). | k6 report |
| NFR-016 | Catalog reads use Redis cache-aside, invalidated on product/variant/category writes. | Integration test |
| NFR-017 | Every FK and every filter/sort column indexed; EXPLAIN ANALYZE for top 3 queries documented. | docs/test/explain.md |
| NFR-018 | Uniform error envelope `{ "error": { "code", "message", "details", "request_id" } }`. | Contract test |
| NFR-019 | Structured JSON logs with request id; no secrets or passwords logged. | Review |
| NFR-020 | WCAG 2.1 AA contrast; keyboard reachable controls. | Design + axe check |
| NFR-021 | Backend service-layer test coverage ≥ 70%. | cargo-llvm-cov |
| NFR-022 | No high/critical vulnerabilities in `cargo audit` / `npm audit`. | Audit output |

## 5. User stories

- US-01 As a guest, I search "áo thun" and filter by size M and price ≤ 200.000 ₫ so I find a shirt quickly. (FR-024, FR-025)
- US-02 As a buyer, I add two variants to my cart, log out, log back in, and my cart is still there. (FR-030)
- US-03 As a buyer, I check out with a saved address and coupon, pay in sandbox, and see the order as PAID. (FR-033..035, FR-050..053)
- US-04 As a buyer, when two of us buy the last item at once, only one of us gets it and the other sees a clear "out of stock" message. (FR-061)
- US-05 As a buyer, after my order is delivered I rate the product 5 stars. (FR-070)
- US-06 As a seller, I create a product with 6 variants and images and publish it. (FR-021..023)
- US-07 As an admin, I disable a fraudulent account, and the audit log shows who did it and when. (FR-012, FR-014)
- US-08 As an admin, I mark paid orders as shipped from the dashboard. (FR-044, FR-081)

## 6. Architecture

See ADRs in `docs/adr/` and the contract in `docs/api/openapi.yaml`.

```mermaid
flowchart LR
  B[Browser<br/>React SPA] -->|HTTPS 443| N[nginx<br/>TLS, static files,<br/>load balancer]
  N -->|/api/v1| A1[backend replica 1<br/>Axum]
  N -->|/api/v1| A2[backend replica 2<br/>Axum]
  A1 --> P[(PostgreSQL 16)]
  A2 --> P
  A1 --> R[(Redis<br/>cache, rate limit,<br/>Streams queue)]
  A2 --> R
  PG[Payment gateway<br/>Stripe test / VNPay sandbox] -->|webhook HMAC| N
  A1 -->|create payment| PG
```

Backend layers (dependencies point inward):

```mermaid
flowchart TB
  I[interface<br/>Axum handlers, DTOs, extractors, middleware] --> AP[application<br/>services, use cases]
  AP --> D[domain<br/>entities, value objects, state machine, repository traits]
  INF[infrastructure<br/>sqlx repos, Redis, payment adapters, JWT, argon2] --> D
  I --> INF
```

## 7. Risks

| ID | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R-01 | Docker / k6 missing on dev machine: DB tests, E2E and load test cannot run until installed. | High | High | Install via winget; tests runnable via compose; otherwise logged in BLOCKERS.md. |
| R-02 | Overselling under concurrency. | Medium | High | Row locks + CHECK (stock >= 0) + concurrency test. |
| R-03 | Duplicate webhook/payment processing. | High | High | Idempotent state transition + unique gateway event id. |
| R-04 | Refresh token theft. | Medium | High | Rotation + family revocation + HttpOnly cookie. |
| R-05 | Cache staleness after writes. | Medium | Medium | Versioned cache keys bumped on write. |
| R-06 | Real gateway credentials unavailable. | High | Medium | Fake gateway adapter for local runs; Stripe adapter enabled by env. |
| R-07 | Scope size vs. a single run. | High | Medium | Strict stage boundaries with handoff notes. |
