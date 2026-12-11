# Design system: "Mầm" storefront

Original brand: name "Mầm" (sprout), teal primary, warm red price color. Shopee and Amazon are used only as layout pattern references (search-first header, category rail, product grid with price + rating + sold count, sticky buy box). No logos, colors, icons or copy are taken from them.

## Color tokens

| Token | Value | Use |
|---|---|---|
| `--color-bg` | `#FFFFFF` | Page background |
| `--color-surface-alt` | `#F3F4F6` | Section background, table stripes |
| `--color-text` | `#111827` | Body text |
| `--color-text-muted` | `#4B5563` | Secondary text, captions |
| `--color-primary` | `#0F766E` | Primary buttons, links, active states |
| `--color-primary-hover` | `#115E59` | Hover/pressed primary |
| `--color-primary-soft` | `#CCFBF1` | Selected chip background |
| `--color-header` | `#134E4A` | Top header bar |
| `--color-price` | `#B91C1C` | Prices |
| `--color-accent` | `#B45309` | Ratings stars, badges |
| `--color-danger` | `#B91C1C` | Errors, destructive buttons |
| `--color-success` | `#15803D` | Success messages, "Đã giao" |
| `--color-warning-bg` / `--color-warning-text` | `#FEF3C7` / `#92400E` | Warnings, low stock |
| `--color-border` | `#E5E7EB` | Decorative dividers only |
| `--color-border-strong` | `#6B7280` | Input and control borders |
| `--color-focus` | `#2563EB` | Focus ring (2px outline, 2px offset) |

### WCAG 2.1 AA contrast (measured with the WCAG relative-luminance formula)

| Pair | Ratio | Requirement | Result |
|---|---|---|---|
| text / bg | 17.74 | 4.5 | Pass |
| text-muted / bg | 7.56 | 4.5 | Pass |
| text-muted / surface-alt | 6.87 | 4.5 | Pass |
| primary / bg (links) | 5.47 | 4.5 | Pass |
| white / primary (button) | 5.47 | 4.5 | Pass |
| white / primary-hover | 7.58 | 4.5 | Pass |
| white / header | 9.48 | 4.5 | Pass |
| price / bg | 6.47 | 4.5 | Pass |
| accent / bg | 5.02 | 4.5 | Pass |
| white / danger | 6.47 | 4.5 | Pass |
| success / bg | 5.02 | 4.5 | Pass |
| warning-text / warning-bg | 6.37 | 4.5 | Pass |
| primary / primary-soft | 4.86 | 4.5 | Pass |
| border-strong / bg (control boundary) | 4.83 | 3.0 (1.4.11) | Pass |
| focus / bg (focus indicator) | 5.17 | 3.0 (1.4.11) | Pass |

Rules: status is never shown by color alone (badges carry text); star ratings carry an `aria-label` such as "4,5 trên 5 sao"; every control has a visible focus ring.

## Typography

Font stack: `"Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif` (system fonts with full Vietnamese glyph coverage; no web font is bundled, so there is no font licence to track).

| Token | Size / line height | Weight | Use |
|---|---|---|---|
| `--font-xs` | 12px / 16px | 400 | Captions, badges |
| `--font-sm` | 14px / 20px | 400 | Secondary text, tables |
| `--font-md` | 16px / 24px | 400 | Body |
| `--font-lg` | 18px / 28px | 600 | Card titles |
| `--font-xl` | 24px / 32px | 700 | Page titles, price on PDP |
| `--font-2xl` | 30px / 36px | 700 | Hero |

## Spacing, radius, shadow

- Spacing scale (4px base): `--space-1` 4, `--space-2` 8, `--space-3` 12, `--space-4` 16, `--space-5` 24, `--space-6` 32, `--space-7` 48, `--space-8` 64.
- Radius: `--radius-sm` 4px (inputs, chips), `--radius-md` 8px (cards, buttons), `--radius-lg` 12px (modals).
- Shadow: `--shadow-card` `0 1px 3px rgba(17,24,39,.12)`; `--shadow-pop` `0 8px 24px rgba(17,24,39,.16)`.
- Container max width 1200px; gutter 16px.

## Breakpoints (desktop-first)

| Name | Range | Product grid columns | Layout |
|---|---|---|---|
| desktop | ≥ 1200px | 5 | Filter sidebar 240px + grid |
| laptop | 992–1199px | 4 | Filter sidebar 220px + grid |
| tablet | 768–991px | 3 | Filters in a slide-over drawer |
| mobile | < 768px | 2 | Drawer filters; sticky bottom "Thêm vào giỏ" bar on PDP |

CSS uses `max-width` media queries in that order (desktop-first).

## Formatting

- Money: `Intl.NumberFormat('vi-VN', { style: 'currency', currency: 'VND' })` → `199.000 ₫`. Values are integers; no client-side float math (sums use integers).
- Dates: `dd/MM/yyyy HH:mm` in `Asia/Ho_Chi_Minh`.
- Order status labels: PENDING "Chờ thanh toán", PAID "Đã thanh toán", SHIPPED "Đang giao", DELIVERED "Đã giao", CANCELLED "Đã huỷ".
