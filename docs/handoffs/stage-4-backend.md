# Handoff: Stage 4 (Backend) → Stage 3 (Frontend)

Date: 2026-12-11. Owner: role 4 (backend). Reviewer: role 1.

## Done
- **Rust service, layered.** `backend/src/{domain,application,infrastructure,interface}` (ADR-0001). The repositories, the cache, the rate limiter, the job queue, the hasher, the token signer and the payment gateway are all traits in `domain/ports.rs`.
- **Migrations.** `backend/migrations/0001_init.sql`:
  - every table has constraints;
  - foreign-key and filter/sort indexes are in place;
  - append-only triggers protect the financial tables;
  - the financial columns of `orders` are immutable.
- **Infrastructure.**
  - PostgreSQL repositories: all queries are parameterized.
  - Checkout: `SELECT ... FOR UPDATE` taken in variant-id order.
  - Webhooks: idempotent through `UNIQUE (provider, provider_event_id)`.
  - Redis: cache-aside with a version key, a sliding-window rate limiter written in Lua, and a Streams expiry queue.
  - Security: Argon2id (m=19456, t=2, p=1) and HS256 JWTs.
  - Payment gateways: fake, Stripe test mode and VNPay sandbox, all verified with constant-time HMAC.
  - Seed data: idempotent, protected by an advisory lock, VND prices, placeholder SVG images, and 2000 bulk products for k6.
- **Interface.**
  - All OpenAPI routes under `/api/v1`, with one error envelope that carries a `request_id`.
  - Security:
    - CSRF double-submit on refresh and logout;
    - refresh cookie is HttpOnly, Secure, SameSite=Strict;
    - security headers, including HSTS;
    - 1 MB body limit and a 30 s timeout.
  - `Idempotency-Key` is required on `POST /orders` and optional on cancel, status and payments.
- **Background workers.** An expiry consumer for the Redis Stream, a 60 s sweeper and an idempotency-key purge.
- **HTTPS only (user requirement).**
  - nginx redirects port 80 to 443, terminates TLS and sends HSTS.
  - The backend refuses non-https public URLs and always marks cookies `Secure`.
- **Infra.**
  - `backend/Dockerfile` runs as a non-root user and has a healthcheck.
  - `infra/docker-compose.yml` runs nginx, 2 backend replicas, PostgreSQL 16 and Redis, each with a healthcheck.
  - `compose.yaml` at the root makes plain `docker compose up` work.
  - `infra/nginx.conf`, `infra/certs/gen-cert.sh`, `infra/init-env.sh`, `.env.example` (no secrets in it) and `.gitignore`.
- **Docs.** ADR-0004 corrected (keys are released on any error; DB-role hardening listed as a limitation), the OpenAPI updated (VNPay IPN `GET`, `SERVICE_UNAVAILABLE`), and ASSUMPTIONS A-14, A-17..A-23 and T-14..T-16.

## Evidence
| Check | Result |
|---|---|
| `cargo test` (unit + HTTP-level) | 91 passed, 0 failed |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `tests/db_integration.rs` (4 P0 tests) | compiles; skipped because no database is available (BLOCKERS B-01) |

## Not done / risks
- The DB integration tests, `docker compose up`, the k6 run and EXPLAIN ANALYZE all wait on Docker (B-01).
- `cargo audit` has not run yet (Stage 5).
- Service-layer coverage has not been measured yet (Stage 5, using `cargo llvm-cov`).
- The frontend image is built by `frontend/Dockerfile`, which Stage 3 must create. It has to serve `dist/`, the placeholder SVGs at `/img/placeholder/{category-slug}.svg`, and generate a self-signed certificate on first start.

## Next step
Stage 3: build the React SPA in `frontend/`. It needs:
- the design tokens from `docs/ux/design-system.md`;
- API types matching `docs/api/openapi.yaml`;
- loading, error and empty states on every screen;
- a `/fake-pay/:paymentId` page and the `/account/orders/:id` page, which are the payment redirect targets;
- the 11 placeholder SVGs: ao-thun-nam, ao-so-mi-nam, quan-nam, ao-nu, vay-dam, giay-the-thao, dep-sandal, tui-xach, mu-non, do-gia-dung, trang-tri;
- the Dockerfile that serves the build behind HTTPS.
