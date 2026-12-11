# Assumptions and decisions

Every ambiguity resolved without asking the user is logged here. IDs are referenced from SRS.md and ADRs.

## Product assumptions

| ID | Assumption | Reason |
|---|---|---|
| A-01 | Single store operator with multiple SELLER accounts (staff/brands), not an open marketplace with seller onboarding, payouts or commissions. | "D2C" implies one business; payouts are out of Phase 1 scope. |
| A-02 | Registration only creates BUYER accounts. SELLER and ADMIN accounts are created by admins. A seed admin is created from env vars `SEED_ADMIN_EMAIL` / `SEED_ADMIN_PASSWORD`. | Prevents self-assigned privilege. |
| A-03 | A user has exactly one role (BUYER, SELLER or ADMIN). "Assign roles" means changing that role. | Simplest RBAC matching the 3 named roles. |
| A-04 | No email verification or password reset in Phase 1. | Not listed in Phase 1 scope; needs an email provider. |
| A-05 | Currency is VND only, stored as `BIGINT` đồng. No decimals, no multi-currency. | Spec mandates integer VND. |
| A-06 | Prices include VAT; no tax calculation. | Common for Vietnamese retail display prices. |
| A-07 | One order may contain items from several sellers; the order is a single shipment. | Avoids order splitting in MVP. |
| A-08 | Shipping fee: 30.000 ₫ flat; 50.000 ₫ for provinces outside Hà Nội and TP. Hồ Chí Minh; free when subtotal after discount ≥ 500.000 ₫. Stored in a `shipping_rules` table. | "Shipping fee" without a provider; table makes it adjustable. |
| A-09 | Coupons: one per order; type PERCENT (1–100) or FIXED (VND); optional `min_order_vnd`, `max_discount_vnd`, `starts_at`, `ends_at`, `usage_limit`. Discount applies to the item subtotal only, not shipping. | "Basic coupon". |
| A-10 | Stock is decremented at checkout (order PENDING), not at payment. PENDING orders unpaid after 30 minutes are cancelled and stock is restored. | Prevents overselling between checkout and payment. |
| A-11 | Cancellation: buyer may cancel own PENDING order; admin may cancel PENDING or PAID. Cancelling PAID records a refund-required event; the actual refund is manual in Phase 1. | Refund API varies per gateway. |
| A-12 | Sellers may move a PAID order to SHIPPED only if all items belong to them; otherwise only admins. | Fits A-07 single-shipment model. |
| A-13 | Product search uses PostgreSQL full-text search with the `unaccent` extension and the `simple` configuration (no Vietnamese stemmer exists in core Postgres). | Accent-insensitive matching for Vietnamese. |
| A-14 | Reviews cannot be edited or deleted in Phase 1 (one review per buyer per product). Moderation is deferred to Phase 2. | Keeps the MVP small; the UNIQUE (product_id, user_id) constraint prevents spam per buyer. |
| A-15 | Images are stored as URLs to legally reusable sources listed in ASSETS.md, or as generated SVG placeholders served by the frontend. No upload service in Phase 1. | No object storage in the stack; hotlinking copyrighted images is forbidden. |
| A-16 | Admin dashboard revenue counts orders in PAID, SHIPPED or DELIVERED. | Revenue = money received. |
| A-17 | After an admin disables an account or changes its role, the user's existing access token stays valid until it expires (at most 15 minutes); refresh tokens are revoked immediately on disable. | Stateless JWTs; the short TTL bounds the window (ADR-0003). |
| A-18 | `GET /payments/fake/{payment_id}/complete` is unauthenticated and exists only when PAYMENT_PROVIDER=fake. It simulates the gateway page and sends an HMAC-signed webhook through the same verification path. | Local demo without external accounts; never enabled with a real gateway. |
| A-19 | Low-stock threshold on the admin dashboard is 5 units (top 20 variants). | Common default for small catalogs. |
| A-20 | "Revenue today" uses the Vietnam calendar day (Asia/Ho_Chi_Minh). Revenue windows are by order creation time. | The shop operates in Vietnam. |
| A-21 | Cancelling an order returns its coupon use (used_count - 1) along with the stock. | The buyer did not actually benefit from the coupon. |
| A-22 | A correctly signed webhook that references an unknown payment is acknowledged (200) and ignored. A succeeded payment whose amount differs from the payment record does not pay the order; it is recorded as PAYMENT_AMOUNT_MISMATCH for manual review. | Prevents retry storms and protects against tampered amounts. |
| A-23 | Demo accounts use the reserved example.com domain; their passwords come from SEED_DEMO_PASSWORD. | No real people or addresses in seed data. |

