//! Registration, login, refresh-token rotation and logout (FR-001..005, ADR-0003).

use std::sync::Arc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::blocking;
use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{AccessTokenSigner, PasswordHasher, RefreshTokenRepository, UserRepository};
use crate::domain::user::{normalize_email, validate_full_name, validate_password, NewUser, RefreshTokenRecord, Role, User};

#[derive(Debug, Clone)]
pub struct AuthTokens {
    pub access_token: String,
    pub expires_in: i64,
    pub refresh_token: String,
    pub refresh_expires_at: DateTime<Utc>,
}

pub struct AuthService {
    users: Arc<dyn UserRepository>,
    tokens: Arc<dyn RefreshTokenRepository>,
    hasher: Arc<dyn PasswordHasher>,
    signer: Arc<dyn AccessTokenSigner>,
    refresh_ttl: Duration,
    /// Verified against when the email is unknown so both paths take similar time.
    dummy_hash: String,
}

impl AuthService {
    pub fn new(
        users: Arc<dyn UserRepository>,
        tokens: Arc<dyn RefreshTokenRepository>,
        hasher: Arc<dyn PasswordHasher>,
        signer: Arc<dyn AccessTokenSigner>,
        refresh_ttl_secs: i64,
    ) -> AppResult<Self> {
        let dummy_hash = hasher.hash("timing-equalizer-password")?;
        Ok(Self { users, tokens, hasher, signer, refresh_ttl: Duration::seconds(refresh_ttl_secs), dummy_hash })
    }

    pub async fn register(&self, email: &str, password: &str, full_name: &str) -> AppResult<(User, AuthTokens)> {
        let email = normalize_email(email)?;
        validate_password(password)?;
        let full_name = validate_full_name(full_name)?;
        let password_hash = self.hash_password(password.to_owned()).await?;
        let user = self
            .users
            .create(NewUser { email, password_hash, full_name, role: Role::Buyer })
            .await
            .map_err(|e| match e {
                AppError::Conflict(_) => AppError::Conflict("Email is already registered".into()),
                other => other,
            })?;
        let tokens = self.issue_tokens(&user, None).await?;
        Ok((user, tokens))
    }

    pub async fn login(&self, email: &str, password: &str) -> AppResult<(User, AuthTokens)> {
        let Ok(email) = normalize_email(email) else {
            return Err(invalid_credentials());
        };
        match self.users.find_credentials_by_email(&email).await? {
            None => {
                let _ = self.verify_password(password.to_owned(), self.dummy_hash.clone()).await;
                Err(invalid_credentials())
            }
            Some((user, hash)) => {
                if !self.verify_password(password.to_owned(), hash).await? {
                    return Err(invalid_credentials());
                }
                if !user.is_active {
                    return Err(AppError::AccountDisabled);
                }
                let tokens = self.issue_tokens(&user, None).await?;
                Ok((user, tokens))
            }
        }
    }

    pub async fn refresh(&self, raw_token: &str) -> AppResult<(User, AuthTokens)> {
        let record = self
            .tokens
            .find_by_hash(&hash_refresh_token(raw_token))
            .await?
            .ok_or_else(|| AppError::Unauthorized("Invalid refresh token".into()))?;
        if record.revoked_at.is_some() {
            // Reuse of a rotated token: assume theft and kill the whole family.
            self.tokens.revoke_family(record.family_id).await?;
            tracing::warn!(user_id = %record.user_id, family_id = %record.family_id, "refresh token reuse detected");
            return Err(AppError::Unauthorized("Refresh token was already used".into()));
        }
        if record.expires_at <= Utc::now() {
            return Err(AppError::Unauthorized("Refresh token has expired".into()));
        }
        let user = self
            .users
            .find_by_id(record.user_id)
            .await?
            .ok_or_else(|| AppError::Unauthorized("User no longer exists".into()))?;
        if !user.is_active {
            self.tokens.revoke_all_for_user(user.id).await?;
            return Err(AppError::AccountDisabled);
        }
        let tokens = self.issue_tokens(&user, Some(&record)).await?;
        Ok((user, tokens))
    }

    pub async fn logout(&self, raw_token: &str) -> AppResult<()> {
        if let Some(record) = self.tokens.find_by_hash(&hash_refresh_token(raw_token)).await? {
            self.tokens.revoke_family(record.family_id).await?;
        }
        Ok(())
    }

    pub async fn me(&self, user_id: Uuid) -> AppResult<User> {
        self.users.find_by_id(user_id).await?.ok_or_else(|| AppError::Unauthorized("User no longer exists".into()))
    }

    async fn issue_tokens(&self, user: &User, rotate_from: Option<&RefreshTokenRecord>) -> AppResult<AuthTokens> {
        let (access_token, expires_in) = self.signer.issue(user)?;
        let refresh_token = generate_refresh_token();
        let record = RefreshTokenRecord {
            id: Uuid::new_v4(),
            user_id: user.id,
            family_id: rotate_from.map(|r| r.family_id).unwrap_or_else(Uuid::new_v4),
            token_hash: hash_refresh_token(&refresh_token),
            expires_at: Utc::now() + self.refresh_ttl,
            revoked_at: None,
        };
        match rotate_from {
            Some(old) => {
                if !self.tokens.rotate(old.id, &record).await? {
                    // Lost a race with another refresh of the same token: treat as reuse.
                    self.tokens.revoke_family(old.family_id).await?;
                    return Err(AppError::Unauthorized("Refresh token was already used".into()));
                }
            }
            None => self.tokens.insert(&record).await?,
        }
        Ok(AuthTokens { access_token, expires_in, refresh_token, refresh_expires_at: record.expires_at })
    }

