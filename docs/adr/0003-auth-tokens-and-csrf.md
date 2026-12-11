# ADR-0003: Authentication tokens, rotation and CSRF

Status: Accepted (2026-12-11)

## Context
JWT access tokens with refresh rotation, RBAC, and CSRF protection for cookie flows are required. The SPA must not be able to read the refresh token (XSS defence).

## Decision
- Access token: HS256 JWT, 15 min, claims `sub`, `role`, `exp`, `iat`, `jti`. Held in memory by the SPA and sent as a Bearer header. Bearer headers are not sent automatically by browsers, so they need no CSRF token.
- Refresh token: 256-bit random, base64url, 7 days. It is set as cookie `refresh_token` (`HttpOnly; Secure; SameSite=Strict; Path=/api/v1/auth`). The DB stores `sha256(token)`, `family_id`, `user_id`, `expires_at`, `revoked_at`, `replaced_by`.
- Rotation: each `/auth/refresh` revokes the presented token and issues a new one in the same family. Presenting an already-revoked token revokes the whole family (theft detection) and returns 401.
- CSRF: on login/refresh the server also sets a non-HttpOnly `csrf_token` cookie. `/auth/refresh` and `/auth/logout` require header `X-CSRF-Token` equal to that cookie (double submit), on top of SameSite=Strict.
- The user row is re-read on refresh, so disabled users or changed roles take effect within one access-token lifetime. Disabling a user also revokes all refresh tokens immediately.

## Consequences
After a full page reload the SPA calls `/auth/refresh` once to get a new access token. Access tokens cannot be revoked before expiry (max 15 min exposure).
