//! In-memory fakes of the domain ports, used only by unit tests of the services.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::domain::admin::{AuditEntry, AuditLog, AuditQuery};
use crate::domain::cart::{Cart, CartItem};
use crate::domain::catalog::{
    Category, ProductDetail, ProductImage, ProductInput, ProductQuery, ProductStatus, ProductSummary, SellerProductQuery,
    Variant, VariantInfo, VariantInput,
};
use crate::domain::common::{Page, PageRequest};
use crate::domain::error::{AppError, AppResult};
use crate::domain::order::{
    ensure_transition, Address, AddressInput, Coupon, CouponInput, CouponKind, Dashboard, Order, OrderEvent, OrderFilter,
    OrderItem, OrderStatus, PlaceOrder, ShippingRules, TransitionCmd,
};
use crate::domain::payment::{PaymentRecord, PaymentRequest, WebhookEvent, WebhookKind, WebhookOutcome};
use crate::domain::ports::*;
use crate::domain::review::{Review, ReviewInput};
use crate::domain::user::{AccessClaims, Actor, NewUser, RefreshTokenRecord, Role, User, UserQuery};

pub fn actor(role: Role) -> Actor {
    Actor { id: Uuid::new_v4(), role, ip: Some("127.0.0.1".into()) }
}

fn paginate<T: Clone>(items: Vec<T>, page: PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let slice = items.into_iter().skip(page.offset() as usize).take(page.page_size as usize).collect();
    Page::new(slice, page, total)
}

// ------------------------------------------------------------------ auth

pub struct FakeHasher;

impl PasswordHasher for FakeHasher {
    fn hash(&self, password: &str) -> AppResult<String> {
        Ok(format!("fake${password}"))
    }
    fn verify(&self, password: &str, hash: &str) -> bool {
        hash == format!("fake${password}")
    }
}

pub struct FakeSigner;

impl AccessTokenSigner for FakeSigner {
    fn issue(&self, user: &User) -> AppResult<(String, i64)> {
        Ok((format!("{}|{}", user.id, user.role.as_str()), 900))
    }
    fn verify(&self, token: &str) -> AppResult<AccessClaims> {
        let (id, role) = token.split_once('|').ok_or_else(|| AppError::Unauthorized("bad token".into()))?;
        Ok(AccessClaims {
            user_id: id.parse().map_err(|_| AppError::Unauthorized("bad token".into()))?,
            role: Role::parse(role).ok_or_else(|| AppError::Unauthorized("bad token".into()))?,
        })
    }
}

#[derive(Default)]
pub struct MemUsers {
    pub users: Mutex<Vec<(User, String)>>,
}

impl MemUsers {
    pub fn set_active_sync(&self, id: Uuid, active: bool) {
        for (user, _) in self.users.lock().unwrap().iter_mut() {
            if user.id == id {
                user.is_active = active;
            }
        }
    }
}

#[async_trait]
impl UserRepository for MemUsers {
    async fn find_credentials_by_email(&self, email: &str) -> AppResult<Option<(User, String)>> {
        Ok(self.users.lock().unwrap().iter().find(|(u, _)| u.email == email).cloned())
    }
    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<User>> {
        Ok(self.users.lock().unwrap().iter().find(|(u, _)| u.id == id).map(|(u, _)| u.clone()))
    }
    async fn create(&self, new_user: NewUser) -> AppResult<User> {
        let mut users = self.users.lock().unwrap();
        if users.iter().any(|(u, _)| u.email == new_user.email) {
            return Err(AppError::Conflict("duplicate".into()));
        }
        let user = User {
            id: Uuid::new_v4(),
            email: new_user.email,
            full_name: new_user.full_name,
            role: new_user.role,
            is_active: true,
            created_at: Utc::now(),
        };
        users.push((user.clone(), new_user.password_hash));
        Ok(user)
    }
    async fn list(&self, query: &UserQuery) -> AppResult<Page<User>> {
        let items: Vec<User> = self
            .users
            .lock()
            .unwrap()
            .iter()
            .map(|(u, _)| u.clone())
            .filter(|u| query.role.is_none_or(|r| u.role == r))
            .filter(|u| query.q.as_deref().is_none_or(|q| u.email.contains(q) || u.full_name.contains(q)))
            .collect();
        Ok(paginate(items, query.page))
    }
    async fn set_active(&self, id: Uuid, active: bool) -> AppResult<Option<User>> {
        self.set_active_sync(id, active);
        self.find_by_id(id).await
    }
    async fn set_role(&self, id: Uuid, role: Role) -> AppResult<Option<User>> {
        for (user, _) in self.users.lock().unwrap().iter_mut() {
            if user.id == id {
                user.role = role;
            }
        }
        self.find_by_id(id).await
    }
}

