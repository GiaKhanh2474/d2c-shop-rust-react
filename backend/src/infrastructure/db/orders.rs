//! Orders: atomic checkout with row locks (ADR-0002), locked status transitions with append-only
//! events, and the admin dashboard aggregates.

use std::collections::{BTreeMap, HashMap};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::{invalid_data, record_movement};
use crate::domain::common::Page;
use crate::domain::error::{AppError, AppResult};
use crate::domain::order::{
    ensure_transition, order_code, price_order, Address, CouponKind, Coupon, Dashboard, LowStockItem, Order, OrderEvent,
    OrderFilter, OrderItem, OrderStatus, PlaceOrder, ShippingRules, TransitionCmd,
};
use crate::domain::ports::OrderRepository;

const LOW_STOCK_THRESHOLD: i32 = 5;
const ORDER_COLS: &str = "o.id, o.code, o.buyer_id, o.status, o.subtotal_vnd, o.discount_vnd, o.shipping_fee_vnd, \
    o.total_vnd, o.coupon_code, o.shipping_address, o.expires_at, o.created_at";

#[derive(FromRow)]
struct OrderRow {
    id: Uuid,
    code: String,
    buyer_id: Uuid,
    status: String,
    subtotal_vnd: i64,
    discount_vnd: i64,
    shipping_fee_vnd: i64,
    total_vnd: i64,
    coupon_code: Option<String>,
    shipping_address: Json<Address>,
    expires_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct OrderPageRow {
    #[sqlx(flatten)]
    order: OrderRow,
    total: i64,
}

#[derive(FromRow)]
struct ItemRow {
    order_id: Uuid,
    variant_id: Uuid,
    product_id: Uuid,
    seller_id: Uuid,
    product_name: String,
    sku: String,
    size: Option<String>,
    color: Option<String>,
    quantity: i32,
    unit_price_vnd: i64,
    line_total_vnd: i64,
}

#[derive(FromRow)]
struct EventRow {
    order_id: Uuid,
    #[sqlx(rename = "type")]
    event_type: String,
    from_status: Option<String>,
    to_status: Option<String>,
    actor_id: Option<Uuid>,
    note: Option<String>,
    created_at: DateTime<Utc>,
}

/// A cart line joined with its variant, locked `FOR UPDATE` during checkout.
#[derive(FromRow)]
struct LockedLine {
    variant_id: Uuid,
    product_id: Uuid,
    seller_id: Uuid,
    product_name: String,
    sku: String,
    size: Option<String>,
    color: Option<String>,
    price_vnd: i64,
    stock: i32,
    sellable: bool,
    quantity: i32,
}

#[derive(FromRow)]
pub(crate) struct CouponRow {
    pub id: Uuid,
    pub code: String,
    pub kind: String,
    pub value: i64,
    pub min_order_vnd: i64,
    pub max_discount_vnd: Option<i64>,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub usage_limit: Option<i32>,
    pub used_count: i32,
    pub is_active: bool,
}

pub(crate) const COUPON_COLS: &str =
    "id, code, kind, value, min_order_vnd, max_discount_vnd, starts_at, ends_at, usage_limit, used_count, is_active";

impl CouponRow {
    pub(crate) fn into_coupon(self) -> AppResult<Coupon> {
        Ok(Coupon {
            id: self.id,
            code: self.code,
            kind: CouponKind::parse(&self.kind).ok_or_else(|| invalid_data("coupon kind"))?,
            value: self.value,
            min_order_vnd: self.min_order_vnd,
            max_discount_vnd: self.max_discount_vnd,
            starts_at: self.starts_at,
            ends_at: self.ends_at,
            usage_limit: self.usage_limit,
            used_count: self.used_count,
            is_active: self.is_active,
        })
    }
}

fn parse_status(value: &str) -> AppResult<OrderStatus> {
    OrderStatus::parse(value).ok_or_else(|| invalid_data("order status"))
}

fn parse_opt_status(value: Option<String>) -> AppResult<Option<OrderStatus>> {
    value.map(|v| parse_status(&v)).transpose()
}

/// Loads items and events for many orders with two queries.
async fn hydrate(conn: &mut PgConnection, rows: Vec<OrderRow>) -> AppResult<Vec<Order>> {
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let items: Vec<ItemRow> = sqlx::query_as(
        "SELECT order_id, variant_id, product_id, seller_id, product_name, sku, size, color, quantity, unit_price_vnd, \
         line_total_vnd FROM order_items WHERE order_id = ANY($1) ORDER BY order_id, id",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let events: Vec<EventRow> = sqlx::query_as(
        "SELECT order_id, type, from_status, to_status, actor_id, note, created_at FROM order_events \
         WHERE order_id = ANY($1) ORDER BY order_id, id",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;

    let mut item_map: HashMap<Uuid, Vec<OrderItem>> = HashMap::new();
    for i in items {
        item_map.entry(i.order_id).or_default().push(OrderItem {
            variant_id: i.variant_id,
            product_id: i.product_id,
            seller_id: i.seller_id,
            product_name: i.product_name,
            sku: i.sku,
            size: i.size,
            color: i.color,
            quantity: i.quantity,
            unit_price_vnd: i.unit_price_vnd,
            line_total_vnd: i.line_total_vnd,
        });
    }
    let mut event_map: HashMap<Uuid, Vec<OrderEvent>> = HashMap::new();
    for e in events {
        event_map.entry(e.order_id).or_default().push(OrderEvent {
            event_type: e.event_type,
            from_status: parse_opt_status(e.from_status)?,
            to_status: parse_opt_status(e.to_status)?,
            actor_id: e.actor_id,
            note: e.note,
            created_at: e.created_at,
        });
    }

    rows.into_iter()
        .map(|r| {
            Ok(Order {
                id: r.id,
                code: r.code,
                buyer_id: r.buyer_id,
                status: parse_status(&r.status)?,
                items: item_map.remove(&r.id).unwrap_or_default(),
                subtotal_vnd: r.subtotal_vnd,
                discount_vnd: r.discount_vnd,
                shipping_fee_vnd: r.shipping_fee_vnd,
                total_vnd: r.total_vnd,
                coupon_code: r.coupon_code,
                shipping_address: r.shipping_address.0,
                events: event_map.remove(&r.id).unwrap_or_default(),
                expires_at: r.expires_at,
                created_at: r.created_at,
            })
        })
        .collect()
}

pub(crate) async fn load_order(conn: &mut PgConnection, id: Uuid) -> AppResult<Option<Order>> {
    let row: Option<OrderRow> = sqlx::query_as(&format!("SELECT {ORDER_COLS} FROM orders o WHERE o.id = $1"))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    match row {
        Some(row) => Ok(hydrate(conn, vec![row]).await?.into_iter().next()),
        None => Ok(None),
    }
}

pub(crate) async fn append_event(
    conn: &mut PgConnection,
    order_id: Uuid,
    event_type: &str,
    from: Option<OrderStatus>,
    to: Option<OrderStatus>,
    actor_id: Option<Uuid>,
    note: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO order_events (order_id, type, from_status, to_status, actor_id, note) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(order_id)
    .bind(event_type)
    .bind(from.map(OrderStatus::as_str))
    .bind(to.map(OrderStatus::as_str))
    .bind(actor_id)
    .bind(note)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Locks the order row and returns its current status (`None` if it does not exist).
pub(crate) async fn lock_order_status(conn: &mut PgConnection, order_id: Uuid) -> AppResult<Option<(OrderStatus, Uuid)>> {
    let row: Option<(String, Uuid)> = sqlx::query_as("SELECT status, buyer_id FROM orders WHERE id = $1 FOR UPDATE")
        .bind(order_id)
        .fetch_optional(&mut *conn)
        .await?;
    row.map(|(status, buyer)| Ok((parse_status(&status)?, buyer))).transpose()
}

/// Changes the status of an order already locked by the caller, appends the event and, on
/// cancellation, returns the reserved stock to inventory (FR-043, FR-061).
pub(crate) async fn apply_transition(
    conn: &mut PgConnection,
    order_id: Uuid,
    from: OrderStatus,
    to: OrderStatus,
    actor_id: Option<Uuid>,
    event_type: &str,
    note: Option<&str>,
) -> AppResult<()> {
    ensure_transition(from, to)?;
    sqlx::query("UPDATE orders SET status = $2, updated_at = now() WHERE id = $1")
        .bind(order_id)
        .bind(to.as_str())
        .execute(&mut *conn)
        .await?;
    append_event(conn, order_id, event_type, Some(from), Some(to), actor_id, note).await?;

    if to == OrderStatus::Cancelled {
        let lines: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
            "SELECT variant_id, product_id, SUM(quantity)::int4 FROM order_items WHERE order_id = $1 \
             GROUP BY variant_id, product_id ORDER BY variant_id",
        )
        .bind(order_id)
        .fetch_all(&mut *conn)
        .await?;
        for (variant_id, product_id, quantity) in lines {
            sqlx::query("UPDATE product_variants SET stock = stock + $2, updated_at = now() WHERE id = $1")
                .bind(variant_id)
                .bind(quantity)
                .execute(&mut *conn)
                .await?;
            record_movement(conn, variant_id, Some(order_id), actor_id, quantity, "CANCEL").await?;
            sqlx::query("UPDATE products SET sold_count = GREATEST(sold_count - $2, 0) WHERE id = $1")
                .bind(product_id)
                .bind(quantity)
                .execute(&mut *conn)
                .await?;
        }
        sqlx::query(
            "UPDATE coupons SET used_count = GREATEST(used_count - 1, 0) \
             WHERE id = (SELECT coupon_id FROM orders WHERE id = $1)",
        )
        .bind(order_id)
        .execute(&mut *conn)
        .await?;
        if from == OrderStatus::Paid {
            // A-11: cancelling a paid order requires a manual refund at the gateway.
            append_event(conn, order_id, "REFUND_REQUIRED", None, None, actor_id, None).await?;
        }
    }
    Ok(())
}

pub struct PgOrderRepository {
    pool: PgPool,
}

impl PgOrderRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl OrderRepository for PgOrderRepository {
    async fn place_order(&self, cmd: &PlaceOrder) -> AppResult<Order> {
        let mut tx = self.pool.begin().await?;

        // Lock the buyer's variants in a stable order (by id) so concurrent checkouts cannot
        // deadlock, then validate stock while holding the locks (ADR-0002).
        let lines: Vec<LockedLine> = sqlx::query_as(
            "SELECT v.id AS variant_id, p.id AS product_id, p.seller_id, p.name AS product_name, v.sku, v.size, v.color, \
             v.price_vnd, v.stock, (v.is_active AND p.status = 'ACTIVE') AS sellable, ci.quantity \
             FROM cart_items ci \
             JOIN product_variants v ON v.id = ci.variant_id \
             JOIN products p ON p.id = v.product_id \
             WHERE ci.user_id = $1 ORDER BY v.id FOR UPDATE OF v",
        )
        .bind(cmd.buyer_id)
        .fetch_all(&mut *tx)
        .await?;
        if lines.is_empty() {
            return Err(AppError::validation("Your cart is empty"));
        }
        let short: Vec<Uuid> = lines.iter().filter(|l| !l.sellable || l.stock < l.quantity).map(|l| l.variant_id).collect();
        if !short.is_empty() {
            return Err(AppError::OutOfStock { variant_ids: short });
        }

        let mut subtotal: i64 = 0;
        for line in &lines {
            let line_total = line
                .price_vnd
                .checked_mul(i64::from(line.quantity))
                .ok_or_else(|| AppError::validation("Order total is too large"))?;
            subtotal = subtotal.checked_add(line_total).ok_or_else(|| AppError::validation("Order total is too large"))?;
        }

        let coupon = match &cmd.coupon_code {
            Some(code) => {
                let row: Option<CouponRow> =
                    sqlx::query_as(&format!("SELECT {COUPON_COLS} FROM coupons WHERE code = $1 FOR UPDATE"))
                        .bind(code)
                        .fetch_optional(&mut *tx)
                        .await?;
                Some(row.ok_or_else(|| AppError::CouponInvalid("Coupon does not exist".into()))?.into_coupon()?)
            }
            None => None,
        };
        let rules = load_shipping_rules(&mut tx).await?;
        let quote = price_order(subtotal, coupon.as_ref(), &rules, &cmd.address.province, cmd.now)?;

        sqlx::query(
            "INSERT INTO orders (id, code, buyer_id, status, subtotal_vnd, discount_vnd, shipping_fee_vnd, total_vnd, \
             coupon_id, coupon_code, shipping_address, expires_at, created_at, updated_at) \
             VALUES ($1, $2, $3, 'PENDING', $4, $5, $6, $7, $8, $9, $10, $11, $12, $12)",
        )
        .bind(cmd.order_id)
        .bind(order_code(cmd.now, cmd.order_id))
        .bind(cmd.buyer_id)
        .bind(quote.subtotal_vnd)
        .bind(quote.discount_vnd)
        .bind(quote.shipping_fee_vnd)
        .bind(quote.total_vnd)
        .bind(coupon.as_ref().map(|c| c.id))
        .bind(&quote.coupon_code)
        .bind(Json(&cmd.address))
        .bind(cmd.expires_at)
        .bind(cmd.now)
        .execute(&mut *tx)
        .await?;

        for line in &lines {
            sqlx::query(
                "INSERT INTO order_items (order_id, variant_id, product_id, seller_id, product_name, sku, size, color, \
                 quantity, unit_price_vnd, line_total_vnd) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(cmd.order_id)
            .bind(line.variant_id)
            .bind(line.product_id)
            .bind(line.seller_id)
            .bind(&line.product_name)
            .bind(&line.sku)
            .bind(&line.size)
            .bind(&line.color)
            .bind(line.quantity)
            .bind(line.price_vnd)
            .bind(line.price_vnd * i64::from(line.quantity))
            .execute(&mut *tx)
            .await?;
            // The row is locked and stock was checked; CHECK (stock >= 0) is the last line of defence.
            sqlx::query("UPDATE product_variants SET stock = stock - $2, updated_at = now() WHERE id = $1")
                .bind(line.variant_id)
                .bind(line.quantity)
                .execute(&mut *tx)
                .await?;
            record_movement(&mut tx, line.variant_id, Some(cmd.order_id), Some(cmd.buyer_id), -line.quantity, "CHECKOUT")
                .await?;
            sqlx::query("UPDATE products SET sold_count = sold_count + $2 WHERE id = $1")
                .bind(line.product_id)
                .bind(line.quantity)
                .execute(&mut *tx)
                .await?;
        }
        if let Some(c) = &coupon {
            sqlx::query("UPDATE coupons SET used_count = used_count + 1 WHERE id = $1").bind(c.id).execute(&mut *tx).await?;
        }
        append_event(&mut tx, cmd.order_id, "CREATED", None, Some(OrderStatus::Pending), Some(cmd.buyer_id), None).await?;
        sqlx::query("DELETE FROM cart_items WHERE user_id = $1").bind(cmd.buyer_id).execute(&mut *tx).await?;

        let order = load_order(&mut tx, cmd.order_id).await?.ok_or_else(|| AppError::Internal("order missing".into()))?;
        tx.commit().await?;
        Ok(order)
    }

    async fn find(&self, id: Uuid) -> AppResult<Option<Order>> {
        let mut conn = self.pool.acquire().await?;
        load_order(&mut conn, id).await
    }

    async fn list(&self, filter: &OrderFilter) -> AppResult<Page<Order>> {
        let mut qb =
            QueryBuilder::<Postgres>::new(format!("SELECT {ORDER_COLS}, COUNT(*) OVER () AS total FROM orders o WHERE TRUE"));
        if let Some(buyer) = filter.buyer_id {
            qb.push(" AND o.buyer_id = ").push_bind(buyer);
        }
        if let Some(seller) = filter.seller_id {
            qb.push(" AND EXISTS (SELECT 1 FROM order_items oi WHERE oi.order_id = o.id AND oi.seller_id = ")
                .push_bind(seller)
                .push(")");
        }
        if let Some(status) = filter.status {
            qb.push(" AND o.status = ").push_bind(status.as_str());
        }
        qb.push(" ORDER BY o.created_at DESC, o.id DESC LIMIT ")
            .push_bind(filter.page.limit())
            .push(" OFFSET ")
            .push_bind(filter.page.offset());
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<OrderPageRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
        let total = rows.first().map(|r| r.total).unwrap_or(0);
        let orders = hydrate(&mut conn, rows.into_iter().map(|r| r.order).collect()).await?;
        Ok(Page::new(orders, filter.page, total))
    }

    async fn transition(&self, cmd: &TransitionCmd) -> AppResult<Order> {
        let mut tx = self.pool.begin().await?;
        let (status, buyer_id) = lock_order_status(&mut tx, cmd.order_id).await?.ok_or_else(|| AppError::not_found("order"))?;
        if cmd.buyer_guard.is_some_and(|b| b != buyer_id) {
            return Err(AppError::not_found("order"));
        }
        if let Some(seller) = cmd.seller_guard {
            let (all_mine,): (Option<bool>,) =
                sqlx::query_as("SELECT bool_and(seller_id = $2) FROM order_items WHERE order_id = $1")
                    .bind(cmd.order_id)
                    .bind(seller)
                    .fetch_one(&mut *tx)
                    .await?;
            if all_mine != Some(true) {
                return Err(AppError::forbidden());
            }
        }
        if !cmd.allowed_from.contains(&status) {
            return Err(AppError::InvalidTransition { from: status.as_str().into(), to: cmd.to.as_str().into() });
        }
        apply_transition(&mut tx, cmd.order_id, status, cmd.to, cmd.actor_id, &cmd.event_type, cmd.note.as_deref()).await?;
        let order = load_order(&mut tx, cmd.order_id).await?.ok_or_else(|| AppError::not_found("order"))?;
        tx.commit().await?;
        Ok(order)
    }

    async fn shipping_rules(&self) -> AppResult<ShippingRules> {
        let mut conn = self.pool.acquire().await?;
        load_shipping_rules(&mut conn).await
    }

    async fn expired_pending(&self, now: DateTime<Utc>, limit: i64) -> AppResult<Vec<Uuid>> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM orders WHERE status = 'PENDING' AND expires_at <= $1 ORDER BY expires_at LIMIT $2",
        )
        .bind(now)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    async fn dashboard(&self, now: DateTime<Utc>) -> AppResult<Dashboard> {
        let counts: Vec<(String, i64)> =
            sqlx::query_as("SELECT status, COUNT(*) FROM orders GROUP BY status").fetch_all(&self.pool).await?;
        let mut orders_by_status: BTreeMap<String, i64> = OrderStatus::ALL.iter().map(|s| (s.as_str().to_string(), 0)).collect();
        for (status, count) in counts {
            orders_by_status.insert(status, count);
        }

        // Revenue counts orders that were paid and not cancelled (A-14). "Today" is in Vietnam time.
        let (today, d7, d30): (i64, i64, i64) = sqlx::query_as(
            "SELECT \
               COALESCE(SUM(total_vnd) FILTER (WHERE created_at >= date_trunc('day', $1 AT TIME ZONE 'Asia/Ho_Chi_Minh') \
                 AT TIME ZONE 'Asia/Ho_Chi_Minh'), 0)::int8, \
               COALESCE(SUM(total_vnd) FILTER (WHERE created_at >= $2), 0)::int8, \
               COALESCE(SUM(total_vnd), 0)::int8 \
             FROM orders WHERE status IN ('PAID', 'SHIPPED', 'DELIVERED') AND created_at >= $3",
        )
        .bind(now)
        .bind(now - Duration::days(7))
        .bind(now - Duration::days(30))
        .fetch_one(&self.pool)
        .await?;

        let low: Vec<(Uuid, String, String, i32)> = sqlx::query_as(
            "SELECT v.id, p.name, v.sku, v.stock FROM product_variants v JOIN products p ON p.id = v.product_id \
             WHERE v.is_active AND p.status = 'ACTIVE' AND v.stock <= $1 ORDER BY v.stock, p.name LIMIT 20",
        )
        .bind(LOW_STOCK_THRESHOLD)
        .fetch_all(&self.pool)
        .await?;

        Ok(Dashboard {
            orders_by_status,
            revenue_today_vnd: today,
            revenue_7d_vnd: d7,
            revenue_30d_vnd: d30,
            low_stock: low
                .into_iter()
                .map(|(variant_id, product_name, sku, stock)| LowStockItem { variant_id, product_name, sku, stock })
                .collect(),
        })
    }
}

async fn load_shipping_rules(conn: &mut PgConnection) -> AppResult<ShippingRules> {
    let rows: Vec<(String, i64, i64)> =
        sqlx::query_as("SELECT zone, fee_vnd, free_over_vnd FROM shipping_rules").fetch_all(&mut *conn).await?;
    let find = |zone: &str| rows.iter().find(|r| r.0 == zone).ok_or_else(|| invalid_data("shipping rules"));
    let metro = find("METRO")?;
    let other = find("OTHER")?;
    Ok(ShippingRules { metro_fee_vnd: metro.1, other_fee_vnd: other.1, free_over_vnd: metro.2.min(other.2) })
}
