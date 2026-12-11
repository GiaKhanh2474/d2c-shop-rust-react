# ADR-0004: Idempotency keys and the append-only financial ledger

Status: Accepted (2026-12-11)

## Context
Order and payment POSTs must accept `Idempotency-Key`, and duplicates must return the original result (NFR-011). Payment and order events must be immutable (NFR-012).

## Decision
**Idempotency**
- Table `idempotency_keys(user_id, key, method, path, request_hash, state, response_status, response_body, created_at, expires_at)`, primary key `(user_id, key)`. `request_hash` is SHA-256 over method, path and the raw body.
- Flow (`interface/idempotency.rs`) for `POST /orders`, `POST /orders/{id}/payments`, `POST /orders/{id}/cancel`, `POST /orders/{id}/status`:
  1. `INSERT ... ON CONFLICT DO UPDATE ... WHERE expires_at <= now()` with state `IN_PROGRESS` (an expired key is reclaimed).
  2. Conflict + `COMPLETED` + same request hash → replay the stored response with header `Idempotent-Replayed: true`.
  3. Conflict + different hash → 422 `IDEMPOTENCY_KEY_REUSED`. Conflict + `IN_PROGRESS` → 409 `REQUEST_IN_PROGRESS`.
  4. After a successful handler run, store the response. **Any error** (4xx or 5xx) releases the key, so a client can fix the request or retry with the same key. Business errors are therefore not replayed; this is deliberate because they usually depend on state that can change (stock, order status).
- The header is required on `POST /orders` (400 if missing) and optional on the others. Keys expire after 24h and are purged by a periodic job.

**Append-only ledger**
- Tables `order_events`, `payment_events`, `inventory_movements`, `audit_logs` (plus `order_items` and `payments`) have a `BEFORE UPDATE OR DELETE` trigger that raises SQLSTATE 23001 (`restrict_violation`). Verified by `backend/tests/db_integration.rs::financial_tables_are_append_only`.
- `orders.status` is a projection, written only together with an `order_events` insert in the same transaction. `orders` monetary columns (`subtotal_vnd`, `discount_vnd`, `shipping_fee_vnd`, `total_vnd`) are protected by a trigger that rejects changes after insert.
- All money is `BIGINT` VND with `CHECK (x >= 0)`.

## Limitations
- The application connects with the database owner role, which could drop the triggers. A production hardening step is a separate least-privilege role granted only `SELECT, INSERT` on the ledger tables (not done in Phase 1; listed in the final report).

## Consequences
The order history can be rebuilt from events, and corrections are new events (e.g. `REFUND_REQUIRED`), never edits.