#[derive(Default)]
pub struct MemTokens {
    pub records: Mutex<Vec<RefreshTokenRecord>>,
}

#[async_trait]
impl RefreshTokenRepository for MemTokens {
    async fn insert(&self, record: &RefreshTokenRecord) -> AppResult<()> {
        self.records.lock().unwrap().push(record.clone());
        Ok(())
    }
    async fn find_by_hash(&self, hash: &[u8]) -> AppResult<Option<RefreshTokenRecord>> {
        Ok(self.records.lock().unwrap().iter().find(|r| r.token_hash == hash).cloned())
    }
    async fn rotate(&self, old_id: Uuid, new: &RefreshTokenRecord) -> AppResult<bool> {
        let mut records = self.records.lock().unwrap();
        let Some(old) = records.iter_mut().find(|r| r.id == old_id && r.revoked_at.is_none()) else {
            return Ok(false);
        };
        old.revoked_at = Some(Utc::now());
        records.push(new.clone());
        Ok(true)
    }
    async fn revoke_family(&self, family_id: Uuid) -> AppResult<()> {
        for r in self.records.lock().unwrap().iter_mut().filter(|r| r.family_id == family_id) {
            r.revoked_at.get_or_insert_with(Utc::now);
        }
        Ok(())
    }
    async fn revoke_all_for_user(&self, user_id: Uuid) -> AppResult<()> {
        for r in self.records.lock().unwrap().iter_mut().filter(|r| r.user_id == user_id) {
            r.revoked_at.get_or_insert_with(Utc::now);
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ cache & audit & queue

#[derive(Default)]
pub struct MemCache {
    pub map: Mutex<HashMap<String, String>>,
    pub version: AtomicU64,
}

#[async_trait]
impl Cache for MemCache {
    async fn get(&self, key: &str) -> Option<String> {
        self.map.lock().unwrap().get(key).cloned()
    }
    async fn set(&self, key: &str, value: &str, _ttl_secs: u64) {
        self.map.lock().unwrap().insert(key.into(), value.into());
    }
    async fn catalog_version(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }
    async fn bump_catalog_version(&self) {
        self.version.fetch_add(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
pub struct MemAudit {
    pub entries: Mutex<Vec<AuditEntry>>,
}

#[async_trait]
impl AuditRepository for MemAudit {
    async fn record(&self, entry: &AuditEntry) -> AppResult<()> {
        self.entries.lock().unwrap().push(entry.clone());
        Ok(())
    }
    async fn list(&self, query: &AuditQuery) -> AppResult<Page<AuditLog>> {
        let logs = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .map(|e| AuditLog {
                id: Uuid::new_v4(),
                actor_id: e.actor_id,
                actor_email: "admin@test".into(),
                action: e.action.clone(),
                target_type: e.target_type.clone(),
                target_id: e.target_id.clone(),
                before: e.before.clone(),
                after: e.after.clone(),
                ip: e.ip.clone(),
                created_at: Utc::now(),
            })
            .collect();
        Ok(paginate(logs, query.page))
    }
}

#[derive(Default)]
pub struct MemQueue {
    pub jobs: Mutex<Vec<(Uuid, DateTime<Utc>)>>,
}

#[async_trait]
impl JobQueue for MemQueue {
    async fn enqueue_order_expiry(&self, order_id: Uuid, due_at: DateTime<Utc>) -> AppResult<()> {
        self.jobs.lock().unwrap().push((order_id, due_at));
        Ok(())
    }
}

pub struct FailingQueue;

#[async_trait]
impl JobQueue for FailingQueue {
    async fn enqueue_order_expiry(&self, _order_id: Uuid, _due_at: DateTime<Utc>) -> AppResult<()> {
        Err(AppError::Unavailable("redis down".into()))
    }
}

// ------------------------------------------------------------------ catalog

pub fn product_input() -> ProductInput {
    ProductInput {
        name: "Áo thun cotton".into(),
        description: "Áo thun 100% cotton".into(),
        category_id: Uuid::new_v4(),
        status: ProductStatus::Active,
        variants: vec![VariantInput { id: None, sku: "AT-M".into(), size: Some("M".into()), color: None, price_vnd: 149_000, stock: 10 }],
        images: vec![ProductImage { url: "/img/placeholder/fashion.svg".into(), alt: "Áo thun".into(), position: 0 }],
    }
}

fn detail_from_input(id: Uuid, seller_id: Uuid, slug: &str, input: &ProductInput) -> ProductDetail {
    let (min, max) = input.price_range();
    ProductDetail {
        summary: ProductSummary {
            id,
            slug: slug.into(),
            name: input.name.clone(),
            thumbnail_url: input.thumbnail(),
            min_price_vnd: min,
            max_price_vnd: max,
            rating_avg: 0.0,
            rating_count: 0,
            sold_count: 0,
            in_stock: input.variants.iter().any(|v| v.stock > 0),
        },
        description: input.description.clone(),
        status: input.status,
        category: Category { id: input.category_id, parent_id: None, name: "Thời trang".into(), slug: "thoi-trang".into() },
        seller_id,
        variants: input
            .variants
            .iter()
            .map(|v| Variant {
                id: v.id.unwrap_or_else(Uuid::new_v4),
                sku: v.sku.clone(),
                size: v.size.clone(),
                color: v.color.clone(),
                price_vnd: v.price_vnd,
                stock: v.stock,
            })
            .collect(),
        images: input.images.clone(),
    }
}

pub fn sample_product(seller_id: Uuid) -> ProductDetail {
    let id = Uuid::new_v4();
    let slug = format!("ao-thun-{}", &id.simple().to_string()[..6]);
    detail_from_input(id, seller_id, &slug, &product_input())
}

#[derive(Default)]
pub struct MemCatalog {
    pub categories: Mutex<Vec<Category>>,
    pub products: Mutex<Vec<ProductDetail>>,
    pub variants: Mutex<HashMap<Uuid, VariantInfo>>,
    pub search_calls: AtomicUsize,
}

#[async_trait]
impl CatalogRepository for MemCatalog {
    async fn list_categories(&self) -> AppResult<Vec<Category>> {
        Ok(self.categories.lock().unwrap().clone())
    }
    async fn create_category(&self, name: &str, slug: &str, parent_id: Option<Uuid>) -> AppResult<Category> {
        let mut categories = self.categories.lock().unwrap();
        if categories.iter().any(|c| c.slug == slug) {
            return Err(AppError::Conflict("duplicate".into()));
        }
        let category = Category { id: Uuid::new_v4(), parent_id, name: name.into(), slug: slug.into() };
        categories.push(category.clone());
        Ok(category)
    }
    async fn search(&self, query: &ProductQuery) -> AppResult<Page<ProductSummary>> {
        self.search_calls.fetch_add(1, Ordering::SeqCst);
        let items = self
            .products
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.status == ProductStatus::Active)
            .map(|p| p.summary.clone())
            .collect();
        Ok(paginate(items, query.page))
    }
    async fn find_by_slug(&self, slug: &str) -> AppResult<Option<ProductDetail>> {
        Ok(self.products.lock().unwrap().iter().find(|p| p.summary.slug == slug).cloned())
    }
    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<ProductDetail>> {
        Ok(self.products.lock().unwrap().iter().find(|p| p.summary.id == id).cloned())
    }
    async fn list_for_seller(&self, query: &SellerProductQuery) -> AppResult<Page<ProductDetail>> {
        let items = self
            .products
            .lock()
            .unwrap()
            .iter()
            .filter(|p| query.seller_id.is_none_or(|s| p.seller_id == s))
            .filter(|p| query.status.is_none_or(|s| p.status == s))
            .cloned()
            .collect();
        Ok(paginate(items, query.page))
    }
    async fn create_product(&self, actor_id: Uuid, slug: &str, input: &ProductInput) -> AppResult<ProductDetail> {
        let product = detail_from_input(Uuid::new_v4(), actor_id, slug, input);
        self.products.lock().unwrap().push(product.clone());
        Ok(product)
    }
    async fn update_product(&self, _actor_id: Uuid, product_id: Uuid, input: &ProductInput) -> AppResult<ProductDetail> {
        let mut products = self.products.lock().unwrap();
        let existing = products.iter_mut().find(|p| p.summary.id == product_id).ok_or_else(|| AppError::not_found("product"))?;
        *existing = detail_from_input(product_id, existing.seller_id, &existing.summary.slug.clone(), input);
        Ok(existing.clone())
    }
    async fn variant_info(&self, variant_id: Uuid) -> AppResult<Option<VariantInfo>> {
        Ok(self.variants.lock().unwrap().get(&variant_id).cloned())
    }
}

// ------------------------------------------------------------------ cart & addresses

#[derive(Default)]
pub struct MemCarts {
    /// (item id, user id, variant id, quantity)
    pub items: Mutex<Vec<(Uuid, Uuid, Uuid, i32)>>,
}

impl MemCarts {
    pub fn insert(&self, user_id: Uuid, variant_id: Uuid, quantity: i32) {
        self.items.lock().unwrap().push((Uuid::new_v4(), user_id, variant_id, quantity));
    }
}

#[async_trait]
impl CartRepository for MemCarts {
    async fn get(&self, user_id: Uuid) -> AppResult<Cart> {
        let items = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, u, _, _)| *u == user_id)
            .map(|(id, _, variant_id, qty)| CartItem {
                id: *id,
                variant_id: *variant_id,
                product_id: Uuid::nil(),
                product_name: "Sản phẩm".into(),
                product_slug: "san-pham".into(),
                thumbnail_url: None,
                size: None,
                color: None,
                quantity: *qty,
                unit_price_vnd: 100_000,
                line_total_vnd: 0,
                available_stock: 999,
            })
            .collect();
        Ok(Cart::from_items(items))
    }
    async fn item_variant(&self, user_id: Uuid, item_id: Uuid) -> AppResult<Option<Uuid>> {
        Ok(self.items.lock().unwrap().iter().find(|(id, u, _, _)| *id == item_id && *u == user_id).map(|(_, _, v, _)| *v))
    }
    async fn quantity_of(&self, user_id: Uuid, variant_id: Uuid) -> AppResult<i32> {
        Ok(self.items.lock().unwrap().iter().filter(|(_, u, v, _)| *u == user_id && *v == variant_id).map(|i| i.3).sum())
    }
    async fn add(&self, user_id: Uuid, variant_id: Uuid, quantity: i32) -> AppResult<()> {
        let mut items = self.items.lock().unwrap();
        match items.iter_mut().find(|(_, u, v, _)| *u == user_id && *v == variant_id) {
            Some(item) => item.3 += quantity,
            None => items.push((Uuid::new_v4(), user_id, variant_id, quantity)),
        }
        Ok(())
    }
    async fn set_quantity(&self, user_id: Uuid, item_id: Uuid, quantity: i32) -> AppResult<bool> {
        let mut items = self.items.lock().unwrap();
        match items.iter_mut().find(|(id, u, _, _)| *id == item_id && *u == user_id) {
            Some(item) => {
                item.3 = quantity;
                Ok(true)
            }
            None => Ok(false),
        }
    }
    async fn remove(&self, user_id: Uuid, item_id: Uuid) -> AppResult<bool> {
        let mut items = self.items.lock().unwrap();
        let before = items.len();
        items.retain(|(id, u, _, _)| !(*id == item_id && *u == user_id));
        Ok(items.len() != before)
    }
}

pub fn address_input() -> AddressInput {
    AddressInput {
        recipient_name: "Nguyễn An".into(),
        phone: "0901234567".into(),
        line1: "12 Lý Thường Kiệt".into(),
        ward: "Phường 7".into(),
        district: "Quận 10".into(),
        province: "TP. Hồ Chí Minh".into(),
        is_default: false,
    }
}

pub fn sample_address(province: &str) -> Address {
    Address {
        id: Uuid::new_v4(),
        recipient_name: "Nguyễn An".into(),
        phone: "0901234567".into(),
        line1: "12 Lý Thường Kiệt".into(),
        ward: "Phường 7".into(),
        district: "Quận 10".into(),
        province: province.into(),
        is_default: true,
    }
}

#[derive(Default)]
pub struct MemAddresses {
    pub rows: Mutex<Vec<(Uuid, Address)>>,
}

impl MemAddresses {
    pub fn insert(&self, user_id: Uuid, address: Address) -> Address {
        self.rows.lock().unwrap().push((user_id, address.clone()));
        address
    }
}

fn address_from(id: Uuid, input: &AddressInput) -> Address {
    Address {
        id,
        recipient_name: input.recipient_name.clone(),
        phone: input.phone.clone(),
        line1: input.line1.clone(),
        ward: input.ward.clone(),
        district: input.district.clone(),
        province: input.province.clone(),
        is_default: input.is_default,
    }
}

#[async_trait]
impl AddressRepository for MemAddresses {
    async fn list(&self, user_id: Uuid) -> AppResult<Vec<Address>> {
        Ok(self.rows.lock().unwrap().iter().filter(|(u, _)| *u == user_id).map(|(_, a)| a.clone()).collect())
    }
    async fn get(&self, user_id: Uuid, id: Uuid) -> AppResult<Option<Address>> {
        Ok(self.rows.lock().unwrap().iter().find(|(u, a)| *u == user_id && a.id == id).map(|(_, a)| a.clone()))
    }
    async fn create(&self, user_id: Uuid, input: &AddressInput) -> AppResult<Address> {
        Ok(self.insert(user_id, address_from(Uuid::new_v4(), input)))
    }
    async fn update(&self, user_id: Uuid, id: Uuid, input: &AddressInput) -> AppResult<Option<Address>> {
        let mut rows = self.rows.lock().unwrap();
        Ok(rows.iter_mut().find(|(u, a)| *u == user_id && a.id == id).map(|(_, a)| {
            *a = address_from(id, input);
            a.clone()
        }))
    }
    async fn delete(&self, user_id: Uuid, id: Uuid) -> AppResult<bool> {
        let mut rows = self.rows.lock().unwrap();
        let before = rows.len();
        rows.retain(|(u, a)| !(*u == user_id && a.id == id));
        Ok(rows.len() != before)
    }
}

// ------------------------------------------------------------------ orders & coupons

pub fn sample_order(buyer_id: Uuid, seller_id: Uuid, status: OrderStatus) -> Order {
    Order {
        id: Uuid::new_v4(),
        code: "DH20261211-TEST000001".into(),
        buyer_id,
        status,
        items: vec![OrderItem {
            variant_id: Uuid::new_v4(),
            product_id: Uuid::new_v4(),
            seller_id,
            product_name: "Áo thun".into(),
            sku: "AT-M".into(),
            size: Some("M".into()),
            color: None,
            quantity: 1,
            unit_price_vnd: 149_000,
            line_total_vnd: 149_000,
        }],
        subtotal_vnd: 149_000,
        discount_vnd: 0,
        shipping_fee_vnd: 30_000,
        total_vnd: 179_000,
        coupon_code: None,
        shipping_address: sample_address("Hà Nội"),
        events: vec![],
        expires_at: None,
        created_at: Utc::now(),
    }
}

#[derive(Default)]
pub struct MemOrders {
    pub orders: Mutex<Vec<Order>>,
    pub expired: Mutex<Vec<Uuid>>,
}

#[async_trait]
impl OrderRepository for MemOrders {
    async fn place_order(&self, cmd: &PlaceOrder) -> AppResult<Order> {
        let mut order = sample_order(cmd.buyer_id, Uuid::new_v4(), OrderStatus::Pending);
        order.id = cmd.order_id;
        order.shipping_address = cmd.address.clone();
        order.expires_at = Some(cmd.expires_at);
        self.orders.lock().unwrap().push(order.clone());
        Ok(order)
    }
    async fn find(&self, id: Uuid) -> AppResult<Option<Order>> {
        Ok(self.orders.lock().unwrap().iter().find(|o| o.id == id).cloned())
    }
    async fn list(&self, filter: &OrderFilter) -> AppResult<Page<Order>> {
        let items = self
            .orders
            .lock()
            .unwrap()
            .iter()
            .filter(|o| filter.buyer_id.is_none_or(|b| o.buyer_id == b))
            .filter(|o| filter.seller_id.is_none_or(|s| o.involves_seller(s)))
            .filter(|o| filter.status.is_none_or(|s| o.status == s))
            .cloned()
            .collect();
        Ok(paginate(items, filter.page))
    }
    async fn transition(&self, cmd: &TransitionCmd) -> AppResult<Order> {
        let mut orders = self.orders.lock().unwrap();
        let order = orders.iter_mut().find(|o| o.id == cmd.order_id).ok_or_else(|| AppError::not_found("order"))?;
        if cmd.buyer_guard.is_some_and(|b| order.buyer_id != b) {
            return Err(AppError::not_found("order"));
        }
        if cmd.seller_guard.is_some_and(|s| !order.items.iter().all(|i| i.seller_id == s)) {
            return Err(AppError::forbidden());
        }
        if !cmd.allowed_from.contains(&order.status) {
            return Err(AppError::InvalidTransition { from: order.status.as_str().into(), to: cmd.to.as_str().into() });
        }
        ensure_transition(order.status, cmd.to)?;
        order.events.push(OrderEvent {
            event_type: cmd.event_type.clone(),
            from_status: Some(order.status),
            to_status: Some(cmd.to),
            actor_id: cmd.actor_id,
            note: cmd.note.clone(),
            created_at: Utc::now(),
        });
        order.status = cmd.to;
        Ok(order.clone())
    }
    async fn shipping_rules(&self) -> AppResult<ShippingRules> {
        Ok(ShippingRules { metro_fee_vnd: 30_000, other_fee_vnd: 50_000, free_over_vnd: 500_000 })
    }
    async fn expired_pending(&self, _now: DateTime<Utc>, _limit: i64) -> AppResult<Vec<Uuid>> {
        Ok(self.expired.lock().unwrap().clone())
    }
    async fn dashboard(&self, _now: DateTime<Utc>) -> AppResult<Dashboard> {
        Ok(Dashboard {
            orders_by_status: Default::default(),
            revenue_today_vnd: 0,
            revenue_7d_vnd: 0,
            revenue_30d_vnd: 0,
            low_stock: vec![],
        })
    }
}

pub fn sample_coupon(code: &str) -> Coupon {
    Coupon {
        id: Uuid::new_v4(),
        code: code.into(),
        kind: CouponKind::Percent,
        value: 10,
        min_order_vnd: 0,
        max_discount_vnd: None,
        starts_at: None,
        ends_at: None,
        usage_limit: None,
        used_count: 0,
        is_active: true,
    }
}

#[derive(Default)]
pub struct MemCoupons {
    pub coupons: Mutex<Vec<Coupon>>,
}

#[async_trait]
impl CouponRepository for MemCoupons {
    async fn find_by_code(&self, code: &str) -> AppResult<Option<Coupon>> {
        Ok(self.coupons.lock().unwrap().iter().find(|c| c.code == code).cloned())
    }
    async fn list(&self) -> AppResult<Vec<Coupon>> {
        Ok(self.coupons.lock().unwrap().clone())
    }
    async fn create(&self, input: &CouponInput) -> AppResult<Coupon> {
        let mut coupons = self.coupons.lock().unwrap();
        if coupons.iter().any(|c| c.code == input.code) {
            return Err(AppError::Conflict("duplicate".into()));
        }
        let coupon = Coupon {
            id: Uuid::new_v4(),
            code: input.code.clone(),
            kind: input.kind,
            value: input.value,
            min_order_vnd: input.min_order_vnd,
            max_discount_vnd: input.max_discount_vnd,
            starts_at: input.starts_at,
            ends_at: input.ends_at,
            usage_limit: input.usage_limit,
            used_count: 0,
            is_active: true,
        };
        coupons.push(coupon.clone());
        Ok(coupon)
    }
}

// ------------------------------------------------------------------ payments & reviews

#[derive(Default)]
pub struct MemPayments {
    pub payments: Mutex<Vec<PaymentRecord>>,
    pub applied: Mutex<Vec<String>>,
}

#[async_trait]
impl PaymentRepository for MemPayments {
    async fn create_payment(&self, order_id: Uuid, provider: &str, amount_vnd: i64) -> AppResult<Uuid> {
        let id = Uuid::new_v4();
        self.payments.lock().unwrap().push(PaymentRecord { id, order_id, provider: provider.into(), amount_vnd });
        Ok(id)
    }
    async fn find_payment(&self, id: Uuid) -> AppResult<Option<PaymentRecord>> {
        Ok(self.payments.lock().unwrap().iter().find(|p| p.id == id).cloned())
    }
    async fn apply_webhook(&self, _provider: &str, event: &WebhookEvent) -> AppResult<WebhookOutcome> {
        let payment_id = event.payment_id.ok_or_else(|| AppError::not_found("payment"))?;
        let payment = self.find_payment(payment_id).await?.ok_or_else(|| AppError::not_found("payment"))?;
        let mut applied = self.applied.lock().unwrap();
        if applied.contains(&event.provider_event_id) {
            return Ok(WebhookOutcome::Duplicate);
        }
        applied.push(event.provider_event_id.clone());
        Ok(match event.kind {
            WebhookKind::Succeeded => WebhookOutcome::Paid { order_id: payment.order_id },
            WebhookKind::Failed => WebhookOutcome::Failed { order_id: payment.order_id },
            WebhookKind::Ignored => WebhookOutcome::Ignored,
        })
    }
}

/// Test gateway: the "signature" is the header `x-test-signature: ok`.
pub struct StubGateway;

pub fn signed_stub_webhook(event_id: &str, payment_id: Uuid, status: &str, amount_vnd: i64) -> (HeaderPairs, Vec<u8>) {
    let body = json!({ "event_id": event_id, "payment_id": payment_id, "status": status, "amount_vnd": amount_vnd });
    let mut headers = HeaderPairs::new();
    headers.insert("x-test-signature".into(), "ok".into());
    (headers, serde_json::to_vec(&body).unwrap())
}

#[async_trait]
impl PaymentGateway for StubGateway {
    fn provider(&self) -> &'static str {
        "fake"
    }
    async fn create_checkout(&self, request: &PaymentRequest) -> AppResult<String> {
        Ok(format!("https://pay.test/{}", request.payment_id))
    }
    fn verify_webhook(&self, headers: &HeaderPairs, _query: &str, body: &[u8]) -> AppResult<WebhookEvent> {
        if headers.get("x-test-signature").map(String::as_str) != Some("ok") {
            return Err(AppError::InvalidSignature);
        }
        let payload: Value = serde_json::from_slice(body).map_err(|_| AppError::InvalidSignature)?;
        let kind = match payload["status"].as_str() {
            Some("succeeded") => WebhookKind::Succeeded,
            Some("failed") => WebhookKind::Failed,
            _ => WebhookKind::Ignored,
        };
        Ok(WebhookEvent {
            provider_event_id: payload["event_id"].as_str().unwrap_or_default().into(),
            payment_id: payload["payment_id"].as_str().and_then(|s| s.parse().ok()),
            kind,
            amount_vnd: payload["amount_vnd"].as_i64().unwrap_or_default(),
            payload,
        })
    }
    fn simulate_completion(&self, payment_id: Uuid, amount_vnd: i64, success: bool) -> Option<(HeaderPairs, Vec<u8>)> {
        let status = if success { "succeeded" } else { "failed" };
        Some(signed_stub_webhook(&format!("fake_{payment_id}"), payment_id, status, amount_vnd))
    }
}

#[derive(Default)]
pub struct MemReviews {
    pub delivered: Mutex<Vec<(Uuid, Uuid)>>,
    pub reviews: Mutex<Vec<Review>>,
}

#[async_trait]
impl ReviewRepository for MemReviews {
    async fn has_delivered_purchase(&self, user_id: Uuid, product_id: Uuid) -> AppResult<bool> {
        Ok(self.delivered.lock().unwrap().contains(&(user_id, product_id)))
    }
    async fn create(&self, user_id: Uuid, product_id: Uuid, input: &ReviewInput) -> AppResult<Review> {
        let mut reviews = self.reviews.lock().unwrap();
        if reviews.iter().any(|r| r.user_id == user_id && r.product_id == product_id) {
            return Err(AppError::Conflict("duplicate".into()));
        }
        let review = Review {
            id: Uuid::new_v4(),
            product_id,
            user_id,
            user_name: "Người mua".into(),
            rating: input.rating,
            content: input.content.clone(),
            created_at: Utc::now(),
        };
        reviews.push(review.clone());
        Ok(review)
    }
    async fn list(&self, product_id: Uuid, page: PageRequest) -> AppResult<Page<Review>> {
        let items = self.reviews.lock().unwrap().iter().filter(|r| r.product_id == product_id).cloned().collect();
        Ok(paginate(items, page))
    }
}
