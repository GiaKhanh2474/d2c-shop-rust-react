//! Argon2id password hashing (NFR-001) and HS256 JWT access tokens (T-03).

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use chrono::Utc;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{AccessTokenSigner, PasswordHasher};
use crate::domain::user::{AccessClaims, Role, User};

/// Argon2id with the OWASP parameters m=19456 KiB, t=2, p=1.
pub struct Argon2Hasher {
    argon: Argon2<'static>,
}

impl Argon2Hasher {
    pub fn new() -> AppResult<Self> {
        let params = Params::new(19_456, 2, 1, None).map_err(|e| AppError::Internal(format!("argon2 params: {e}")))?;
        Ok(Self { argon: Argon2::new(Algorithm::Argon2id, Version::V0x13, params) })
    }
}

impl PasswordHasher for Argon2Hasher {
    fn hash(&self, password: &str) -> AppResult<String> {
        let salt = SaltString::generate(&mut OsRng);
        self.argon
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))
    }

    fn verify(&self, password: &str, hash: &str) -> bool {
        PasswordHash::new(hash).map(|parsed| self.argon.verify_password(password.as_bytes(), &parsed).is_ok()).unwrap_or(false)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    role: String,
    iat: i64,
    exp: i64,
    jti: String,
}

pub struct JwtSigner {
    encoding: EncodingKey,
    decoding: DecodingKey,
    validation: Validation,
    ttl_secs: i64,
}

impl JwtSigner {
    pub fn new(secret: &str, ttl_secs: i64) -> Self {
        let mut validation = Validation::new(jsonwebtoken::Algorithm::HS256);
        validation.leeway = 30;
        validation.set_required_spec_claims(&["exp", "sub", "iat"]);
        Self {
            encoding: EncodingKey::from_secret(secret.as_bytes()),
            decoding: DecodingKey::from_secret(secret.as_bytes()),
            validation,
            ttl_secs,
        }
    }
}

impl AccessTokenSigner for JwtSigner {
    fn issue(&self, user: &User) -> AppResult<(String, i64)> {
        let now = Utc::now().timestamp();
        let claims = Claims {
            sub: user.id.to_string(),
            role: user.role.as_str().into(),
            iat: now,
            exp: now + self.ttl_secs,
            jti: Uuid::new_v4().to_string(),
        };
        let token = encode(&Header::new(jsonwebtoken::Algorithm::HS256), &claims, &self.encoding)
            .map_err(|e| AppError::Internal(format!("jwt encode failed: {e}")))?;
        Ok((token, self.ttl_secs))
    }

    fn verify(&self, token: &str) -> AppResult<AccessClaims> {
        let invalid = || AppError::Unauthorized("Invalid or expired access token".into());
        let data = decode::<Claims>(token, &self.decoding, &self.validation).map_err(|_| invalid())?;
        Ok(AccessClaims {
            user_id: data.claims.sub.parse().map_err(|_| invalid())?,
            role: Role::parse(&data.claims.role).ok_or_else(invalid)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(role: Role) -> User {
        User { id: Uuid::new_v4(), email: "a@b.co".into(), full_name: "A".into(), role, is_active: true, created_at: Utc::now() }
    }

    #[test]
    fn argon2id_hash_and_verify() {
        let hasher = Argon2Hasher::new().unwrap();
        let hash = hasher.hash("correct horse").unwrap();
        assert!(hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{hash}");
        assert!(hasher.verify("correct horse", &hash));
        assert!(!hasher.verify("wrong", &hash));
        assert!(!hasher.verify("correct horse", "not-a-hash"));
        assert_ne!(hasher.hash("correct horse").unwrap(), hash, "salts differ");
    }

    #[test]
    fn jwt_round_trip_and_rejections() {
        let signer = JwtSigner::new("0123456789abcdef0123456789abcdef", 900);
        let u = user(Role::Seller);
        let (token, ttl) = signer.issue(&u).unwrap();
        assert_eq!(ttl, 900);
        let claims = signer.verify(&token).unwrap();
        assert_eq!(claims, AccessClaims { user_id: u.id, role: Role::Seller });

        let other = JwtSigner::new("another-secret-another-secret-xx", 900);
        assert!(other.verify(&token).is_err(), "wrong key");
        assert!(signer.verify("garbage").is_err());

        let expired = JwtSigner::new("0123456789abcdef0123456789abcdef", -120);
        let (old, _) = expired.issue(&u).unwrap();
        assert!(signer.verify(&old).is_err(), "expired beyond leeway");
    }
}
