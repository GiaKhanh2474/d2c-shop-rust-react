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

## Results
Not captured yet. PostgreSQL runs only inside Docker on this machine, and Docker cannot start without WSL2 (BLOCKERS B-01). Once the command above has run, paste the output of `explain-output.txt` here and check that:
- Q1 uses a Bitmap Index Scan on `idx_products_search` when `q` is set, or an Index Scan on the partial sort index when it is not. A Seq Scan on `products` is acceptable only if the table holds fewer than about 1000 rows.
- Q2 does an Index Scan on `products_slug_key` and `idx_variants_product`.
- Q3 uses `cart_items_user_id_variant_id_key` and the `LockRows` node, and completes in under 1 ms.
