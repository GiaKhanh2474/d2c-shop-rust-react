-- Phase 1 schema. Money is BIGINT VND. Event tables are append-only (trigger enforced).

CREATE EXTENSION IF NOT EXISTS unaccent;
CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE OR REPLACE FUNCTION f_unaccent(text) RETURNS text
LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT
AS $$ SELECT public.unaccent('public.unaccent'::regdictionary, $1) $$;

CREATE OR REPLACE FUNCTION forbid_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'table % is append-only: % is not allowed', TG_TABLE_NAME, TG_OP
    USING ERRCODE = 'restrict_violation';
END
$$;

-- ---------------------------------------------------------------- users & auth
CREATE TABLE users (
  id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  email         TEXT NOT NULL UNIQUE CHECK (email = lower(email) AND length(email) <= 254),
  password_hash TEXT NOT NULL,
  full_name     TEXT NOT NULL CHECK (length(full_name) BETWEEN 1 AND 100),
  role          TEXT NOT NULL CHECK (role IN ('BUYER', 'SELLER', 'ADMIN')),
  is_active     BOOLEAN NOT NULL DEFAULT TRUE,
  created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_users_created ON users (created_at DESC, id DESC);
CREATE INDEX idx_users_role_created ON users (role, created_at DESC, id DESC);
CREATE INDEX idx_users_email_trgm ON users USING gin (email gin_trgm_ops);
CREATE INDEX idx_users_name_trgm ON users USING gin (full_name gin_trgm_ops);

CREATE TABLE refresh_tokens (
  id          UUID PRIMARY KEY,
  user_id     UUID NOT NULL REFERENCES users (id),
  family_id   UUID NOT NULL,
  token_hash  BYTEA NOT NULL UNIQUE,
  expires_at  TIMESTAMPTZ NOT NULL,
  revoked_at  TIMESTAMPTZ,
  replaced_by UUID,
  created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_refresh_tokens_user ON refresh_tokens (user_id);
CREATE INDEX idx_refresh_tokens_family ON refresh_tokens (family_id);
CREATE INDEX idx_refresh_tokens_expires ON refresh_tokens (expires_at);

-- ---------------------------------------------------------------- catalog
CREATE TABLE categories (
  id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  parent_id  UUID REFERENCES categories (id),
  name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  slug       TEXT NOT NULL UNIQUE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_categories_parent ON categories (parent_id);
CREATE INDEX idx_categories_name ON categories (name);

CREATE TABLE products (
  id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  seller_id     UUID NOT NULL REFERENCES users (id),
  category_id   UUID NOT NULL REFERENCES categories (id),
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 2 AND 200),
  slug          TEXT NOT NULL UNIQUE,
  description   TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 10000),
  status        TEXT NOT NULL CHECK (status IN ('DRAFT', 'ACTIVE', 'ARCHIVED')),
  thumbnail_url TEXT,
  min_price_vnd BIGINT NOT NULL DEFAULT 0 CHECK (min_price_vnd >= 0),
  max_price_vnd BIGINT NOT NULL DEFAULT 0 CHECK (max_price_vnd >= min_price_vnd),
  rating_avg    NUMERIC(3, 2) NOT NULL DEFAULT 0 CHECK (rating_avg BETWEEN 0 AND 5),
  rating_count  INTEGER NOT NULL DEFAULT 0 CHECK (rating_count >= 0),
  sold_count    INTEGER NOT NULL DEFAULT 0 CHECK (sold_count >= 0),
  search_vector TSVECTOR GENERATED ALWAYS AS (
                  to_tsvector('simple'::regconfig, f_unaccent(name || ' ' || description))
                ) STORED,
  created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_products_seller ON products (seller_id, created_at DESC, id DESC);
CREATE INDEX idx_products_category ON products (category_id);
CREATE INDEX idx_products_status ON products (status);
CREATE INDEX idx_products_search ON products USING gin (search_vector);
CREATE INDEX idx_products_active_newest ON products (created_at DESC, id DESC) WHERE status = 'ACTIVE';
CREATE INDEX idx_products_active_price ON products (min_price_vnd, id) WHERE status = 'ACTIVE';
CREATE INDEX idx_products_active_max_price ON products (max_price_vnd) WHERE status = 'ACTIVE';
CREATE INDEX idx_products_active_rating ON products (rating_avg DESC, id DESC) WHERE status = 'ACTIVE';
CREATE INDEX idx_products_active_sold ON products (sold_count DESC, id DESC) WHERE status = 'ACTIVE';
CREATE INDEX idx_products_active_category_newest ON products (category_id, created_at DESC, id DESC) WHERE status = 'ACTIVE';

CREATE TABLE product_variants (
  id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  product_id UUID NOT NULL REFERENCES products (id),
  sku        TEXT NOT NULL UNIQUE CHECK (length(sku) BETWEEN 1 AND 64),
  size       TEXT CHECK (length(size) <= 20),
  color      TEXT CHECK (length(color) <= 30),
  price_vnd  BIGINT NOT NULL CHECK (price_vnd >= 0 AND price_vnd <= 1000000000),
  stock      INTEGER NOT NULL CHECK (stock >= 0),
  is_active  BOOLEAN NOT NULL DEFAULT TRUE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_variants_product ON product_variants (product_id);
CREATE INDEX idx_variants_size ON product_variants (size, product_id) WHERE is_active;
CREATE INDEX idx_variants_color ON product_variants (color, product_id) WHERE is_active;
CREATE INDEX idx_variants_low_stock ON product_variants (stock) WHERE is_active;

CREATE TABLE product_images (
  id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  product_id UUID NOT NULL REFERENCES products (id),
  url        TEXT NOT NULL CHECK (length(url) <= 500),
  alt        TEXT NOT NULL CHECK (length(alt) <= 200),
  position   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_product_images_product ON product_images (product_id, position);

-- ---------------------------------------------------------------- cart & addresses
CREATE TABLE cart_items (
  id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id    UUID NOT NULL REFERENCES users (id),
  variant_id UUID NOT NULL REFERENCES product_variants (id),
  quantity   INTEGER NOT NULL CHECK (quantity BETWEEN 1 AND 999),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (user_id, variant_id)
);
CREATE INDEX idx_cart_items_variant ON cart_items (variant_id);

CREATE TABLE addresses (
  id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id        UUID NOT NULL REFERENCES users (id),
  recipient_name TEXT NOT NULL CHECK (length(recipient_name) BETWEEN 1 AND 100),
  phone          TEXT NOT NULL CHECK (phone ~ '^(\+84|0)[0-9]{9,10}$'),
  line1          TEXT NOT NULL CHECK (length(line1) BETWEEN 1 AND 200),
  ward           TEXT NOT NULL CHECK (length(ward) BETWEEN 1 AND 100),
  district       TEXT NOT NULL CHECK (length(district) BETWEEN 1 AND 100),
  province       TEXT NOT NULL CHECK (length(province) BETWEEN 1 AND 100),
  is_default     BOOLEAN NOT NULL DEFAULT FALSE,
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_addresses_user ON addresses (user_id, created_at);
CREATE UNIQUE INDEX ux_addresses_one_default ON addresses (user_id) WHERE is_default;

-- ---------------------------------------------------------------- pricing
CREATE TABLE shipping_rules (
  zone          TEXT PRIMARY KEY CHECK (zone IN ('METRO', 'OTHER')),
  fee_vnd       BIGINT NOT NULL CHECK (fee_vnd >= 0),
  free_over_vnd BIGINT NOT NULL CHECK (free_over_vnd >= 0)
);
INSERT INTO shipping_rules (zone, fee_vnd, free_over_vnd) VALUES
  ('METRO', 30000, 500000),
  ('OTHER', 50000, 500000);

CREATE TABLE coupons (
  id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  code             TEXT NOT NULL UNIQUE CHECK (code ~ '^[A-Z0-9_-]{3,40}$'),
  kind             TEXT NOT NULL CHECK (kind IN ('PERCENT', 'FIXED')),
  value            BIGINT NOT NULL CHECK (value > 0),
  min_order_vnd    BIGINT NOT NULL DEFAULT 0 CHECK (min_order_vnd >= 0),
  max_discount_vnd BIGINT CHECK (max_discount_vnd >= 0),
  starts_at        TIMESTAMPTZ,
  ends_at          TIMESTAMPTZ,
  usage_limit      INTEGER CHECK (usage_limit > 0),
  used_count       INTEGER NOT NULL DEFAULT 0 CHECK (used_count >= 0),
  is_active        BOOLEAN NOT NULL DEFAULT TRUE,
  created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
  CHECK (kind <> 'PERCENT' OR value <= 100),
  CHECK (usage_limit IS NULL OR used_count <= usage_limit),
  CHECK (starts_at IS NULL OR ends_at IS NULL OR starts_at < ends_at)
);
CREATE INDEX idx_coupons_created ON coupons (created_at DESC);

-- ---------------------------------------------------------------- orders
CREATE TABLE orders (
  id               UUID PRIMARY KEY,
  code             TEXT NOT NULL UNIQUE,
  buyer_id         UUID NOT NULL REFERENCES users (id),
  status           TEXT NOT NULL CHECK (status IN ('PENDING', 'PAID', 'SHIPPED', 'DELIVERED', 'CANCELLED')),
  subtotal_vnd     BIGINT NOT NULL CHECK (subtotal_vnd >= 0),
  discount_vnd     BIGINT NOT NULL CHECK (discount_vnd >= 0 AND discount_vnd <= subtotal_vnd),
  shipping_fee_vnd BIGINT NOT NULL CHECK (shipping_fee_vnd >= 0),
  total_vnd        BIGINT NOT NULL CHECK (total_vnd = subtotal_vnd - discount_vnd + shipping_fee_vnd),
  coupon_id        UUID REFERENCES coupons (id),
  coupon_code      TEXT,
  shipping_address JSONB NOT NULL,
  expires_at       TIMESTAMPTZ,
  created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_orders_buyer ON orders (buyer_id, created_at DESC, id DESC);
CREATE INDEX idx_orders_status ON orders (status, created_at DESC, id DESC);
CREATE INDEX idx_orders_created ON orders (created_at DESC, id DESC);
CREATE INDEX idx_orders_coupon ON orders (coupon_id);
CREATE INDEX idx_orders_pending_expiry ON orders (expires_at) WHERE status = 'PENDING';

-- Financial columns of an order can never change, and orders are never deleted.
CREATE OR REPLACE FUNCTION protect_order_financials() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE' THEN
    RAISE EXCEPTION 'orders cannot be deleted' USING ERRCODE = 'restrict_violation';
  END IF;
  IF NEW.subtotal_vnd IS DISTINCT FROM OLD.subtotal_vnd
     OR NEW.discount_vnd IS DISTINCT FROM OLD.discount_vnd
     OR NEW.shipping_fee_vnd IS DISTINCT FROM OLD.shipping_fee_vnd
     OR NEW.total_vnd IS DISTINCT FROM OLD.total_vnd
     OR NEW.buyer_id IS DISTINCT FROM OLD.buyer_id
     OR NEW.code IS DISTINCT FROM OLD.code
     OR NEW.coupon_id IS DISTINCT FROM OLD.coupon_id
     OR NEW.shipping_address IS DISTINCT FROM OLD.shipping_address THEN
    RAISE EXCEPTION 'financial fields of an order are immutable' USING ERRCODE = 'restrict_violation';
  END IF;
  RETURN NEW;
END
$$;
CREATE TRIGGER trg_orders_protect BEFORE UPDATE OR DELETE ON orders
  FOR EACH ROW EXECUTE FUNCTION protect_order_financials();

CREATE TABLE order_items (
  id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  order_id       UUID NOT NULL REFERENCES orders (id),
  variant_id     UUID NOT NULL REFERENCES product_variants (id),
  product_id     UUID NOT NULL REFERENCES products (id),
  seller_id      UUID NOT NULL REFERENCES users (id),
  product_name   TEXT NOT NULL,
  sku            TEXT NOT NULL,
  size           TEXT,
  color          TEXT,
  quantity       INTEGER NOT NULL CHECK (quantity > 0),
  unit_price_vnd BIGINT NOT NULL CHECK (unit_price_vnd >= 0),
  line_total_vnd BIGINT NOT NULL CHECK (line_total_vnd = unit_price_vnd * quantity)
);
CREATE INDEX idx_order_items_order ON order_items (order_id);
CREATE INDEX idx_order_items_variant ON order_items (variant_id);
CREATE INDEX idx_order_items_product ON order_items (product_id);
CREATE INDEX idx_order_items_seller ON order_items (seller_id, order_id);
CREATE TRIGGER trg_order_items_append_only BEFORE UPDATE OR DELETE ON order_items
  FOR EACH ROW EXECUTE FUNCTION forbid_mutation();

CREATE TABLE order_events (
  id          BIGSERIAL PRIMARY KEY,
  order_id    UUID NOT NULL REFERENCES orders (id),
  type        TEXT NOT NULL,
  from_status TEXT,
  to_status   TEXT,
  actor_id    UUID REFERENCES users (id),
  note        TEXT CHECK (length(note) <= 500),
  created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_order_events_order ON order_events (order_id, id);
CREATE INDEX idx_order_events_actor ON order_events (actor_id);
CREATE TRIGGER trg_order_events_append_only BEFORE UPDATE OR DELETE ON order_events
  FOR EACH ROW EXECUTE FUNCTION forbid_mutation();

-- ---------------------------------------------------------------- payments
CREATE TABLE payments (
  id         UUID PRIMARY KEY,
  order_id   UUID NOT NULL REFERENCES orders (id),
  provider   TEXT NOT NULL CHECK (provider IN ('fake', 'stripe', 'vnpay')),
  amount_vnd BIGINT NOT NULL CHECK (amount_vnd >= 0),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_payments_order ON payments (order_id);
CREATE TRIGGER trg_payments_append_only BEFORE UPDATE OR DELETE ON payments
  FOR EACH ROW EXECUTE FUNCTION forbid_mutation();

CREATE TABLE payment_events (
  id                BIGSERIAL PRIMARY KEY,
  payment_id        UUID NOT NULL REFERENCES payments (id),
  order_id          UUID NOT NULL REFERENCES orders (id),
  provider          TEXT NOT NULL,
  provider_event_id TEXT NOT NULL,
  type              TEXT NOT NULL,
  amount_vnd        BIGINT NOT NULL,
  payload           JSONB NOT NULL DEFAULT '{}'::jsonb,
  created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (provider, provider_event_id)
);
CREATE INDEX idx_payment_events_payment ON payment_events (payment_id);
CREATE INDEX idx_payment_events_order ON payment_events (order_id);
CREATE TRIGGER trg_payment_events_append_only BEFORE UPDATE OR DELETE ON payment_events
  FOR EACH ROW EXECUTE FUNCTION forbid_mutation();

-- ---------------------------------------------------------------- inventory ledger
CREATE TABLE inventory_movements (
  id         BIGSERIAL PRIMARY KEY,
  variant_id UUID NOT NULL REFERENCES product_variants (id),
  order_id   UUID REFERENCES orders (id),
  actor_id   UUID REFERENCES users (id),
  delta      INTEGER NOT NULL CHECK (delta <> 0),
  reason     TEXT NOT NULL CHECK (reason IN ('INITIAL', 'ADJUSTMENT', 'CHECKOUT', 'CANCEL')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_inventory_variant ON inventory_movements (variant_id, id);
CREATE INDEX idx_inventory_order ON inventory_movements (order_id);
CREATE INDEX idx_inventory_actor ON inventory_movements (actor_id);
CREATE TRIGGER trg_inventory_append_only BEFORE UPDATE OR DELETE ON inventory_movements
  FOR EACH ROW EXECUTE FUNCTION forbid_mutation();

-- ---------------------------------------------------------------- reviews
CREATE TABLE reviews (
  id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  product_id UUID NOT NULL REFERENCES products (id),
  user_id    UUID NOT NULL REFERENCES users (id),
  rating     SMALLINT NOT NULL CHECK (rating BETWEEN 1 AND 5),
  content    TEXT CHECK (length(content) <= 2000),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (product_id, user_id)
);
CREATE INDEX idx_reviews_product ON reviews (product_id, created_at DESC, id DESC);
CREATE INDEX idx_reviews_user ON reviews (user_id);

-- ---------------------------------------------------------------- audit & idempotency
CREATE TABLE audit_logs (
  id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  actor_id    UUID NOT NULL REFERENCES users (id),
  action      TEXT NOT NULL,
  target_type TEXT NOT NULL,
  target_id   TEXT,
  before      JSONB,
  after       JSONB,
  ip          TEXT,
  created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_audit_created ON audit_logs (created_at DESC, id DESC);
CREATE INDEX idx_audit_actor ON audit_logs (actor_id, created_at DESC);
CREATE INDEX idx_audit_action ON audit_logs (action, created_at DESC);
CREATE TRIGGER trg_audit_append_only BEFORE UPDATE OR DELETE ON audit_logs
  FOR EACH ROW EXECUTE FUNCTION forbid_mutation();

CREATE TABLE idempotency_keys (
  user_id         UUID NOT NULL REFERENCES users (id),
  key             TEXT NOT NULL,
  method          TEXT NOT NULL,
  path            TEXT NOT NULL,
  request_hash    BYTEA NOT NULL,
  state           TEXT NOT NULL CHECK (state IN ('IN_PROGRESS', 'COMPLETED')),
  response_status INTEGER,
  response_body   JSONB,
  created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
  expires_at      TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (user_id, key)
);
CREATE INDEX idx_idempotency_expires ON idempotency_keys (expires_at);
