# Sitemap and user flows

## Sitemap

```mermaid
flowchart TB
  root[/ Trang chủ/] --> search[/search?q=&category=... Kết quả tìm kiếm/]
  root --> cat[/c/:slug Danh mục/]
  root --> pdp[/p/:slug Chi tiết sản phẩm/]
  root --> login[/login Đăng nhập/]
  root --> register[/register Đăng ký/]
  root --> cart[/cart Giỏ hàng — BUYER/]
  cart --> checkout[/checkout Thanh toán — BUYER/]
  checkout --> payres[/orders/:id?payment=success|fail Kết quả/]
  root --> account[/account Tài khoản/]
  account --> orders[/account/orders Đơn mua/]
  orders --> order[/account/orders/:id Chi tiết đơn/]
  account --> addresses[/account/addresses Sổ địa chỉ/]
  root --> seller[/seller Kênh người bán — SELLER, ADMIN/]
  seller --> sprod[/seller/products/]
  sprod --> sedit[/seller/products/new · /seller/products/:id/]
  seller --> sorders[/seller/orders/]
  root --> admin[/admin Quản trị — ADMIN/]
  admin --> adash[/admin Dashboard/]
  admin --> aprod[/admin/products/]
  admin --> aorders[/admin/orders/]
  admin --> ausers[/admin/users/]
  admin --> aaudit[/admin/audit-logs/]
  admin --> acoupons[/admin/coupons/]
  admin --> acats[/admin/categories/]
  root --> nf[/* 404/]
  root --> forbidden[/403/]
```

Route guards: `/cart`, `/checkout`, `/account/*` require login (redirect to `/login?next=`). `/seller/*` requires SELLER or ADMIN; `/admin/*` requires ADMIN; otherwise show the 403 page. Guards are UX only; the API enforces RBAC.

## Buyer flow (US-01..05)

```mermaid
flowchart LR
  A[Home / search] --> B[Results: filter + sort + paginate]
  B --> C[PDP: pick size + color]
  C -->|not logged in| L[Login] --> C
  C --> D[Add to cart → toast 'Đã thêm vào giỏ']
  D --> E[Cart: change qty, remove]
  E --> F[Checkout: choose/add address, apply coupon → quote]
  F -->|Đặt hàng, Idempotency-Key| G{POST /orders}
  G -->|201| H[Payment redirect]
  G -->|409 OUT_OF_STOCK| E2[Back to cart, highlight items, adjust qty]
  H -->|success| I[Order page: Đã thanh toán]
  H -->|fail / closed| J[Order page: Chờ thanh toán + 'Thanh toán lại' + expiry countdown]
  I --> K[Order DELIVERED → 'Đánh giá' button on each item]
```

Key rules:
- The idempotency key is generated when the checkout page opens and reused for retries of the same submission (double-click and network-retry safe).
- On `RATE_LIMITED`, show the `Retry-After` seconds.

## Seller flow (US-06)

```mermaid
flowchart LR
  S1[Seller products list: filter by status] --> S2[New product form]
  S2 --> S3[Variants table: add rows size × color, SKU, price ₫, stock]
  S3 --> S4[Images: URL + alt, reorder]
  S4 --> S5[Save as DRAFT or publish ACTIVE]
  S1 --> S6[Seller orders: PAID orders with only own items → Mark SHIPPED → Mark DELIVERED]
```

## Admin flow (US-07, US-08)

```mermaid
flowchart LR
  A1[Dashboard: orders by status, revenue, low stock] --> A2[Orders table: filter status]
  A2 --> A3[Order detail: timeline of events, actions allowed by state]
  A1 --> A4[Users: search, role filter]
  A4 --> A5[Disable/enable with confirm dialog]
  A4 --> A6[Change role with confirm dialog]
  A4 --> A7[Create account modal]
  A1 --> A8[Audit log: filter actor/action/date]
```

Destructive or privilege-changing admin actions always use a confirm dialog that names the target ("Vô hiệu hoá tài khoản an@example.com?").
