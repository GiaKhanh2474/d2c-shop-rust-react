-- EXPLAIN ANALYZE for the 3 most important queries (NFR-017).
-- Run against the seeded database while the stack is up:
--   docker compose exec -T postgres psql -U app -d app -f - < docs/test/explain.sql > docs/test/explain-output.txt
-- The statements mirror backend/src/infrastructure/db/{catalog,orders}.rs with the bind parameters inlined.

\pset pager off

-- Q1. Catalog listing: full-text search + category subtree + sort + page (GET /products).
EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT)
SELECT p.id, p.slug, p.name, p.thumbnail_url, p.min_price_vnd, p.max_price_vnd,
       p.rating_avg::float8 AS rating_avg, p.rating_count, p.sold_count,
       EXISTS (SELECT 1 FROM product_variants iv WHERE iv.product_id = p.id AND iv.is_active AND iv.stock > 0) AS in_stock,
       COUNT(*) OVER () AS total
FROM products p
WHERE p.status = 'ACTIVE'
  AND p.search_vector @@ plainto_tsquery('simple', f_unaccent('áo'))
  AND p.category_id IN (
    WITH RECURSIVE sub AS (
      SELECT id FROM categories WHERE slug = 'ao-thun-nam'
      UNION ALL SELECT ch.id FROM categories ch JOIN sub ON ch.parent_id = sub.id)
    SELECT id FROM sub)
ORDER BY p.sold_count DESC, p.id DESC
LIMIT 20 OFFSET 0;

-- Q1b. Unfiltered listing, newest first (home page / default sort).
EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT)
SELECT p.id, p.slug, p.name, p.min_price_vnd, COUNT(*) OVER () AS total
FROM products p
WHERE p.status = 'ACTIVE'
ORDER BY p.created_at DESC, p.id DESC
LIMIT 20 OFFSET 0;

-- Q2. Product detail by slug, then its variants (GET /products/{slug}).
EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT)
SELECT p.*, c.name AS category_name, c.slug AS category_slug
FROM products p JOIN categories c ON c.id = p.category_id
WHERE p.slug = 'mau-1234';

EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT)
SELECT v.* FROM product_variants v
WHERE v.product_id = (SELECT id FROM products WHERE slug = 'mau-1234') AND v.is_active
ORDER BY v.price_vnd, v.id;

-- Q3. Checkout: lock the buyer's cart variants in id order (POST /orders, inside a transaction).
BEGIN;
EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT)
SELECT v.id AS variant_id, p.id AS product_id, p.seller_id, p.name AS product_name, v.sku, v.size, v.color,
       v.price_vnd, v.stock, (v.is_active AND p.status = 'ACTIVE') AS sellable, ci.quantity
FROM cart_items ci
JOIN product_variants v ON v.id = ci.variant_id
JOIN products p ON p.id = v.product_id
WHERE ci.user_id = (SELECT id FROM users WHERE email = 'buyer@example.com')
ORDER BY v.id
FOR UPDATE OF v;
ROLLBACK;
