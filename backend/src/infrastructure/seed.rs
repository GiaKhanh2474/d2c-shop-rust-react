//! Idempotent seed data (A-15, ASSETS.md). Runs at startup under a PostgreSQL advisory lock, so
//! concurrent replicas seed at most once. Passwords come only from the environment.
//!
//! Images are generated placeholder SVGs served by the frontend at `/img/placeholder/{slug}.svg`.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::domain::catalog::slugify;
use crate::domain::ports::PasswordHasher;
use crate::domain::user::{normalize_email, Role};

const SEED_LOCK_KEY: i64 = 0x004D_414D_5345_4544; // "MAMSEED"

#[derive(Debug, Clone)]
pub struct SeedConfig {
    pub admin_email: Option<String>,
    pub admin_password: Option<String>,
    pub demo_data: bool,
    pub demo_password: Option<String>,
    pub bulk_products: u32,
}

/// (child slug, child name, noun used by bulk product names)
type ChildCategory = (&'static str, &'static str, &'static str);

/// (parent slug, parent name, children)
const CATEGORIES: &[(&str, &str, &[ChildCategory])] = &[
    (
        "thoi-trang-nam",
        "Thời trang nam",
        &[("ao-thun-nam", "Áo thun nam", "Áo thun"), ("ao-so-mi-nam", "Áo sơ mi nam", "Áo sơ mi"), ("quan-nam", "Quần nam", "Quần")],
    ),
    ("thoi-trang-nu", "Thời trang nữ", &[("ao-nu", "Áo nữ", "Áo kiểu"), ("vay-dam", "Váy đầm", "Váy")]),
    ("giay-dep", "Giày dép", &[("giay-the-thao", "Giày thể thao", "Giày"), ("dep-sandal", "Dép & sandal", "Dép")]),
    ("phu-kien", "Phụ kiện", &[("tui-xach", "Túi xách", "Túi"), ("mu-non", "Mũ nón", "Mũ")]),
    ("nha-cua", "Nhà cửa & đời sống", &[("do-gia-dung", "Đồ gia dụng", "Hộp"), ("trang-tri", "Trang trí", "Đèn")]),
];

struct DemoProduct {
    category: &'static str,
    name: &'static str,
    description: &'static str,
    base_price: i64,
    sizes: &'static [&'static str],
    colors: &'static [&'static str],
}

const NO_SIZE: &[&str] = &[];
const CLOTHES: &[&str] = &["S", "M", "L", "XL"];
const SHOES: &[&str] = &["39", "40", "41", "42"];

