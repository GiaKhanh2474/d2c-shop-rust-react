# Final report: Phase 1, loop iteration 2

Date: 2026-12-11. Prepared by role 1 (review) from the role 5 (testing) results.

## How to run
```sh
sh infra/init-env.sh      # once: creates .env with random secrets
docker compose up --build # then open https://localhost
```

## Exit criteria status
| Criterion | Result | Status |
|---|---|---|
| All P0/P1 tests pass | Backend: 91 unit + HTTP tests and 4 DB integration tests pass on real PostgreSQL 16. Frontend: 41 Vitest tests pass. E2E: 13 of 14 Playwright tests pass. The 14th checks nginx's HTTP→HTTPS redirect and needs the compose stack (B-01). | **Met, except the nginx-only check** |
| Backend service-layer coverage ≥ 70% | `src/application`: **97.8%** lines (1276/1305). Whole crate: 68.3% lines in the unit run. | **Met** |
| No high/critical vulnerabilities | `npm audit`: 0. `cargo audit`: 0 high/critical (2 medium advisories in never-compiled crates, reviewed). | **Met** |
| k6 p95 < 200 ms at 100 VUs | **p95 1.6 ms**, p99 4.7 ms, 39 863 requests, 0% failed. Measured against the backend directly (T-24). | **Met** |

Iteration 1 found 4 bugs (BUG-001..004). Iteration 2 ran the suites that need a database and found 2 more (BUG-005, BUG-006). All 6 are fixed. The only check left is the nginx/compose layer: the HTTP→HTTPS redirect, TLS in front of 2 replicas, and the compose health checks. That needs Docker (B-01).

## Test results by requirement
The full matrix is in [`test-plan.md`](test-plan.md). Summary:

| Group | IDs | Executed and passing | Written, waiting for Docker |
|---|---|---|---|
| Auth and RBAC | FR-001..006, NFR-001, 004, 008 | all | — |
| Admin and audit | FR-010..015 | all unit | E2E admin journey |
| Catalog | FR-020..027, NFR-016 | all unit + FE | E2E search, seller create |
| Cart and checkout | FR-030..035, NFR-011 | all unit/HTTP + FE | DB oversell, E2E buyer journey |
| Orders | FR-040..045 | all unit | DB cancel / transitions |
| Payments | FR-050..054, NFR-012 | signature, idempotency (unit/HTTP) | DB webhook replay, append-only triggers |
| Inventory | FR-060..062, NFR-014 | — | DB concurrency (40 buyers, stock 10) |
| Reviews | FR-070..072, NFR-003 | all unit + FE XSS | — |
| Dashboard | FR-080..081 | unit | E2E |
| Platform | NFR-002, 005..007, 009..010, 013, 015, 017..022 | 002, 005 (logic), 006, 007 (unit), 013, 018..022 | 009, 010 (compose), 015 (k6), 017 (EXPLAIN) |

