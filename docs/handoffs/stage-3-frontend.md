# Handoff: Stage 3 (Frontend) → Stage 5 (Testing)

Date: 2026-12-11. Owner: role 3 (frontend). Reviewer: role 1.

## Done
- **Stack.** React 19, TypeScript 7 (strict, `noUncheckedIndexedAccess`), Vite 8, React Router 8, TanStack Query 5. `npm audit`: 0 vulnerabilities.
- **Design tokens.** `src/styles/tokens.css` implements `docs/ux/design-system.md` (colors, type scale, spacing, radius, shadows). `src/styles/app.css` implements the components and the breakpoints (≥1200: 5 columns, 992–1199: 4, 768–991: 3, <768: 2), desktop-first.
- **API client.** `src/api/` consumes `docs/api/openapi.yaml`.
  - Typed models, one function per operation.
  - Same-origin HTTPS only.
  - Access token kept in memory.
  - One refresh on a 401, with the CSRF double-submit header.
  - The error envelope is parsed into `ApiError` (code, request id, Retry-After).
  - `Idempotency-Key` is sent on order, cancel, status and payment POSTs.
- **i18n.** `src/i18n/` holds a typed dictionary: Vietnamese is the default, and other locales can override any key (T-11). Every error code maps to a Vietnamese message.
- **Screens.** Every route in `docs/ux/sitemap-and-flows.md`:
  - **Storefront:** home, search, category, product.
  - **Auth:** login, register.
  - **Buyer:** cart, checkout, the fake gateway screen, account, orders and order detail, address book.
  - **Seller:** product list, product editor, orders.
  - **Admin:** dashboard, orders, products, users, coupons, categories, audit log.
  - **Errors:** 404 and 403.
  - Every data screen has loading (skeleton), error (message, retry, request id) and empty states.
- **Validation mirrors the server.** `src/lib/validation.ts` and the form validators mirror the rules in `backend/src/domain/*.rs`:
  - email, password 8–128, Vietnamese phone, coupon format;
  - product name 2–200 and description ≤ 10000;
  - SKU 1–64, unique case-insensitively; size ≤ 20 and color ≤ 30; size+color combination unique;
  - price 0–1e9 and stock 0–1e6; 1–100 variants;
  - ≤ 10 images, each with an https or site-relative URL and an alt text of 1–200 characters;
  - coupon value rules, and `ends_at` after `starts_at`.
- **Security.**
  - No `dangerouslySetInnerHTML`; all text is escaped by React. A test renders an `<img onerror>` review.
  - Safe post-login redirect (`safeNext`).
  - The payment redirect accepts only https or same-origin URLs.
  - Route guards for UX only; the server enforces RBAC.
- **Accessibility.** Skip link, labelled fields with `aria-describedby` errors, focus-trapped modals with Escape to close, `aria-pressed` chips, `role="alert"` errors, and visible focus rings. Animations are disabled under reduced motion.
- **Assets.**
  - Original placeholder SVGs and the favicon come from `scripts/gen-placeholders.mjs` (T-21, ASSETS.md).
- **Container.**
  - `frontend/Dockerfile` builds the app and serves it from nginx 1.27.
  - An entrypoint generates a self-signed certificate when none is mounted (T-22).
- **Assumptions** T-17..T-22 added.

## Evidence
| Check | Command | Result |
|---|---|---|
| Typecheck | `npx tsc --noEmit -p tsconfig.json` | clean |
| Unit/component tests | `npm test` | 3 files, 41 tests passed |
| Production build | `npm run build` | 135 kB JS gzip, 3.8 kB CSS gzip |
| Dependency audit | `npm audit` | 0 vulnerabilities |
| E2E list | `npx playwright test --list` | 13 tests in 2 files |

## Bug found and fixed during this stage
- `refreshSession()` could keep a resolved promise forever when there was no CSRF cookie. The async body finished synchronously, so its `finally` ran before the shared promise was stored. After that, a guest who logged in could never refresh an expired token. Fixed in `src/api/client.ts`, with a regression test added.

## Not done / blocked
- E2E (Playwright) has not been run. It needs the full HTTPS stack (`docker compose up --build`), and Docker cannot start without WSL2 (BLOCKERS B-01). Signed-in journeys also need `E2E_DEMO_PASSWORD` and `E2E_ADMIN_PASSWORD`, taken from `.env`.
- Visual check in a real browser against the live API was not done, for the same reason.

## Risks
- The size and color filter chips are a fixed list (T-20).
- The order list for sellers shows whole orders that contain their items, as returned by the server.

## Next
Stage 5:
- Write the test plan mapped to FR/NFR IDs.
- Run `cargo audit`, coverage with `cargo llvm-cov` (service layer ≥ 70%), and `npm audit`.
- Write the k6 script `docs/test/k6/catalog.js` and the EXPLAIN ANALYZE plan.
- Write the bug list.
- Run E2E, k6, DB tests and EXPLAIN as soon as Docker is available.