const DEMO_PRODUCTS: &[DemoProduct] = &[
    DemoProduct { category: "ao-thun-nam", name: "Áo thun cotton cổ tròn Mầm Basic", description: "Áo thun 100% cotton 220gsm, thấm hút tốt, form suông dễ phối đồ.", base_price: 159_000, sizes: CLOTHES, colors: &["Trắng", "Đen", "Xanh rêu"] },
    DemoProduct { category: "ao-thun-nam", name: "Áo polo pique thoáng khí", description: "Vải pique co giãn 4 chiều, cổ bẻ đứng form, phù hợp đi làm và đi chơi.", base_price: 249_000, sizes: CLOTHES, colors: &["Xanh navy", "Trắng"] },
    DemoProduct { category: "ao-so-mi-nam", name: "Áo sơ mi Oxford dài tay", description: "Sơ mi Oxford dày dặn, ít nhăn, đường may chắc chắn.", base_price: 329_000, sizes: CLOTHES, colors: &["Xanh nhạt", "Trắng"] },
    DemoProduct { category: "ao-so-mi-nam", name: "Áo sơ mi linen ngắn tay", description: "Chất liệu linen pha cotton mát mẻ cho mùa hè.", base_price: 289_000, sizes: CLOTHES, colors: &["Be", "Xanh lá nhạt"] },
    DemoProduct { category: "quan-nam", name: "Quần kaki ống đứng", description: "Kaki co giãn nhẹ, cạp vừa, dễ phối với sơ mi và áo thun.", base_price: 359_000, sizes: &["29", "30", "31", "32"], colors: &["Be", "Đen"] },
    DemoProduct { category: "quan-nam", name: "Quần short thể thao nhanh khô", description: "Vải dù siêu nhẹ, có lớp lót, túi khóa kéo tiện lợi.", base_price: 189_000, sizes: CLOTHES, colors: &["Đen", "Xám"] },
    DemoProduct { category: "ao-nu", name: "Áo blouse cổ nơ", description: "Áo blouse voan lụa mềm, cổ thắt nơ thanh lịch.", base_price: 279_000, sizes: &["S", "M", "L"], colors: &["Trắng kem", "Hồng phấn"] },
    DemoProduct { category: "ao-nu", name: "Áo len mỏng dệt kim", description: "Len dệt kim mỏng nhẹ, giữ ấm vừa phải cho mùa thu.", base_price: 319_000, sizes: &["S", "M", "L"], colors: &["Nâu", "Xám tro"] },
    DemoProduct { category: "vay-dam", name: "Váy midi hoa nhí", description: "Váy midi chất liệu lụa, họa tiết hoa nhí nữ tính.", base_price: 399_000, sizes: &["S", "M", "L"], colors: &["Xanh", "Vàng"] },
    DemoProduct { category: "vay-dam", name: "Đầm suông công sở", description: "Đầm suông dáng chữ A, vải tuyết mưa đứng form.", base_price: 449_000, sizes: &["S", "M", "L"], colors: &["Đen", "Đỏ đô"] },
    DemoProduct { category: "giay-the-thao", name: "Giày chạy bộ đế êm Mầm Run", description: "Đế EVA đàn hồi, thân lưới thoáng khí, nhẹ chỉ 250g.", base_price: 890_000, sizes: SHOES, colors: &["Trắng", "Đen"] },
    DemoProduct { category: "giay-the-thao", name: "Giày sneaker canvas cổ thấp", description: "Canvas dày, đế cao su lưu hóa bám đường.", base_price: 459_000, sizes: SHOES, colors: &["Trắng", "Xanh navy"] },
    DemoProduct { category: "dep-sandal", name: "Dép quai ngang đế mềm", description: "Đế xốp nguyên khối chống trơn trượt, đi trong nhà và ngoài trời.", base_price: 129_000, sizes: SHOES, colors: &["Đen", "Xám"] },
    DemoProduct { category: "dep-sandal", name: "Sandal quai dù", description: "Quai dù bản to, khóa dán điều chỉnh, phù hợp đi du lịch.", base_price: 239_000, sizes: SHOES, colors: &["Đen", "Rêu"] },
    DemoProduct { category: "tui-xach", name: "Túi tote canvas in chữ", description: "Túi tote canvas 12oz, ngăn trong có khóa kéo.", base_price: 169_000, sizes: NO_SIZE, colors: &["Mộc", "Đen"] },
    DemoProduct { category: "tui-xach", name: "Ba lô laptop chống nước 15.6 inch", description: "Ngăn chống sốc cho laptop, vải phủ chống nước nhẹ.", base_price: 549_000, sizes: NO_SIZE, colors: &["Đen", "Xám"] },
    DemoProduct { category: "mu-non", name: "Mũ lưỡi trai kaki", description: "Mũ kaki cotton, khóa điều chỉnh phía sau.", base_price: 119_000, sizes: NO_SIZE, colors: &["Be", "Đen", "Xanh navy"] },
    DemoProduct { category: "mu-non", name: "Mũ bucket hai mặt", description: "Đội được cả hai mặt, chất liệu cotton thoáng mát.", base_price: 149_000, sizes: NO_SIZE, colors: &["Đen/Trắng", "Be/Nâu"] },
    DemoProduct { category: "do-gia-dung", name: "Bộ hộp đựng thực phẩm thủy tinh 3 món", description: "Thủy tinh chịu nhiệt, nắp khóa 4 cạnh kín hơi, dùng được lò vi sóng.", base_price: 259_000, sizes: NO_SIZE, colors: &["Trong suốt"] },
    DemoProduct { category: "do-gia-dung", name: "Bình giữ nhiệt inox 500ml", description: "Inox 304 hai lớp, giữ nóng 12 giờ, giữ lạnh 24 giờ.", base_price: 199_000, sizes: NO_SIZE, colors: &["Trắng", "Xanh rêu", "Hồng"] },
    DemoProduct { category: "trang-tri", name: "Đèn ngủ gỗ để bàn", description: "Thân gỗ tự nhiên, ánh sáng vàng ấm, bóng LED tiết kiệm điện.", base_price: 329_000, sizes: NO_SIZE, colors: &["Gỗ sồi"] },
    DemoProduct { category: "trang-tri", name: "Chậu cây gốm men mini", description: "Chậu gốm men thủ công, có lỗ thoát nước và đĩa lót.", base_price: 89_000, sizes: NO_SIZE, colors: &["Trắng", "Xanh ngọc"] },
];

