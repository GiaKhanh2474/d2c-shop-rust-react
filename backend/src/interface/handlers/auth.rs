//! Auth endpoints (FR-001..005). The refresh token lives only in an HttpOnly, Secure,
//! SameSite=Strict cookie scoped to `/api/v1/auth`; refresh and logout also require the
//! double-submit CSRF token (NFR-005, ADR-0003).

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;

use crate::application::auth::AuthTokens;
use crate::domain::error::AppError;
use crate::domain::user::{normalize_email, User};
use crate::interface::error::ApiError;
use crate::interface::extract::{AuthUser, ClientIp};
use crate::interface::state::AppState;

pub const REFRESH_COOKIE: &str = "refresh_token";
pub const CSRF_COOKIE: &str = "csrf_token";
pub const CSRF_HEADER: &str = "x-csrf-token";
const AUTH_PATH: &str = "/api/v1/auth";
const LOGIN_LIMIT: u32 = 5;
const LOGIN_WINDOW_MS: u64 = 60_000;

#[derive(Debug, Deserialize)]
pub struct RegisterBody {
    pub email: String,
    pub password: String,
    pub full_name: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginBody {
    pub email: String,
    pub password: String,
}

fn new_csrf_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn session_cookies(jar: CookieJar, tokens: &AuthTokens, ttl_secs: i64) -> CookieJar {
    let max_age = time_duration(ttl_secs);
    let refresh = Cookie::build((REFRESH_COOKIE, tokens.refresh_token.clone()))
        .http_only(true)
        .secure(true)
        .same_site(SameSite::Strict)
        .path(AUTH_PATH)
        .max_age(max_age)
        .build();
    // Readable by the SPA so it can echo it in X-CSRF-Token.
    let csrf =
        Cookie::build((CSRF_COOKIE, new_csrf_token())).http_only(false).secure(true).same_site(SameSite::Strict).path("/").max_age(max_age).build();
    jar.add(refresh).add(csrf)
}

fn time_duration(secs: i64) -> time::Duration {
    time::Duration::seconds(secs)
}

fn clear_cookies(jar: CookieJar) -> CookieJar {
    jar.remove(Cookie::build(REFRESH_COOKIE).path(AUTH_PATH).build()).remove(Cookie::build(CSRF_COOKIE).path("/").build())
}

fn auth_body(user: &User, tokens: &AuthTokens) -> serde_json::Value {
    json!({ "access_token": tokens.access_token, "expires_in": tokens.expires_in, "user": user })
}

/// Double-submit check: the header must equal the cookie (constant-time).
fn check_csrf(jar: &CookieJar, headers: &HeaderMap) -> Result<(), ApiError> {
    let cookie = jar.get(CSRF_COOKIE).map(|c| c.value().to_string()).unwrap_or_default();
    let header = headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok()).unwrap_or_default();
    if cookie.is_empty() || header.is_empty() || !bool::from(cookie.as_bytes().ct_eq(header.as_bytes())) {
        return Err(AppError::Forbidden("Missing or invalid CSRF token".into()).into());
    }
    Ok(())
}

pub async fn register(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<RegisterBody>,
) -> Result<Response, ApiError> {
    let (user, tokens) = state.auth.register(&body.email, &body.password, &body.full_name).await?;
    let jar = session_cookies(jar, &tokens, state.settings.refresh_ttl_secs);
    Ok((StatusCode::CREATED, jar, Json(auth_body(&user, &tokens))).into_response())
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    jar: CookieJar,
    Json(body): Json<LoginBody>,
) -> Result<Response, ApiError> {
    // Fails closed: if Redis is down, logins are refused rather than left unthrottled (NFR-006).
    let email_key = normalize_email(&body.email).unwrap_or_else(|_| body.email.trim().to_lowercase());
    let key = format!("rl:login:{}:{}", ip.as_deref().unwrap_or("unknown"), email_key);
    state.limiter.check(&key, LOGIN_LIMIT, LOGIN_WINDOW_MS).await?;
    let (user, tokens) = state.auth.login(&body.email, &body.password).await?;
    let jar = session_cookies(jar, &tokens, state.settings.refresh_ttl_secs);
    Ok((jar, Json(auth_body(&user, &tokens))).into_response())
}

pub async fn refresh(State(state): State<AppState>, headers: HeaderMap, jar: CookieJar) -> Result<Response, ApiError> {
    check_csrf(&jar, &headers)?;
    let raw = jar
        .get(REFRESH_COOKIE)
        .map(|c| c.value().to_string())
        .ok_or_else(|| AppError::Unauthorized("Session expired, please log in again".into()))?;
    match state.auth.refresh(&raw).await {
        Ok((user, tokens)) => {
            let jar = session_cookies(jar, &tokens, state.settings.refresh_ttl_secs);
            Ok((jar, Json(auth_body(&user, &tokens))).into_response())
        }
        Err(err) => Ok((clear_cookies(jar), ApiError::from(err)).into_response()),
    }
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap, jar: CookieJar) -> Result<Response, ApiError> {
    check_csrf(&jar, &headers)?;
    if let Some(raw) = jar.get(REFRESH_COOKIE).map(|c| c.value().to_string()) {
        state.auth.logout(&raw).await?;
    }
    Ok((StatusCode::NO_CONTENT, clear_cookies(jar)).into_response())
}

pub async fn me(State(state): State<AppState>, AuthUser(actor): AuthUser) -> Result<Json<User>, ApiError> {
    Ok(Json(state.auth.me(actor.id).await?))
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn csrf_requires_matching_cookie_and_header() {
        let jar = CookieJar::new().add(Cookie::new(CSRF_COOKIE, "abc123"));
        let mut headers = HeaderMap::new();
        assert!(check_csrf(&jar, &headers).is_err());
        headers.insert(CSRF_HEADER, HeaderValue::from_static("wrong"));
        assert!(check_csrf(&jar, &headers).is_err());
        headers.insert(CSRF_HEADER, HeaderValue::from_static("abc123"));
        assert!(check_csrf(&jar, &headers).is_ok());
        assert!(check_csrf(&CookieJar::new(), &headers).is_err());
    }

    #[test]
    fn csrf_tokens_are_random() {
        let a = new_csrf_token();
        assert_eq!(a.len(), 43);
        assert_ne!(a, new_csrf_token());
    }
}
