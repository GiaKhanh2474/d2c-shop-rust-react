# Query plans (NFR-017)

## The 3 most important queries
| # | Query | Endpoint | Index the plan is designed to use |
|---|---|---|---|
| Q1 | Catalog listing: search, filters, sort, page | `GET /api/v1/products` | `idx_products_search` (GIN on `search_vector`) for `q`; `idx_products_active_category_newest`, `idx_products_active_sold`, `idx_products_active_price` and `idx_products_active_rating` (partial on `status = 'ACTIVE'`) for sort and category; `idx_categories_parent` for the recursive subtree; `idx_variants_size` and `idx_variants_color` for the `EXISTS` filters |
| Q2 | Product detail by slug, plus its variants and images | `GET /api/v1/products/{slug}` | `products_slug_key` (unique); `idx_variants_product`; `idx_product_images_product` |
| Q3 | Checkout lock of the cart's variants (`FOR UPDATE OF v`, ordered by id) | `POST /api/v1/orders` | `cart_items_user_id_variant_id_key` (UNIQUE `(user_id, variant_id)`); `product_variants_pkey`; `products_pkey` |

The SQL is in [`explain.sql`](explain.sql). It mirrors `backend/src/infrastructure/db/catalog.rs` and `orders.rs`, with the bind values inlined.

## Index coverage review (done)
Every foreign key and every filter or sort column in `backend/migrations/0001_init.sql` has an index. For example:
- `products(seller_id)`, `products(category_id)`;
- `product_variants(product_id)`;
- `order_items(order_id | variant_id | product_id | seller_id)`;
- `orders(buyer_id | status | coupon_id | expires_at)`;
- `order_events(order_id | actor_id)`;
- `payments(order_id)`;
- `payment_events(payment_id | order_id)`;
- `inventory_movements(variant_id | order_id | actor_id)`;
- `reviews(product_id | user_id)`;
- `audit_logs(created_at | actor_id | action)`;
- `refresh_tokens(user_id | family_id | expires_at)`;
- `addresses(user_id)`;
- `cart_items(variant_id)`; the `user_id` lookup is covered by the UNIQUE `(user_id, variant_id)` index.

## How to capture the plans
```sh
docker compose up -d --build        # seeds 22 demo + 2000 bulk products
docker compose exec -T postgres psql -U app -d app -f - < docs/test/explain.sql > docs/test/explain-output.txt
```
Without Docker, run the same file with `psql -f docs/test/explain.sql` against any PostgreSQL 16 seeded by the backend.

## Results (captured 2026-12-11)
Environment: native PostgreSQL 16.16 on Windows, seeded by the backend with 2022 products and 6124 variants. The full output is in [`explain-output.txt`](explain-output.txt).

| # | Plan | Execution time |
|---|---|---|
| Q1a | Listing with `q=ao` in category `ao-thun-nam`, sort `best_selling`: Index Scan on `idx_products_active_sold` with the text-search filter; recursive category subtree via `categories_slug_key` | 3.9 ms |
| Q1b | Listing, default sort `newest`: Index Scan on `idx_products_active_newest`, no sort node | 1.4 ms |
| Q2 | Detail: Index Scan on `products_slug_key` + `categories_pkey`; variants via Bitmap Index Scan on `idx_variants_product` | 0.06 ms + 0.08 ms |
| Q3 | Checkout lock: `LockRows` over `cart_items_user_id_variant_id_key` → `product_variants_pkey` → `products_pkey`, ordered by variant id | 0.12 ms |

Notes:
- **Q1a does not use `idx_products_search`.** The query `ao` matches 27% of products (552 of 2022). For a term that common, the planner correctly prefers walking the sort index and filtering, which avoids a separate sort step. The GIN index is there for rarer terms; that plan was not captured in this run.
- **The "has stock" subplan scans `product_variants` sequentially.** It reads 6124 rows in 1.1 ms. At this size that is cheaper than an index scan. If the catalog grows 10× or more, a partial index on `product_variants(product_id) WHERE is_active AND stock > 0` should be added.
- **No other sequential scans.** The only other sequential scan is on `categories` (16 rows).
