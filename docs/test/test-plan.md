# Test plan and results (Stage 5)

Date: 2026-12-11. Owner: role 5 (testing). Iteration 1.

## Levels and tools
| Level | Tool | Location | Needs Docker |
|---|---|---|---|
| Backend unit (domain, application services with in-memory fakes) | `cargo test --lib` | `backend/src/**/mod tests` | no |
| Backend HTTP (real router, fakes for DB/Redis) | `cargo test --lib interface::tests` | `backend/src/interface/tests.rs` | no |
| Backend DB integration (real PostgreSQL, concurrency) | `TEST_DATABASE_URL=... cargo test --test db_integration` | `backend/tests/db_integration.rs` | **yes** |
| Frontend unit/component | Vitest + Testing Library | `frontend/src/**/*.test.ts(x)` | no |
| E2E | Playwright | `frontend/e2e/*.spec.ts` | **yes** |
| Load | k6 | `docs/test/k6/catalog.js` | **yes** |
| Query plans | psql EXPLAIN ANALYZE | `docs/test/explain.sql` | **yes** |
| Dependency audit | `cargo audit`, `npm audit` | — | no |

Priorities:
- **P0**: security, money, stock and order integrity.
- **P1**: core buyer, seller and admin flows.
- **P2**: UX details.

Status values:
- **Pass**: executed and green.
- **Ready**: written but not executed because of BLOCKERS B-01 (no Docker). Since 2026-12-11 the DB, E2E, k6 and EXPLAIN suites run against native PostgreSQL 16 and Redis (T-24); only the nginx/compose checks remain Ready.

## Traceability matrix

