# Final report: Phase 1, loop iteration 1

Date: 2026-12-11. Prepared by role 1 (review) from the role 5 (testing) results.

## How to run
```sh
sh infra/init-env.sh      # once: creates .env with random secrets
docker compose up --build # then open https://localhost
```

## Exit criteria status
| Criterion | Result | Status |
|---|---|---|
| All P0/P1 tests pass | 91 backend unit + HTTP tests pass; 41 frontend tests pass. 4 DB integration tests and 13 E2E tests are written and compile, but have **not run** (B-01). | **Partially verified** |
| Backend service-layer coverage ≥ 70% | `src/application`: **97.8%** lines (1276/1305), 94% regions. Whole crate: 68.3% lines; most of the gap is the PostgreSQL/Redis adapters, which only the Docker suites exercise. | **Met** |
| No high/critical vulnerabilities | `npm audit`: 0 vulnerabilities. `cargo audit`: 0 high/critical; 2 medium advisories in crates that are never compiled (see Security). | **Met** |
| k6 p95 < 200 ms at 100 VUs | Script ready (`docs/test/k6/catalog.js`, validated with `k6 inspect`). **Not run** (B-01). | **Not verified** |

The loop cannot be declared complete until the Docker-dependent suites have run. That needs WSL2, which only the machine owner can install (BLOCKERS B-01). Everything that does not depend on Docker passes. Iteration 1 found 4 bugs and fixed all of them (`bugs.md`).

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
| Backend tests | `cargo test` (PowerShell) | `test result: ok. 91 passed; 0 failed` (lib). The integration binary reports 4 passed, because each test skips when `TEST_DATABASE_URL` is unset. |
| Backend lint | `cargo clippy --all-targets -- -D warnings` | clean |
| Coverage | `cargo llvm-cov --lib --summary-only` | application/*.rs lines between 87.5% (`mod.rs`) and 100%; total 97.8% |
| Rust audit | `cargo audit` | `warning: 1 allowed warning found`, exit 0 |
| Frontend typecheck | `npx tsc --noEmit` | clean |
| Frontend tests | `npm test` | `Test Files 3 passed (3)`, `Tests 41 passed (41)` |
| Frontend build | `npm run build` | 453.9 kB JS (135.5 kB gzip), 16.2 kB CSS (3.8 kB gzip) |
| npm audit | `npm audit` | `found 0 vulnerabilities` |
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
- **k6:** `k6 run docs/test/k6/catalog.js` uses a ramping-vus scenario: up to 100 VUs, held for 60 s. The thresholds are p95 < 200 ms, failures < 1% and checks > 99%. The run writes `docs/test/k6/summary.json`. **Pending B-01.**
- **EXPLAIN ANALYZE:** the plans are not captured yet (pending B-01).
  - The queries and the indexes they are designed to use are listed in [`explain.md`](explain.md); the SQL is in [`explain.sql`](explain.sql).
  - The index coverage review is done: every foreign key and every filter or sort column has an index.

## Decisions and assumptions
Every decision and assumption is in [`../ASSUMPTIONS.md`](../ASSUMPTIONS.md):
- product assumptions A-01..A-23;
- technical decisions T-01..T-23;
- environment notes;
- the model choice for each role.

The ADRs (0001–0005) are in `docs/adr/`.

## Known limitations
1. **Docker suites not run.** DB integration, E2E, k6 and EXPLAIN are blocked by the missing WSL2 on the build machine (B-01). That machine also cannot host a public deployment until Docker runs.
2. **Single shared DB role.** The application connects as the DB owner. The append-only rules are enforced by triggers rather than by revoking privileges (ADR-0004, Limitations).
3. **No refunds or partial fulfilment.** A late payment after a cancellation is recorded as `REFUND_REQUIRED` for manual handling (A-22).
4. **Fixed filter chips.** The size and color filter chips use a fixed list; there is no facet API (T-20).
5. **Generated product images.** Product images are generated placeholders; no real photographs are used (ASSETS.md).
6. **Phase 2 not started.** The notification queue and seller analytics will only begin after every Phase 1 gate, including the Docker suites, passes.
