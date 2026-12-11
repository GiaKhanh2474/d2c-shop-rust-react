# ADR-0002: Inventory and order-status concurrency control

Status: Accepted (2026-12-11)

## Context
Overselling under concurrent checkout is forbidden (FR-060, FR-061). Order state transitions must not race (for example webhook PAID vs. expiry CANCELLED).

## Decision
- **Pessimistic row locks.** Checkout runs in one `READ COMMITTED` transaction:
  1. `SELECT ... FROM product_variants WHERE id = ANY($1) ORDER BY id FOR UPDATE` (ordered by id to avoid deadlocks between overlapping carts).
  2. Validate each `stock >= qty`; on failure roll back and return 409 `OUT_OF_STOCK` with the failing variant ids.
  3. `UPDATE product_variants SET stock = stock - qty`, insert `inventory_movements`, `orders`, `order_items`, `order_events`, delete cart items.
- **Defence in depth:** `CHECK (stock >= 0)` on `product_variants`.
- **Order transitions:** `SELECT status FROM orders WHERE id = $1 FOR UPDATE`, validate with the domain state machine, update `orders.status` and insert an `order_events` row in the same transaction.
- Payment confirmation is idempotent: if the order is already PAID by the same gateway reference, return success without new writes. A unique index on `payment_events(provider, provider_event_id)` blocks duplicate webhook rows.

## Alternatives considered
- Optimistic versioning (`version` column + retry): fewer lock waits but retries under a hot "last item" spike; rejected for inventory, kept as an option for product edits.
- Redis-based reservations: extra consistency problem between two stores; rejected.

## Consequences
Hot variants serialize checkouts, which is acceptable at MVP traffic. A concurrency integration test fires 20 parallel checkouts against stock 1 and asserts exactly one success.
