# Handoff: Stage 1 (Planning, Architecture) → Stage 2 (Design / UX-UI)

Date: 2026-12-11. Author: Role 1.

## Entry criteria
- Spec in CLAUDE.md read in full. ✅

## Exit criteria (Definition of Done)
| Criterion | Status |
|---|---|
| docs/SRS.md with FR-xxx and NFR-xxx IDs, priorities, user stories | ✅ 45 FR, 22 NFR, 8 user stories |
| Mermaid architecture diagram (deployment + layers) | ✅ SRS §6 |
| ADRs for every significant decision | ✅ ADR-0001..0005 |
| OpenAPI 3 skeleton covering every Phase 1 FR | ✅ docs/api/openapi.yaml (schema lint pending, see Not done) |
| docs/ASSUMPTIONS.md, including model choice per role | ✅ A-01..A-16, T-01..T-13, E-01..E-02 |
| Risk list | ✅ SRS §7 |

## Not done
- Automated OpenAPI lint: running `@redocly/cli` through npx was blocked by the session's permission policy. The YAML will be validated when Stage 3 generates the TypeScript client from it.

## Risks carried forward
- R-01: Docker Desktop is installed but not started, so compose-based gates (DB integration, E2E, k6) are not runnable yet.
- Error codes listed in `ErrorEnvelope.code` are the contract; the UI must map each to a Vietnamese message.

## Next
Role 2 produces docs/ux/: sitemap, user flows (buyer, seller, admin), component specs, design tokens, breakpoints, WCAG AA contrast notes.
