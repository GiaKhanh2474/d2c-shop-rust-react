# Handoff: Stage 2 (Design / UX-UI) → Stage 3 (Frontend) and Stage 4 (Backend)

Date: 2026-12-11. Author: Role 2.

## Entry criteria
- Stage 1 exit criteria passed (docs/handoffs/stage-1-planning.md). ✅

## Exit criteria (Definition of Done)
| Criterion | Status |
|---|---|
| Sitemap | ✅ docs/ux/sitemap-and-flows.md |
| User flows for buyer, seller, admin | ✅ same file, Mermaid |
| Component specs incl. loading / error / empty states | ✅ docs/ux/components.md |
| Design tokens: colors, spacing, type scale, radius, shadow | ✅ docs/ux/design-system.md |
| Breakpoints | ✅ desktop-first, 4 ranges |
| WCAG 2.1 AA contrast notes with measured ratios | ✅ 15 pairs, all pass |
| No copied brand assets | ✅ original "Mầm" brand, system fonts, no third-party logos |
| Client validation rules mirror server contract | ✅ components.md table matches openapi.yaml |

## Review by Role 1
Checked against SRS: every P0 FR has a screen (catalog, PDP, cart, checkout, orders, reviews, seller products/orders, admin dashboard/users/orders/audit). FR-034 coupons and FR-015 audit log have screens. **Pass.**

## Not done
- No hi-fi mockups; the component specs plus tokens are the design source of truth.

## Risks
- Images: product imagery must be legally reusable (ASSETS.md). The default is generated SVG placeholders, so no external hotlinks are needed.

## Next
- Stage 4 (Backend) is the critical path, because the frontend consumes the API. Backend starts first: Cargo project, migrations, domain, services with unit tests, then handlers.
- Stage 3 (Frontend) runs after the backend skeleton, generating TS types from docs/api/openapi.yaml.