## Technical decisions

| ID | Decision | Reason |
|---|---|---|
| T-01 | Access token in memory (JS) sent as `Authorization: Bearer`; refresh token in `HttpOnly; Secure; SameSite=Strict` cookie scoped to `/api/v1/auth`. Refresh and logout also require `X-CSRF-Token` matching a readable `csrf_token` cookie (double submit). | Meets CSRF requirement for the only cookie-authenticated flows. |
| T-02 | Refresh tokens are random 256-bit values; only their SHA-256 hash is stored, with `family_id` for reuse detection. | Stolen DB rows cannot be replayed. |
| T-03 | JWT signed with HS256 using `JWT_SECRET` (≥ 32 bytes) from env. | Single service; asymmetric keys unnecessary. |
| T-04 | Idempotency keys stored in PostgreSQL table `idempotency_keys` (user_id, key, request hash, response status/body, 24h expiry). Same key + different body → 422 `IDEMPOTENCY_KEY_REUSED`. In-flight duplicate → 409. | Must be transactional with the order write; Redis alone cannot guarantee that. |
| T-05 | Append-only enforced with a PostgreSQL trigger that raises on UPDATE/DELETE for `order_events`, `payment_events`, `audit_logs`, `inventory_movements`. Current order status lives in `orders.status` (a projection updated in the same transaction as its event). | Spec forbids changing financial records but status must be queryable. |
| T-06 | Cache-aside keys include a catalog version number (`catalog:v{n}:...`); every catalog write increments `catalog:version`. TTL 5 minutes. | O(1) invalidation of all list/search pages. |
| T-07 | Rate limiter: Redis sorted set sliding window via a Lua script (atomic). Fails open with a logged warning if Redis is down, except login which fails closed. | Availability vs. brute-force protection. |
| T-08 | Job queue: Redis Streams with a consumer group. Phase 1 uses it for order-expiry jobs; Phase 2 adds notifications. A periodic sweeper also cancels expired orders as a fallback. | Spec mandates Streams. |
| T-09 | Payment adapters: `FakeGateway` (default, local), `StripeGateway` (Checkout Session, test mode, webhook `Stripe-Signature` HMAC-SHA256), `VnpayGateway` (HMAC-SHA512 over sorted query). Selected by `PAYMENT_PROVIDER` env. | Works offline; real sandboxes need keys. |
| T-10 | TLS certificate for local nginx is a self-signed cert generated by a script at first start (`infra/certs/gen-cert.sh`), never committed. | No secrets in repo. |
| T-11 | Frontend i18n: a small typed dictionary (`vi` default, `en` stub) instead of a library. | Fewer dependencies, i18n-ready. |
| T-12 | Frontend tests: Vitest + Testing Library; E2E: Playwright. Backend coverage: cargo-llvm-cov. | Standard tooling for the stack. |
| T-13 | Pagination is page-based (`page`, `page_size`), max 100, returning `{ items, page, page_size, total }`. | Spec asks for pagination; offset is fine at MVP size. |
| T-14 | The whole site is HTTPS-only: nginx redirects port 80 to 443 and sends HSTS; the backend refuses non-https PUBLIC_BASE_URL/FRONTEND_URL, always sets Secure cookies and also sends HSTS. Backend containers are reachable only on the private compose network. | User requirement ("HTTPS not HTTP") and NFR-007. |
| T-15 | Idempotency keys are released on any error, so only successful responses are replayed (ADR-0004). | Errors depend on changing state (stock, status); replaying them would block legitimate retries. |
| T-16 | Checkout rate limiting fails open and login rate limiting fails closed when Redis is unavailable. | Availability of checkout matters more and row locks still prevent oversell; login throttling protects credentials. |
| T-17 | The SPA keeps the access token only in memory and restores the session on load with `POST /auth/refresh` (HttpOnly refresh cookie + `X-CSRF-Token` from the readable `csrf_token` cookie). One transparent refresh is attempted on a 401. | No token in localStorage (XSS exposure), CSRF double-submit for cookie flows (NFR-004). |
| T-18 | The checkout page creates one `Idempotency-Key` for the order and one for its payment when it opens; retries of the same submission reuse them. Order actions (cancel, ship, deliver, pay again) also use one key per page visit. | Double clicks and network retries never create two orders (ADR-0004). |
| T-19 | Admin product management reuses the seller screens (`/admin/products` → `GET /seller/products`, which returns every seller's products for ADMIN). There is no separate admin product API. | The backend already scopes `/seller/products` by role; avoids a duplicate endpoint. |
| T-20 | Size and color filter chips on the catalog use the fixed set of values present in the seed data. | The API has no facet endpoint in Phase 1; free-text values still work through the URL (`?size=`, `?color=`). |
| T-21 | Product images are original generated SVG placeholders (`frontend/scripts/gen-placeholders.mjs`); no third-party images are used or hotlinked. | Images rule: generated placeholders are allowed when no legal image fits; avoids license tracking for demo data. |
| T-22 | The frontend image is built from `frontend/Dockerfile` (node build → nginx). If no certificate is mounted, an entrypoint script generates a self-signed one, so nginx never serves plain HTTP content. | HTTPS-only requirement; works on first `docker compose up`. |
| T-23 | The nginx CSP allows `img-src 'self' data: https:` so product images that sellers enter as `https://` URLs (accepted by the API) can render; scripts, styles and connections stay `'self'` only. The project's own assets are self-hosted (ASSETS.md); sellers are responsible for the rights to the images they link. | Keeps the API contract usable without weakening script/style CSP. |
| T-24 | Native test environment while Docker is blocked (B-01): PostgreSQL 16.16 (EDB portable binaries) and Redis 5.0.14 (tporadowski Windows port) run from `../.tools`, outside the repository, with the secrets from `.env`. The backend runs as a single release binary on 127.0.0.1:8080. k6 measures the backend directly, without nginx and the second replica. E2E tests run through the Vite dev server over HTTPS (self-signed certificate) at https://localhost:5173. Redis 5 lacks some Redis 7 features, but the service uses only GET/SET/INCR, Lua scripts and Streams, which Redis 5 supports. | Lets every suite except nginx/compose run now instead of waiting for WSL2; the code under test is identical to the Docker build. |

## Environment assumptions

| ID | Assumption |
|---|---|
| E-01 | Dev machine: Windows 10, Rust 1.100, Node 26, k6 2.4, MSVC Build Tools 2022 (installed 2026-12-11 for the Rust linker; run cargo from PowerShell because Git Bash's coreutils `link.exe` shadows the MSVC linker). Docker Desktop is installed but cannot start: WSL2 is not installed (see BLOCKERS.md B-01). PostgreSQL and Redis run only inside Docker. |
| E-02 | Ports: nginx 443/80 exposed; backend, postgres, redis only on the compose network. |

## Model selection per role

| Role | Model | Reason |
|---|---|---|
| 1. Planning, architecture, review | Claude Opus 5.5 | Strongest reasoning model available: requirements, trade-offs, gate reviews. |
| 2. Design / UX-UI | Claude Opus 5.5 | Design systems and accessibility need careful reasoning. |
| 3. Frontend | Claude Opus 5.5 | Strongest coding model available in this session. |
| 4. Backend | Claude Opus 5.5 | Strongest coding model; Rust concurrency and security correctness matter most. |
| 5. Testing | Claude Sonnet 5.5 for test scaffolding when run as a subagent; Opus 5.5 for test review | Fast model is enough for boilerplate tests; review stays on the strongest model. |

All roles run in one Claude Code session; subagents are used only when explicitly requested.