### Functional requirements
| ID | P | Tests | Status |
|---|---|---|---|
| FR-001 | P1 | auth `register_creates_buyer_and_tokens`, `register_rejects_duplicates_and_bad_input`; domain `email_is_normalized_and_validated`, `password_length_rules`; FE `validation mirrors server rules` | Pass |
| FR-002 | P0 | auth `login_checks_password_and_status`; security `jwt_round_trip_and_rejections`; FE `shows a generic message on wrong credentials` | Pass |
| FR-003 | P0 | auth `refresh_rotates_and_detects_reuse`; HTTP `session_cookies_are_secure_and_refresh_needs_csrf`; FE `refreshes once on 401 and retries with the new token` | Pass |
| FR-004 | P1 | auth `logout_revokes_family` | Pass |
| FR-005 | P0 | auth `login_checks_password_and_status`, `refresh_rejects_disabled_users_and_expired_tokens` | Pass |
| FR-006 | P0 | HTTP `rbac_is_enforced_per_endpoint`, `buyer_cannot_read_another_buyers_order`, `authentication_is_required_and_verified`; app `visibility_by_role`, `crud_is_scoped_to_owner`, `sellers_can_only_touch_their_own_products`; FE `shows 403 when a buyer opens the admin area`, `redirects guests from protected pages to login` | Pass |
| FR-010 | P1 | admin `everything_requires_admin` | Pass |
| FR-011 | P1 | admin `create_and_disable_user_is_audited_and_revokes_tokens` | Pass |
| FR-012 | P0 | admin `create_and_disable_user_is_audited_and_revokes_tokens` | Pass |
| FR-013 | P1 | admin `cannot_change_self_and_role_changes_are_audited` | Pass |
| FR-014 | P0 | admin tests above + `coupons_are_validated_and_audited`; domain `audit_entry_builder` | Pass |
| FR-015 | P1 | admin `everything_requires_admin`; E2E `dashboard, users and audit log` | Pass (unit, E2E) |
| FR-020 | P1 | catalog `categories_are_cached_and_admin_only_to_create` | Pass |
| FR-021 | P1 | catalog `create_product_generates_unique_slug`, `product_detail_hides_non_active_products`; domain `normalize_trims_and_computes_ranges` | Pass |
| FR-022 | P0 | domain `normalize_rejects_bad_input`; FE seller validation (`validateDraft`) | Pass |
| FR-023 | P0 | catalog `sellers_can_only_touch_their_own_products`, `seller_listing_scopes_to_owner`; E2E `create a product and find it in the list`, `admin adds a product from the UI and it appears in the store` | Pass (unit, E2E) |
| FR-024 | P1 | domain `vietnamese_folding_and_slugs`; E2E `search, sort and open a product` | Pass (unit, E2E) |
| FR-025 | P1 | domain `product_query_validation`; FE `passes filters to the API from the URL` | Pass |
| FR-026 | P1 | domain `page_request_defaults_and_bounds` | Pass |
| FR-027 | P1 | catalog `product_detail_hides_non_active_products`; FE `disables unavailable variants and asks guests to log in` | Pass |
| FR-030 | P1 | cart `add_merges_quantities_within_stock`, `update_and_remove_items` | Pass |
| FR-031 | P0 | cart `add_merges_quantities_within_stock`, `rejects_unsellable_variants_bad_quantities_and_non_buyers`; FE `lists cart lines with the server-computed subtotal` | Pass |
| FR-032 | P1 | addresses `crud_is_scoped_to_owner`, `enforces_limit_and_validation`; domain `address_validation` | Pass |
| FR-033 | P0 | domain `shipping_fee_rules`, `price_order_applies_discount_before_free_shipping_threshold` | Pass |
| FR-034 | P0 | domain `percent_coupon_is_capped`, `fixed_coupon_never_exceeds_subtotal`, `coupon_validity_rules`, `coupon_code_normalization`; checkout `quote_applies_coupons`; FE `rejects a malformed coupon on the client` | Pass |
| FR-035 | P0 | checkout `place_order_schedules_expiry`, `queue_failure_does_not_fail_checkout`; HTTP `placing_an_order_is_idempotent`; DB `concurrent_checkout_never_oversells`; E2E buyer journey | Pass (unit/HTTP, DB, E2E) |
| FR-040 | P0 | domain `state_machine_allows_only_spec_transitions`; orders `fulfilment_transitions`; DB `cancel_restores_stock_and_rejects_invalid_transitions` | Pass (unit, DB) |
| FR-041 | P0 | orders `buyer_can_cancel_only_own_pending_orders`; DB `cancel_restores_stock_and_rejects_invalid_transitions` | Pass (unit, DB) |
| FR-042 | P0 | orders `expiry_only_affects_pending_orders`, `sweeper_expires_listed_orders_and_dashboard_is_admin_only`; checkout `place_order_schedules_expiry` | Pass |
| FR-043 | P0 | orders `visibility_by_role`; HTTP `buyer_cannot_read_another_buyers_order` | Pass |
| FR-044 | P1 | orders `fulfilment_transitions` | Pass |
| FR-045 | P0 | DB `financial_tables_are_append_only`; orders `fulfilment_transitions` | Pass (unit, DB) |
| FR-050 | P1 | payment `checkout_url_points_to_frontend`, stripe `parses_checkout_completed`, vnpay `checkout_url_is_signed` | Pass |
| FR-051 | P1 | payments `start_requires_own_pending_order`; FE `places an order once ... goes to payment` | Pass |
| FR-052 | P0 | payments `webhook_signature_is_checked_before_anything_else`; HTTP `webhook_with_bad_signature_is_rejected`; `hmac_sha256_known_vector`, `hmac_sha512_round_trip`, stripe `signature_rules`, vnpay `ipn_verification`, fake `simulated_webhook_verifies_and_tampering_fails` | Pass |
| FR-053 | P0 | payments `webhook_is_applied_once`, `fake_completion_round_trip`; DB `webhook_replays_are_idempotent` | Pass (unit, DB) |
| FR-054 | P0 | DB `financial_tables_are_append_only`, `webhook_replays_are_idempotent` | Pass |
| FR-060 | P0 | DB `concurrent_checkout_never_oversells` (40 buyers, stock 10); migration CHECK `stock >= 0` | Pass |
| FR-061 | P0 | DB `concurrent_checkout_never_oversells` | Pass |
| FR-062 | P1 | catalog `sellers_can_only_touch_their_own_products` (inventory movements recorded by the repository) | Pass (unit, DB) |
| FR-070 | P0 | reviews `only_buyers_with_delivered_orders_can_review_once` | Pass |
| FR-071 | P0 | domain `review_input_rules`; FE `renders review content as text (XSS-safe)` | Pass |
| FR-072 | P1 | reviews `only_buyers_with_delivered_orders_can_review_once` | Pass |
| FR-080 | P1 | orders `sweeper_expires_listed_orders_and_dashboard_is_admin_only`; E2E admin journey | Pass (unit, E2E) |
| FR-081 | P1 | E2E admin/seller journeys; FE route guards | Pass |

