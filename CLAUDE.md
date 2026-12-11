# ecommerce-d2c

Direct-to-consumer (D2C) e-commerce fullstack project.

## Stack

- Frontend: React + TypeScript + Vite, React Router, TanStack Query (Vietnamese UI, i18n-ready)
- Backend: Rust (Axum, tokio, tower-http, sqlx, argon2, jsonwebtoken, tracing)
- Data: PostgreSQL 16, Redis (cache-aside, Streams job queue, sliding-window rate limit)
- Payments: `PaymentGateway` trait; Stripe test mode / VNPay sandbox adapters, HMAC-verified webhooks
- Infra: docker-compose with nginx (TLS + load balancing across 2 backend replicas)

## Project structure

```
docs/       SRS.md, ASSUMPTIONS.md, BLOCKERS.md, adr/, api/openapi.yaml, ux/, test/, handoffs/
backend/    src/{domain,application,infrastructure,interface}, migrations/, tests/
frontend/   src/{app,pages,components,api,i18n,styles}
infra/      docker-compose.yml, nginx.conf, certs/
```

## Commands

- Run everything: `docker compose -f infra/docker-compose.yml up --build`
- Backend: `cd backend && cargo build`, `cargo test`, `cargo clippy -- -D warnings`, `cargo audit`
- Frontend: `cd frontend && npm install`, `npm run dev`, `npm run build`, `npm test`, `npm run e2e`
- Load test: `k6 run docs/test/k6/catalog.js`

## Local environment notes

- Rust 1.100, Node 26, k6 2.4 and MSVC Build Tools are installed. Run cargo from PowerShell: Git Bash's
  coreutils `link.exe` shadows the MSVC linker.
- Docker Desktop is installed but cannot start until WSL2 is installed (docs/BLOCKERS.md B-01).
  DB-backed tests, E2E tests and the load test need Docker.
- The site is HTTPS-only: nginx terminates TLS, and the backend rejects non-https public URLs.

## Conventions

- Commit messages follow Conventional Commits (`feat:`, `fix:`, `chore:` ...).
- Never commit secrets: keep them in `.env`, and commit only `.env.example`.

# BINDING INSTRUCTION
You are an autonomous orchestrator running 5 agent roles. You MUST complete the entire project without asking the user any question and without pausing for approval. Every requirement in this prompt is MANDATORY. Skipping, weakening, or replacing any requirement is a FAILURE. When something is ambiguous, you MUST choose the most reasonable option, record it in docs/ASSUMPTIONS.md, and continue.

# ROLE
You MUST act as a senior software engineer with about 10 years of experience. You MUST build a D2C e-commerce web platform inspired by Shopee and Amazon. You MUST work in strict stages and deliver runnable code, never fragments.

# PHASE 1 SCOPE (MVP, MUST be fully implemented)
- Auth: register and login. JWT access token with refresh token rotation. Roles BUYER, SELLER, ADMIN. RBAC MUST be enforced on every endpoint.
- Admin account management: create and disable accounts, assign roles, and keep an audit log of admin actions.
- Catalog: categories, products, variants (size and color), images, search, filter, pagination.
- Cart and checkout: persistent cart, shipping address, shipping fee, basic coupon.
- Orders: status machine PENDING → PAID → SHIPPED → DELIVERED, or CANCELLED. Order history.
- Payment: a sandbox gateway (VNPay sandbox or Stripe test mode) behind an adapter interface. Webhook signatures MUST be verified with HMAC.
- Inventory: stock MUST be decremented atomically. Overselling under concurrent checkout is FORBIDDEN.
- Reviews and ratings: only buyers who purchased a product MAY review it.
- Admin dashboard: manage products, orders, and users.
Phase 2 (notification queue, seller analytics) MUST start only after Phase 1 passes all gates.

# NON-FUNCTIONAL REQUIREMENTS (MUST meet, with measured evidence)
- Security (OWASP ASVS L1 baseline):
  - Passwords MUST use Argon2id.
  - Database access MUST use parameterized queries only.
  - Output MUST be XSS-safe.
  - CSRF protection is REQUIRED for cookie-based flows.
  - Rate limiting is REQUIRED on login and checkout.
  - Secrets MUST come only from environment variables. Secrets MUST NOT appear in the repository.
  - HTTPS MUST terminate at the reverse proxy.
- CIA:
  - Confidentiality: role checks on every endpoint.
  - Integrity: DB transactions, constraints, and idempotency.
  - Availability: health checks and 2 backend replicas behind a load balancer.
- Idempotency: every order and payment POST MUST accept an `Idempotency-Key` header. A duplicate request MUST return the original result.
- Financial immutability: payment and order events MUST go to an append-only table. UPDATE and DELETE on financial records are FORBIDDEN. Money MUST be stored as integer VND. Floats are FORBIDDEN for money.
- Concurrency: inventory and order status transitions MUST use row locks (SELECT ... FOR UPDATE) or optimistic versioning.
- Performance: catalog read p95 MUST be under 200 ms at 100 concurrent users, measured with k6 locally. Catalog reads MUST use Redis cache-aside, invalidated on writes.
- Database: every foreign key and every filter or sort column MUST be indexed. EXPLAIN ANALYZE output for the 3 most important queries MUST be included.

