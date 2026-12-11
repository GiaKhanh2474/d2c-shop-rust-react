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

## Open
No bugs are known to be open. The suites that need Docker (DB integration, E2E, k6, EXPLAIN) have not run yet (BLOCKERS B-01), so bugs that only they would reveal are still unknown.