const ADJECTIVES: &[&str] = &["Cơ bản", "Cao cấp", "Năng động", "Thanh lịch", "Tối giản", "Cổ điển", "Hiện đại", "Bền bỉ"];

/// Seeds everything that is configured and not yet present. Safe to run on every start.
pub async fn run(pool: &PgPool, hasher: &dyn PasswordHasher, cfg: &SeedConfig) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(SEED_LOCK_KEY).execute(&mut *tx).await?;

    if let (Some(email), Some(password)) = (&cfg.admin_email, &cfg.admin_password) {
        let email = normalize_email(email).map_err(|e| anyhow::anyhow!("SEED_ADMIN_EMAIL: {e}"))?;
        ensure_user(&mut tx, hasher, &email, password, "Quản trị viên", Role::Admin).await?;
    }

    if cfg.demo_data {
        match &cfg.demo_password {
            Some(password) => seed_demo(&mut tx, hasher, password, cfg.bulk_products).await?,
            None => tracing::warn!("SEED_DEMO_DATA is set but SEED_DEMO_PASSWORD is missing; skipping demo data"),
        }
    }

    tx.commit().await?;
    Ok(())
}

async fn ensure_user(
    conn: &mut PgConnection,
    hasher: &dyn PasswordHasher,
    email: &str,
    password: &str,
    full_name: &str,
    role: Role,
) -> anyhow::Result<Uuid> {
    if let Some((id,)) = sqlx::query_as::<_, (Uuid,)>("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(&mut *conn)
        .await?
    {
        return Ok(id);
    }
    let hash = hasher.hash(password).map_err(|e| anyhow::anyhow!("hashing seed password: {e}"))?;
    let (id,): (Uuid,) =
        sqlx::query_as("INSERT INTO users (email, password_hash, full_name, role) VALUES ($1, $2, $3, $4) RETURNING id")
            .bind(email)
            .bind(hash)
            .bind(full_name)
            .bind(role.as_str())
            .fetch_one(&mut *conn)
            .await?;
    tracing::info!(email, role = role.as_str(), "seeded user");
    Ok(id)
}

async fn seed_demo(conn: &mut PgConnection, hasher: &dyn PasswordHasher, password: &str, bulk: u32) -> anyhow::Result<()> {
    let seller = ensure_user(conn, hasher, "seller@example.com", password, "Cửa hàng Mầm", Role::Seller).await?;
    let seller2 = ensure_user(conn, hasher, "seller2@example.com", password, "Xưởng Nhà Mầm", Role::Seller).await?;
    let buyer = ensure_user(conn, hasher, "buyer@example.com", password, "Nguyễn Văn An", Role::Buyer).await?;
    ensure_user(conn, hasher, "buyer2@example.com", password, "Trần Thị Bình", Role::Buyer).await?;

    sqlx::query(
        "INSERT INTO addresses (user_id, recipient_name, phone, line1, ward, district, province, is_default) \
         SELECT $1, 'Nguyễn Văn An', '0901234567', '12 Nguyễn Huệ', 'Phường Bến Nghé', 'Quận 1', 'TP. Hồ Chí Minh', TRUE \
         WHERE NOT EXISTS (SELECT 1 FROM addresses WHERE user_id = $1)",
    )
    .bind(buyer)
    .execute(&mut *conn)
    .await?;

    sqlx::query(
        "INSERT INTO coupons (code, kind, value, min_order_vnd, max_discount_vnd) VALUES \
         ('WELCOME10', 'PERCENT', 10, 200000, 100000), ('GIAM30K', 'FIXED', 30000, 300000, NULL) \
         ON CONFLICT (code) DO NOTHING",
    )
    .execute(&mut *conn)
    .await?;

    let (has_categories,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM categories)").fetch_one(&mut *conn).await?;
    if !has_categories {
        for (parent_slug, parent_name, children) in CATEGORIES {
            let (parent_id,): (Uuid,) = sqlx::query_as("INSERT INTO categories (name, slug) VALUES ($1, $2) RETURNING id")
                .bind(parent_name)
                .bind(parent_slug)
                .fetch_one(&mut *conn)
                .await?;
            for (slug, name, _) in *children {
                sqlx::query("INSERT INTO categories (name, slug, parent_id) VALUES ($1, $2, $3)")
                    .bind(name)
                    .bind(slug)
                    .bind(parent_id)
                    .execute(&mut *conn)
                    .await?;
            }
        }
        for (i, product) in DEMO_PRODUCTS.iter().enumerate() {
            let owner = if product.category == "do-gia-dung" || product.category == "trang-tri" { seller2 } else { seller };
            insert_demo_product(conn, owner, i, product).await?;
        }
        tracing::info!(count = DEMO_PRODUCTS.len(), "seeded demo catalog");
    }

    let (bulk_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM products WHERE slug LIKE 'mau-%'").fetch_one(&mut *conn).await?;
    if bulk > 0 && bulk_count == 0 {
        seed_bulk(conn, seller, bulk).await?;
        tracing::info!(count = bulk, "seeded bulk products for load testing");
    }

    // Opening stock for every variant that has no ledger entry yet (FR-062).
    sqlx::query(
        "INSERT INTO inventory_movements (variant_id, actor_id, delta, reason) \
         SELECT v.id, p.seller_id, v.stock, 'INITIAL' FROM product_variants v JOIN products p ON p.id = v.product_id \
         WHERE v.stock > 0 AND NOT EXISTS (SELECT 1 FROM inventory_movements m WHERE m.variant_id = v.id)",
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_demo_product(conn: &mut PgConnection, seller: Uuid, index: usize, p: &DemoProduct) -> anyhow::Result<()> {
    let (category_id,): (Uuid,) =
        sqlx::query_as("SELECT id FROM categories WHERE slug = $1").bind(p.category).fetch_one(&mut *conn).await?;
    let image = format!("/img/placeholder/{}.svg", p.category);
    let sizes: Vec<Option<&str>> = if p.sizes.is_empty() { vec![None] } else { p.sizes.iter().map(|s| Some(*s)).collect() };
    let mut variants = Vec::new();
    for (ci, color) in p.colors.iter().enumerate() {
        for (si, size) in sizes.iter().enumerate() {
            // Larger sizes cost a little more; stock varies so some variants run low.
            let price = p.base_price + if si >= 3 { 20_000 } else { 0 };
            let stock = 5 + ((index * 7 + ci * 11 + si * 13) % 60) as i32;
            variants.push((format!("MAM-{:03}-{}{}", index + 1, ci + 1, si + 1), *size, *color, price, stock));
        }
    }
    let min = variants.iter().map(|v| v.3).min().unwrap_or(0);
    let max = variants.iter().map(|v| v.3).max().unwrap_or(0);
    let rating = [4.5, 4.8, 4.2, 5.0, 3.9, 4.6][index % 6];
    let (product_id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO products (seller_id, category_id, name, slug, description, status, thumbnail_url, min_price_vnd, \
         max_price_vnd, rating_avg, rating_count, sold_count, created_at) \
         VALUES ($1, $2, $3, $4, $5, 'ACTIVE', $6, $7, $8, $9::numeric, $10, $11, now() - make_interval(hours => $12)) \
         RETURNING id",
    )
    .bind(seller)
    .bind(category_id)
    .bind(p.name)
    .bind(slugify(p.name))
    .bind(p.description)
    .bind(&image)
    .bind(min)
    .bind(max)
    .bind(rating)
    .bind((index * 13 % 90) as i32 + 3)
    .bind((index * 37 % 400) as i32 + 10)
    .bind(index as i32)
    .fetch_one(&mut *conn)
    .await?;
    for (sku, size, color, price, stock) in variants {
        sqlx::query(
            "INSERT INTO product_variants (product_id, sku, size, color, price_vnd, stock) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(product_id)
        .bind(sku)
        .bind(size)
        .bind(color)
        .bind(price)
        .bind(stock)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query("INSERT INTO product_images (product_id, url, alt, position) VALUES ($1, $2, $3, 0)")
        .bind(product_id)
        .bind(&image)
        .bind(p.name)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Set-based generation of `count` products (3 variants each) for the k6 load test (NFR-015).
async fn seed_bulk(conn: &mut PgConnection, seller: Uuid, count: u32) -> anyhow::Result<()> {
    let mut slugs = Vec::new();
    let mut nouns = Vec::new();
    for (_, _, children) in CATEGORIES {
        for (slug, _, noun) in *children {
            slugs.push(slug.to_string());
            nouns.push(noun.to_string());
        }
    }
    let adjectives: Vec<String> = ADJECTIVES.iter().map(|s| s.to_string()).collect();
    sqlx::query(
        "INSERT INTO products (seller_id, category_id, name, slug, description, status, thumbnail_url, rating_avg, \
           rating_count, sold_count, created_at) \
         SELECT $2, c.id, \
           $4[(g % cardinality($4)) + 1] || ' ' || $5[(g % cardinality($5)) + 1] || ' mẫu ' || g, \
           'mau-' || g, \
           'Sản phẩm mẫu số ' || g || ' dùng cho dữ liệu thử nghiệm và kiểm thử tải.', \
           'ACTIVE', '/img/placeholder/' || $3[(g % cardinality($3)) + 1] || '.svg', \
           (3 + (g % 20) / 10.0)::numeric(3, 2), g % 120, (g * 7) % 900, \
           now() - make_interval(mins => g + 1000) \
         FROM generate_series(1, $1) AS g \
         JOIN categories c ON c.slug = $3[(g % cardinality($3)) + 1]",
    )
    .bind(count as i32)
    .bind(seller)
    .bind(&slugs)
    .bind(&adjectives)
    .bind(&nouns)
    .execute(&mut *conn)
    .await?;

    sqlx::query(
        "INSERT INTO product_variants (product_id, sku, size, color, price_vnd, stock) \
         SELECT p.id, 'MAU-' || replace(p.id::text, '-', '') || '-' || s.size, s.size, 'Đen', \
           (49 + abs(hashtext(p.slug)) % 150) * 1000 + s.extra, 10 + abs(hashtext(p.slug || s.size)) % 90 \
         FROM products p CROSS JOIN (VALUES ('S', 0), ('M', 0), ('L', 20000)) AS s(size, extra) \
         WHERE p.slug LIKE 'mau-%'",
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query(
        "UPDATE products p SET min_price_vnd = s.mn, max_price_vnd = s.mx \
         FROM (SELECT product_id, MIN(price_vnd) AS mn, MAX(price_vnd) AS mx FROM product_variants GROUP BY product_id) s \
         WHERE s.product_id = p.id AND p.slug LIKE 'mau-%'",
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query(
        "INSERT INTO product_images (product_id, url, alt, position) \
         SELECT id, thumbnail_url, name, 0 FROM products WHERE slug LIKE 'mau-%'",
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::catalog::is_valid_slug;

    #[test]
    fn demo_catalog_is_consistent() {
        let children: Vec<&str> = CATEGORIES.iter().flat_map(|(_, _, c)| c.iter().map(|(s, _, _)| *s)).collect();
        let mut slugs = std::collections::HashSet::new();
        for p in DEMO_PRODUCTS {
            assert!(children.contains(&p.category), "unknown category {}", p.category);
            assert_eq!(p.base_price % 1000, 0, "VND prices are whole thousands");
            assert!(!p.colors.is_empty());
            let slug = slugify(p.name);
            assert!(is_valid_slug(&slug), "{slug}");
            assert!(slugs.insert(slug), "duplicate slug for {}", p.name);
        }
        for (parent, _, kids) in CATEGORIES {
            assert!(is_valid_slug(parent));
            assert!(kids.iter().all(|(s, _, _)| is_valid_slug(s)));
        }
    }
}
