# Mầm — D2C e-commerce platform

A direct-to-consumer shop inspired by Shopee and Amazon:
- catalog with search and filters;
- persistent cart and checkout with coupons;
- an order state machine;
- a sandboxed payment gateway with HMAC-verified webhooks;
- reviews limited to buyers who received the product;
- seller and admin consoles with an audit log.

The UI is in Vietnamese and i18n-ready. The site is **HTTPS-only**.

## Architecture

```mermaid
flowchart LR
  B[Browser] -- HTTPS 443 --> N[nginx<br/>TLS termination + SPA + load balancer]
  N -- HTTP 80 → 301 HTTPS --> B
  N -- /api/ --> A1[backend1<br/>Rust/Axum]
  N -- /api/ --> A2[backend2<br/>Rust/Axum]
  A1 & A2 --> P[(PostgreSQL 16)]
  A1 & A2 --> R[(Redis<br/>cache · rate limit · Streams)]
  G[Payment gateway<br/>fake / Stripe test / VNPay sandbox] -- signed webhook --> N
```

- **Backend** (`backend/`). Rust, Axum, sqlx and tokio, in layers: `domain` → `application` → `infrastructure` → `interface` (ADR-0001).
  - Repositories, the cache, the rate limiter, the queue and the payment gateway are traits.
  - Money is integer VND.
  - Order and payment events go to append-only tables protected by triggers.
  - Stock is decremented under `SELECT ... FOR UPDATE` (ADR-0002).
  - Idempotency keys protect orders and payments (ADR-0004).
  - Redis provides cache-aside, a sliding-window rate limiter and a Streams queue for order expiry (ADR-0005).
- **Frontend** (`frontend/`). React 19, TypeScript, Vite, React Router and TanStack Query, built on design tokens from `docs/ux/`.
- **Infra** (`infra/`).
  - `docker-compose.yml`: nginx, 2 backend replicas, PostgreSQL, Redis, all with health checks.
  - `nginx.conf`: TLS 1.2/1.3, HSTS, CSP.
  - Self-signed certificates for local use.
- **Docs** (`docs/`).
  - `SRS.md` (FR/NFR IDs), `ASSUMPTIONS.md`, `BLOCKERS.md`.
  - `adr/`, `api/openapi.yaml` (the contract), `ux/`, `test/`, `handoffs/`.

## Setup and run

Requirements: Docker with Compose v2. On Windows, Docker Desktop needs WSL2.

```sh
sh infra/init-env.sh            # creates .env with random secrets (never committed)
docker compose up --build       # root compose.yaml includes infra/docker-compose.yml
```

Then open **https://localhost**. The certificate is self-signed, so the browser will ask you to accept it once. Plain `http://localhost` redirects to HTTPS.

Seeded data:
- 16 categories, 22 demo products and 2000 bulk products (for load tests);
- coupons `WELCOME10` and `GIAM30K`;
- the admin `admin@example.com`, whose password is `SEED_ADMIN_PASSWORD` in `.env`;
- demo users `buyer@example.com`, `buyer2@example.com`, `seller@example.com` and `seller2@example.com`, whose password is `SEED_DEMO_PASSWORD` in `.env`.

Payments use `PAYMENT_PROVIDER=fake` by default. That is a local sandbox page that signs a real webhook. To use the official sandboxes instead, set `stripe` (with the test keys) or `vnpay` (with the sandbox merchant).

To use a real certificate, put `cert.pem` and `key.pem` in `infra/certs/` (see `infra/certs/gen-cert.sh`) and set `TLS_HOSTNAME`, `PUBLIC_BASE_URL` and `FRONTEND_URL` to your `https://` domain.

## Development

```sh
# backend (run cargo from PowerShell on Windows: Git Bash's link.exe shadows the MSVC linker)
cd backend
cargo build
cargo test                       # unit + HTTP tests; DB tests run when TEST_DATABASE_URL is set
cargo clippy --all-targets -- -D warnings
cargo audit

# frontend
cd frontend
npm install
npm run dev                      # https://localhost:5173, proxies /api to https://localhost
npm test                         # Vitest unit/component tests
npm run typecheck
npm run build
E2E_DEMO_PASSWORD=... E2E_ADMIN_PASSWORD=... npm run e2e   # Playwright, against the running stack

# load test (stack running)
k6 run docs/test/k6/catalog.js
```

## Tests and evidence
- Test plan and results mapped to FR/NFR: `docs/test/`.
- Stage handoffs with the checks that were run: `docs/handoffs/`.
- Known blockers (for example, Docker/WSL2 on the build machine): `docs/BLOCKERS.md`.
- Image sources and licenses: `ASSETS.md`.

## Security notes
- Passwords use Argon2id.
- Every SQL statement is parameterized.
- React escapes all output; there is no raw HTML.
- CSRF uses a double-submit token for the cookie-based refresh and logout.
- Login is limited to 5 attempts per minute per IP and email; checkout to 10 per minute per user.
- RBAC is enforced on every endpoint.
- Secrets come only from environment variables (`.env.example` lists them, all empty).
