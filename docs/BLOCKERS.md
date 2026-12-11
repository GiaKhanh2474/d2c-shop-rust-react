# Blockers

## B-01: Docker cannot run on the development machine (open, mostly mitigated)

- **Found:** 2026-12-11, Stage 4.
- **What:** Docker Desktop 29.10 is installed, but its engine cannot start because Windows Subsystem for Linux 2 (WSL2) is not installed (`wsl -l -v` prints only the usage text, and `docker version` cannot reach `//./pipe/docker_engine`).
- **Why it is a hard blocker for an automated agent:** installing WSL2 needs administrator rights and a Windows restart, which must not be done without the machine owner.
- **What it blocks:** running PostgreSQL and Redis, so it also blocks:
  - the database integration tests in `backend/tests/db_integration.rs` (oversell, webhook replay, append-only triggers, cancel). They compile and skip cleanly without `TEST_DATABASE_URL`;
  - `docker compose up`, the E2E tests (Playwright), the k6 load test, and EXPLAIN ANALYZE evidence.
- **Not blocked:** all code, the unit tests and HTTP-level tests (in-memory adapters), clippy, `cargo audit`, coverage (`cargo llvm-cov`), all frontend checks (typecheck, 41 Vitest tests, build, `npm audit`).
- **Also blocked:** the public HTTPS deployment the owner asked for. The backend needs a Docker host (PostgreSQL + Redis + 2 replicas); a static-only host such as Vercel can serve the SPA but not the API.
- **Mitigation (2026-12-11, ASSUMPTIONS T-24):** native PostgreSQL 16 and Redis now run the DB integration tests (4/4 pass), E2E (12/13 pass), k6 (p95 1.6 ms) and EXPLAIN ANALYZE. Still blocked: `docker compose up`, nginx TLS with 2 replicas, the E2E check of the HTTP→HTTPS redirect, compose health checks, and the public deployment.
- **How to unblock (owner, one time):**
  1. Open PowerShell **as Administrator** and run `wsl --install --no-distribution`.
  2. Restart Windows.
  3. Start Docker Desktop and wait until it reports "Engine running".
  4. From the repository root: `sh infra/init-env.sh`, then `docker compose up --build`, then open https://localhost.