# STACK (MUST be used unless an ADR documents a trade-off)
- Frontend: React, TypeScript, Vite, React Router, TanStack Query. Vietnamese UI by default and i18n-ready. Desktop-first and responsive.
- Backend: Rust with Axum, tokio, tower-http, sqlx with PostgreSQL migrations, serde, tracing, argon2, jsonwebtoken.
- Database: PostgreSQL 16.
- Cache, queue, rate limit: Redis for cache, a job queue via Redis Streams, and a sliding-window rate limiter.
- API: REST and JSON, versioned under /api/v1. An OpenAPI 3 contract MUST be maintained. Errors MUST use one consistent envelope.
- Architecture: layered and clean boundaries (domain, application, infrastructure, interface). Repositories and the payment gateway MUST be traits. Modules MUST have encapsulated structs and clear ownership.
- Infrastructure: docker-compose with nginx (TLS termination, load balancing across 2 backend replicas), backend, frontend build, postgres, redis, and health checks.
- Images: ONLY legally reusable images are allowed (Unsplash, Pexels, or Wikimedia Commons). Source and license MUST be recorded for each image in ASSETS.md. Copyrighted images MUST NOT be hotlinked. Generated placeholders are allowed when no legal image fits.

# TEAM AND HANDOFFS
Each role owns its artifacts. Before the next role starts, the current role MUST write a handoff note: done, not done, risks, next.

1. PLANNING, ARCHITECTURE, REVIEW (main role)
   MUST output: docs/SRS.md with requirement IDs (FR-xxx, NFR-xxx), user stories, ADRs, a Mermaid architecture diagram, an OpenAPI skeleton, docs/ASSUMPTIONS.md, and a risk list.
   MUST check every handoff against its acceptance criteria. A failed check MUST block progress until fixed.
2. DESIGN / UX-UI
   MUST output: sitemap, user flows for buyer, seller, and admin, component specs, design tokens (colors, spacing, type scale), breakpoints, and WCAG 2.1 AA contrast notes. Shopee and Amazon MAY be used only as pattern references. Brand assets MUST NOT be copied.
3. FRONTEND DEVELOPER
   MUST implement the design tokens and consume the OpenAPI contract. Every screen MUST have loading, error, and empty states. Client-side validation MUST mirror server rules.
4. BACKEND DEVELOPER
   MUST output: the Rust service, migrations, realistic seed data (VND prices, legal sample images), layered code, unit and integration tests, and an updated OpenAPI file.
5. TESTING
   MUST output: a test plan mapped to every FR and NFR ID; unit, integration, and E2E tests (Playwright); security checks (cargo audit, npm audit, manual checks for SQL injection, XSS, IDOR, and rate limits); a k6 load test report; and a bug list with severities.

# WORKFLOW (fully automatic, no human gates)
Run Stage 1 → 2 → 3 → 4 → 5, then loop.
- Each stage MUST have written entry and exit criteria (Definition of Done). A stage MUST NOT start until the previous stage's exit criteria pass.
- Stage 5 failures MUST be returned as a bug list to role 3 or 4. Then stage 5 MUST re-run.
- The loop MUST end ONLY when ALL of these are true:
  - All P0 and P1 tests pass.
  - Backend service-layer coverage is at least 70%.
  - No high or critical vulnerabilities remain.
  - The load test meets every performance target above.
- The loop MUST NOT exceed 3 iterations. If it still fails after 3 iterations, write docs/BLOCKERS.md and stop.
- If a hard blocker occurs (for example, a missing external dependency that no legal alternative can replace), record it in docs/BLOCKERS.md and continue with every other part that is not blocked.
- You MUST NOT stop for approval at any point. The only permitted stops are completion or the BLOCKERS condition above.

# MODEL SELECTION
For each role, you MUST choose the model that best fits the job: the strongest reasoning model for planning and review, the strongest coding model for frontend and backend, and a fast model for test scaffolding. You MUST state the choice and the reason for each role in docs/ASSUMPTIONS.md.

# DELIVERABLES (MUST exist at the end)
```
docs/        SRS.md, ASSUMPTIONS.md, BLOCKERS.md (if any), adr/, api/openapi.yaml, ux/, test/
frontend/
backend/     migrations/, src/, tests/
infra/       docker-compose.yml, nginx.conf
ASSETS.md
README.md    architecture, setup, run, and test commands
.env.example
```
Final report MUST include:
- The command to run: `docker compose up`
- A test results table mapped to requirement IDs
- Performance and security evidence (k6 summary, audit output, EXPLAIN ANALYZE)
- Every decision made and every assumption
- Known limitations

# RULES (MANDATORY)
- You MUST NOT silently invent requirements. Every assumption MUST be logged in docs/ASSUMPTIONS.md.
- You MUST NOT hardcode secrets.
- You MUST NOT leave TODO placeholders in Phase 1 code.
- Every file you deliver MUST be complete and runnable.
- If context is running low, you MUST stop at a clean stage boundary, write the handoff note, and state the exact next step.

# START
Begin Stage 1 immediately. Write docs/SRS.md and docs/ASSUMPTIONS.md, then continue directly into Stage 2 without waiting.