## Commands and output
| Check | Command | Output |
|---|---|---|
| Backend tests | `TEST_DATABASE_URL=… cargo test` (PowerShell) | lib: `91 passed; 0 failed`; `db_integration`: `4 passed; 0 failed` on PostgreSQL 16.16 (oversell with 40 buyers on stock 10, webhook replay, append-only triggers, cancel) |
| Backend lint | `cargo clippy --all-targets -- -D warnings` | clean |
| Coverage | `cargo llvm-cov --lib --summary-only` | application/*.rs lines between 87.5% (`mod.rs`) and 100%; total 97.8% |
| Rust audit | `cargo audit` | `warning: 1 allowed warning found`, exit 0 |
| Frontend typecheck | `npx tsc --noEmit` | clean |
| Frontend tests | `npm test` | `Test Files 3 passed (3)`, `Tests 41 passed (41)` |
| Frontend build | `npm run build` | 453.9 kB JS (135.5 kB gzip), 16.2 kB CSS (3.8 kB gzip) |
| npm audit | `npm audit` | `found 0 vulnerabilities` |
| E2E | `E2E_BASE_URL=https://localhost:5173 npx playwright test` | `13 passed`, 1 failed: `HTTP is redirected to HTTPS with HSTS` (needs nginx on port 80) |
| Load test | `BASE_URL=http://127.0.0.1:8080 k6 run docs/test/k6/catalog.js` | `requests: 39863`, `p95: 1.6 ms  p99: 4.7 ms  avg: 0.6 ms  max: 132.8 ms`, `failed: 0.00%`; summary in `k6/summary.json` |
| EXPLAIN ANALYZE | `psql -f docs/test/explain.sql` | all 3 queries use indexes, 0.06–3.9 ms; see `explain.md` |
| Secret scan | regex scan for keys, private keys and literal passwords, excluding `node_modules`, `target`, `dist` and `.git` | no matches; no `.env` and no certificates committed |

## Security evidence
- **cargo audit decisions** (in `backend/.cargo/audit.toml`):
  - RUSTSEC-2023-0071 (`rsa`, medium) and RUSTSEC-2026-0459 (`libsqlite3-sys`, medium) are ignored. Both appear in `Cargo.lock` only as optional MySQL/SQLite drivers of `sqlx-macros-core`. `cargo tree -i <crate> --target all` prints nothing for either, so they are never compiled or shipped.
  - RUSTSEC-2026-0543 (`chrono` unmaintained) is informational. No fixed release exists. The service uses chrono only for timestamps.
- **Manual checks:**
  - **SQL injection:** every query uses `sqlx` binds or `QueryBuilder::push_bind`, and `LIKE` input is escaped (`like_patterns_are_escaped`).
  - **XSS:** React escapes all text, and a test renders an `<img onerror>` review as text. The API sends CSP `default-src 'none'`; nginx sends CSP `script-src 'self'`.
  - **IDOR:** `buyer_cannot_read_another_buyers_order` returns 404, and every service checks ownership.
  - **Rate limits:** `login_is_rate_limited_with_retry_after` checks the 429 and the `Retry-After` header.
  - **CSRF:** `session_cookies_are_secure_and_refresh_needs_csrf`.
  - **HTTPS only:**
    - `public_urls_must_be_https`;
    - HSTS on every response;
    - nginx redirects 80 to 443 with a 301;
    - the frontend image never serves plain HTTP content.

## Performance and database evidence
- **k6** (`docs/test/k6/catalog.js`):
  - Load: ramps to 100 VUs, holds them for 60 s. The mix is category list, listing with search/filter/sort, and product detail over 2022 products.
  - Result: **p95 1.6 ms**, p99 4.7 ms, max 132.8 ms, 0% failed, 39 863 requests.
  - Before the BUG-005 fix the same run gave p95 15.1 s.
  - Environment (T-24): a single release backend on 127.0.0.1:8080, native PostgreSQL 16 and Redis 5. nginx and the second replica were not in the path. nginx adds TLS overhead but also spreads the load over 2 replicas.
- **EXPLAIN ANALYZE** (full output in [`explain-output.txt`](explain-output.txt), notes in [`explain.md`](explain.md)):
  - Q1 listing: 3.9 ms with search in a category subtree; 1.4 ms for the default sort.
  - Q2 product detail: 0.06 ms + 0.08 ms.
  - Q3 checkout row lock: 0.12 ms.
  - Every plan uses indexes. The one sequential scan on a large table is the "has stock" check over 6124 variants (1.1 ms); the follow-up index is noted in `explain.md`.

## Decisions and assumptions
Every decision and assumption is in [`../ASSUMPTIONS.md`](../ASSUMPTIONS.md):
- product assumptions A-01..A-23;
- technical decisions T-01..T-23;
- environment notes;
- the model choice for each role.

The ADRs (0001–0005) are in `docs/adr/`.

## Known limitations
1. **nginx/compose layer not run.** The DB, E2E, k6 and EXPLAIN suites ran on native PostgreSQL and Redis (T-24). `docker compose up` itself has not run on this machine, because it needs WSL2 (B-01). That covers nginx TLS, the 2 replicas, the HTTP→HTTPS redirect and the compose health checks.
2. **Single shared DB role.** The application connects as the DB owner. The append-only rules are enforced by triggers rather than by revoking privileges (ADR-0004, Limitations).
3. **No refunds or partial fulfilment.** A late payment after a cancellation is recorded as `REFUND_REQUIRED` for manual handling (A-22).
4. **Fixed filter chips.** The size and color filter chips use a fixed list; there is no facet API (T-20).
5. **Generated product images.** Product images are generated placeholders; no real photographs are used (ASSETS.md).
6. **Phase 2 not started.** The notification queue and seller analytics will only begin after every Phase 1 gate, including the Docker suites, passes.