### Non-functional requirements
| ID | P | Evidence | Status |
|---|---|---|---|
| NFR-001 | P0 | security `argon2id_hash_and_verify` (Argon2id, m=19456, t=2, p=1) | Pass |
| NFR-002 | P0 | Code review: only `sqlx::query*` with binds and `QueryBuilder::push_bind`; `like_patterns_are_escaped`; `grep format!(` in db layer only builds fixed column lists | Pass |
| NFR-003 | P0 | FE `renders review content as text (XSS-safe)`; no `dangerouslySetInnerHTML` (grep); CSP in nginx + API `default-src 'none'` | Pass |
| NFR-004 | P0 | HTTP `session_cookies_are_secure_and_refresh_needs_csrf`; `csrf_requires_matching_cookie_and_header`, `csrf_tokens_are_random`; FE refresh test | Pass |
| NFR-005 | P0 | HTTP `login_is_rate_limited_with_retry_after`; FE `reports Retry-After on rate limiting` | Pass (logic, Redis: E2E hit the limiter) |
| NFR-006 | P0 | `.env.example` has empty secrets; `infra/init-env.sh` generates them; secret grep clean (see report) | Pass |
| NFR-007 | P0 | config `public_urls_must_be_https`; HTTP `health_and_https_only_headers`; E2E `HTTP is redirected to HTTPS with HSTS` | Pass (unit) / Ready (E2E) |
| NFR-008 | P0 | same as FR-006 | Pass |
| NFR-009 | P0 | migrations constraints; DB integration tests | Pass |
| NFR-010 | P1 | HTTP `health_and_https_only_headers`; compose health checks on every service | Pass (unit) / Ready (compose) |
| NFR-011 | P0 | HTTP `placing_an_order_is_idempotent`; idempotency `key_rules`, `fingerprint_depends_on_every_part`; FE `sends the Idempotency-Key header`, `places an order once` | Pass |
| NFR-012 | P0 | DB `financial_tables_are_append_only` (triggers raise 23001) | Pass |
| NFR-013 | P0 | domain `totals_are_integer_sums`; all money `i64`/`BIGINT`; FE `formatVnd` integer only | Pass |
| NFR-014 | P0 | DB `concurrent_checkout_never_oversells`, `cancel_restores_stock_and_rejects_invalid_transitions` | Pass |
| NFR-015 | P0 | k6 `docs/test/k6/catalog.js` (100 VUs, threshold p95 < 200 ms) | Pass: p95 1.6 ms, 39 863 requests, 0% failed (`report.md`) |
| NFR-016 | P1 | catalog `search_is_cached_until_catalog_changes`, `invalid_query_is_rejected_before_cache` | Pass |
| NFR-017 | P1 | index review of `0001_init.sql` (every FK + filter/sort column); `docs/test/explain.sql` | Pass (review, EXPLAIN: `explain.md`) |
| NFR-018 | P1 | HTTP `unknown_routes_and_bad_json_use_the_envelope`, `oversized_bodies_are_rejected`; `status_mapping`, `every_variant_has_a_code`; FE `parses the error envelope` | Pass |
| NFR-019 | P1 | JSON tracing with request id (`main.rs`, `envelope` middleware); no log statement includes a request body, password, token or secret (all `tracing::*!` calls reviewed) | Pass (review) |
| NFR-020 | P2 | Contrast table in `docs/ux/design-system.md`; labelled controls, focus trap, skip link (FE) | Pass (review) |
| NFR-021 | P0 | `cargo llvm-cov --lib`: service layer `src/application` 97.8% lines (1276/1305), whole crate 68.3% | Pass |
| NFR-022 | P0 | `npm audit`: 0; `cargo audit`: 0 high/critical (2 medium in never-compiled lockfile-only crates, reviewed in `backend/.cargo/audit.toml`) | Pass |

## Entry / exit criteria
- **Entry:** Stage 3 and Stage 4 handoffs are accepted, and every test suite compiles.
- **Exit (loop end):**
  - all P0 and P1 tests pass;
  - service-layer coverage is at least 70%;
  - no high or critical vulnerabilities;
  - k6 p95 is under 200 ms at 100 VUs.

  The two items still marked **Ready** (NFR-007 HTTP→HTTPS redirect, NFR-010 compose health checks) need nginx and docker compose and run once Docker is available (B-01).
