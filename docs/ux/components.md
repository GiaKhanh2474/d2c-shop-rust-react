# Component specs

Every data-driven screen has four states: **loading** (skeleton matching final layout, `aria-busy="true"`), **error** (message from the error-code map + "Thử lại" button), **empty** (illustration-free text + primary action), and **ready**.

## Primitives

| Component | Variants / props | Behaviour and accessibility |
|---|---|---|
| `Button` | `primary`, `secondary` (outline), `ghost`, `danger`; `size sm/md/lg`; `loading`; `disabled` | Min height 40px (44px on mobile). `loading` shows a spinner, sets `aria-busy`, and blocks double submit. |
| `TextField` | label, hint, error, type, required | Label always visible; error text linked with `aria-describedby`; `aria-invalid` on error. |
| `Select`, `Checkbox`, `Radio` | native elements styled | Native for keyboard and screen reader support. |
| `QuantityStepper` | value, min 1, max = stock | − / + buttons with `aria-label`; typed value clamped; disabled at bounds. |
| `Price` | `value_vnd`, `strike_vnd?` | Formats VND; colour `--color-price`. |
| `RatingStars` | value 0–5, count | `role="img"`, `aria-label="4,5 trên 5 sao, 120 đánh giá"`. |
| `Badge` | `neutral`, `success`, `warning`, `danger`, `info` | Text always present. Used for order status. |
| `Chip` | selected | Toggle button with `aria-pressed`. Used for size/color choice and filters. |
| `Pagination` | page, page_size, total | `nav` with `aria-label="Phân trang"`; current page `aria-current="page"`. |
| `Skeleton` | width, height, lines | Pulse animation, disabled under `prefers-reduced-motion`. |
| `Toast` | success / error | `role="status"` (success) or `role="alert"` (error); auto-hide after 4s. |
| `Modal` / `ConfirmDialog` | title, body, confirm label, danger | Focus trap, Esc closes, returns focus to trigger. |
| `EmptyState` | title, description, action | Used for empty cart, no results, no orders. |
| `ErrorState` | error, onRetry | Maps `error.code` to Vietnamese text; shows `request_id` small for support. |

## Composite components

| Component | Content |
|---|---|
| `Header` | Logo "Mầm", search box (submit → `/search?q=`), cart icon with count, account menu (role-aware links: Kênh người bán, Quản trị). |
| `CategoryNav` | Top-level categories horizontally; children in a dropdown. |
| `ProductCard` | Image (4:3, `loading="lazy"`, alt), name (2 lines clamp), price ("Từ" if range), rating stars, "Đã bán N", "Hết hàng" badge if no stock. Whole card is one link. |
| `FilterPanel` | Category tree, price min/max (integer ₫), rating ≥, size chips, color chips, "Xoá bộ lọc". State lives in the URL query string. |
| `SortBar` | Mới nhất, Giá thấp → cao, Giá cao → thấp, Đánh giá, Bán chạy. |
| `VariantPicker` | Size and color chips; combinations with no variant or zero stock are disabled with a reason in `title`. Shows the selected variant's price and stock. |
| `CartLine` | Thumbnail, name, variant, unit price, stepper, line total, remove. Warns when quantity > available stock. |
| `OrderSummary` | Subtotal, discount, shipping, total (all from server quote; never computed client-side except display). |
| `AddressForm` | Fields from `AddressInput`; phone pattern `^(\+84|0)[0-9]{9,10}$`. |
| `OrderTimeline` | Ordered list of order events with time and actor. |
| `DataTable` | Admin/seller tables: sortable headers as buttons, sticky header, row actions menu. |
| `StatCard` | Dashboard numbers with label and period. |

## Client-side validation (mirrors the server, see openapi.yaml)

| Field | Rule |
|---|---|
| email | valid format, ≤ 254 |
| password | 8–128 chars |
| full_name | 1–100 chars |
| quantity | integer 1–999 and ≤ available stock |
| review | rating 1–5 required; content ≤ 2000 |
| product name | 2–200; description ≤ 10000; 1–100 variants; ≤ 10 images |
| sku | 1–64; size ≤ 20; color ≤ 30 |
| price_vnd | integer 0–1.000.000.000 |
| stock | integer 0–1.000.000 |
| coupon code | `^[A-Z0-9_-]{3,40}$` |

## Error code → message (vi)

| Code | Message |
|---|---|
| VALIDATION_FAILED | Dữ liệu chưa hợp lệ, vui lòng kiểm tra lại. |
| UNAUTHORIZED | Vui lòng đăng nhập để tiếp tục. |
| FORBIDDEN | Bạn không có quyền thực hiện thao tác này. |
| NOT_FOUND | Không tìm thấy nội dung. |
| CONFLICT | Dữ liệu đã thay đổi, vui lòng tải lại. |
| OUT_OF_STOCK | Một số sản phẩm không đủ hàng. |
| INVALID_STATE_TRANSITION | Không thể chuyển trạng thái đơn hàng này. |
| RATE_LIMITED | Bạn thao tác quá nhanh, vui lòng thử lại sau {n} giây. |
| IDEMPOTENCY_KEY_REUSED / REQUEST_IN_PROGRESS | Yêu cầu đang được xử lý, vui lòng đợi. |
| COUPON_INVALID | Mã giảm giá không hợp lệ hoặc đã hết hạn. |
| REVIEW_NOT_ALLOWED | Bạn chỉ có thể đánh giá sản phẩm đã mua và đã nhận hàng. |
| ACCOUNT_DISABLED | Tài khoản đã bị vô hiệu hoá. |
| INTERNAL / network | Đã có lỗi xảy ra, vui lòng thử lại. |
