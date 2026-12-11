# Bug list

Severity scale:
- **S1 critical**: data loss, money or security.
- **S2 major**: a core flow is broken.
- **S3 minor**: a workaround exists.
- **S4 cosmetic.**

| ID | Severity | Area | Found by | Description | Owner | Status |
|---|---|---|---|---|---|---|
| BUG-001 | S2 | Frontend auth (`src/api/client.ts`) | Vitest (`pages.test.tsx` order-dependent failures) | `refreshSession()` stored a resolved promise forever when no CSRF cookie existed. The async body finished synchronously, so its `finally` cleared the shared promise *before* it was assigned. After visiting as a guest and then logging in, expired access tokens were never refreshed and the user got logged out after 15 minutes. | role 3 | Fixed: the promise is cleared by an external `.finally`. Regression test `can refresh after an earlier attempt without a cookie`. |
| BUG-002 | S3 | Frontend orders (`OrderPages.tsx`) | Review against `application/orders.rs` | The UI offered "Huỷ đơn" to sellers, and to buyers on PAID orders. The server forbids both, so the action failed with 403/409. | role 3 | Fixed: the UI mirrors the server. Buyers cancel PENDING only; admins cancel PENDING or PAID; sellers cannot cancel. |
| BUG-003 | S3 | Frontend seller form (`SellerPages.tsx`) | Review against `domain/catalog.rs` | Client validation did not match the server rules: name minimum was 1 instead of 2, description maximum 5000 instead of 10000, color maximum 40 instead of 30, price minimum 1 instead of 0, and image alt was optional instead of required. Duplicate size+color pairs and SKUs that differ only by case were not detected. | role 3 | Fixed, together with `validateImageUrl`, which now rejects `//host`, whitespace and `"<>`. |
| BUG-004 | S4 | Frontend catalog filters | Review against the seed data | The color chips listed values that no product has ("Đỏ", "Xanh"), so those filters always returned an empty result. | role 3 | Fixed: the chips now use the colors present in the seed data (T-20). |
| BUG-005 | S2 | Backend Redis wiring (`src/main.rs`) | k6 (iteration 2): p95 15.1 s, 593 requests in the whole run | The order-expiry worker shared the single multiplexed Redis `ConnectionManager` with the cache and the rate limiter. Its `XREADGROUP BLOCK 5000` held the connection, so every catalog read and login waited up to 5 s behind it. This bug also affects the Docker deployment. | role 4 | Fixed: the worker opens its own connection. Re-run: p95 1.6 ms, 39 863 requests, 0% failed. |
| BUG-006 | S4 | E2E tests (`e2e/journeys.spec.ts`) | Playwright (iteration 2) | The buyer journey picked variant options before the product page had rendered, and clicking an already selected chip toggles it off. The seller journey's `getByLabel('Danh mục')` also matched the category nav. | role 5 | Fixed: the test waits for the option groups and fills only groups without a selection; the seller test selects the combobox by role. |

## Open
No bugs are known to be open. Iteration 2 ran the DB integration, E2E, k6 and EXPLAIN suites against native PostgreSQL 16 and Redis (ASSUMPTIONS T-24). Only the checks that need nginx or docker compose have not run yet (BLOCKERS B-01).