    async fn hash_password(&self, password: String) -> AppResult<String> {
        let hasher = Arc::clone(&self.hasher);
        blocking(move || hasher.hash(&password)).await?
    }

    async fn verify_password(&self, password: String, hash: String) -> AppResult<bool> {
        let hasher = Arc::clone(&self.hasher);
        blocking(move || hasher.verify(&password, &hash)).await
    }
}

fn invalid_credentials() -> AppError {
    AppError::Unauthorized("Invalid email or password".into())
}

/// 256-bit random token, base64url without padding.
pub fn generate_refresh_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Only the SHA-256 of a refresh token is stored (T-02).
pub fn hash_refresh_token(raw: &str) -> Vec<u8> {
    Sha256::digest(raw.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{FakeHasher, FakeSigner, MemTokens, MemUsers};

    struct Setup {
        service: AuthService,
        users: Arc<MemUsers>,
        tokens: Arc<MemTokens>,
    }

    fn setup() -> Setup {
        let users = Arc::new(MemUsers::default());
        let tokens = Arc::new(MemTokens::default());
        let service =
            AuthService::new(users.clone(), tokens.clone(), Arc::new(FakeHasher), Arc::new(FakeSigner), 3600).unwrap();
        Setup { service, users, tokens }
    }

    #[tokio::test]
    async fn register_creates_buyer_and_tokens() {
        let s = setup();
        let (user, tokens) = s.service.register(" An@Example.com ", "password123", "Nguyễn An").await.unwrap();
        assert_eq!(user.email, "an@example.com");
        assert_eq!(user.role, Role::Buyer);
        assert!(!tokens.access_token.is_empty());
        assert_eq!(tokens.refresh_token.len(), 43);
        let stored = s.tokens.records.lock().unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].token_hash, hash_refresh_token(&tokens.refresh_token), "only the hash is stored");
    }

    #[tokio::test]
    async fn register_rejects_duplicates_and_bad_input() {
        let s = setup();
        s.service.register("a@example.com", "password123", "A").await.unwrap();
        let dup = s.service.register("A@example.com", "password123", "A").await.unwrap_err();
        assert!(matches!(dup, AppError::Conflict(_)));
        assert!(s.service.register("bad", "password123", "A").await.is_err());
        assert!(s.service.register("b@example.com", "short", "A").await.is_err());
        assert!(s.service.register("c@example.com", "password123", " ").await.is_err());
    }

    #[tokio::test]
    async fn login_checks_password_and_status() {
        let s = setup();
        let (user, _) = s.service.register("a@example.com", "password123", "A").await.unwrap();
        assert!(s.service.login("a@example.com", "password123").await.is_ok());
        assert!(matches!(s.service.login("a@example.com", "wrong-pass").await, Err(AppError::Unauthorized(_))));
        assert!(matches!(s.service.login("nobody@example.com", "password123").await, Err(AppError::Unauthorized(_))));
        assert!(matches!(s.service.login("not-an-email", "password123").await, Err(AppError::Unauthorized(_))));
        s.users.set_active_sync(user.id, false);
        assert!(matches!(s.service.login("a@example.com", "password123").await, Err(AppError::AccountDisabled)));
    }

    #[tokio::test]
    async fn refresh_rotates_and_detects_reuse() {
        let s = setup();
        let (_, first) = s.service.register("a@example.com", "password123", "A").await.unwrap();
        let (_, second) = s.service.refresh(&first.refresh_token).await.unwrap();
        assert_ne!(first.refresh_token, second.refresh_token);

        // Reusing the rotated token revokes the whole family, including the new token.
        assert!(matches!(s.service.refresh(&first.refresh_token).await, Err(AppError::Unauthorized(_))));
        assert!(matches!(s.service.refresh(&second.refresh_token).await, Err(AppError::Unauthorized(_))));
        assert!(s.service.refresh("garbage").await.is_err());
    }

    #[tokio::test]
    async fn refresh_rejects_disabled_users_and_expired_tokens() {
        let s = setup();
        let (user, tokens) = s.service.register("a@example.com", "password123", "A").await.unwrap();
        s.users.set_active_sync(user.id, false);
        assert!(matches!(s.service.refresh(&tokens.refresh_token).await, Err(AppError::AccountDisabled)));

        let s = setup();
        let (_, tokens) = s.service.register("b@example.com", "password123", "B").await.unwrap();
        s.tokens.records.lock().unwrap()[0].expires_at = Utc::now() - Duration::seconds(1);
        assert!(matches!(s.service.refresh(&tokens.refresh_token).await, Err(AppError::Unauthorized(_))));
    }

    #[tokio::test]
    async fn logout_revokes_family() {
        let s = setup();
        let (user, tokens) = s.service.register("a@example.com", "password123", "A").await.unwrap();
        s.service.logout(&tokens.refresh_token).await.unwrap();
        assert!(s.service.refresh(&tokens.refresh_token).await.is_err());
        s.service.logout("unknown").await.unwrap();
        assert_eq!(s.service.me(user.id).await.unwrap().id, user.id);
        assert!(s.service.me(Uuid::new_v4()).await.is_err());
    }
}
