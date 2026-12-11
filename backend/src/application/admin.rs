//! Admin account management, audit log and coupons (FR-010..015, FR-034).

use std::sync::Arc;

use serde_json::json;
use uuid::Uuid;

use super::blocking;
use crate::domain::admin::{AuditEntry, AuditLog, AuditQuery};
use crate::domain::common::Page;
use crate::domain::error::{AppError, AppResult};
use crate::domain::order::{Coupon, CouponInput};
use crate::domain::ports::{AuditRepository, CouponRepository, PasswordHasher, RefreshTokenRepository, UserRepository};
use crate::domain::user::{normalize_email, validate_full_name, validate_password, Actor, NewUser, Role, User, UserQuery};

pub struct AdminService {
    users: Arc<dyn UserRepository>,
    tokens: Arc<dyn RefreshTokenRepository>,
    hasher: Arc<dyn PasswordHasher>,
    audit: Arc<dyn AuditRepository>,
    coupons: Arc<dyn CouponRepository>,
}

impl AdminService {
    pub fn new(
        users: Arc<dyn UserRepository>,
        tokens: Arc<dyn RefreshTokenRepository>,
        hasher: Arc<dyn PasswordHasher>,
        audit: Arc<dyn AuditRepository>,
        coupons: Arc<dyn CouponRepository>,
    ) -> Self {
        Self { users, tokens, hasher, audit, coupons }
    }

    pub async fn list_users(&self, actor: &Actor, query: UserQuery) -> AppResult<Page<User>> {
        actor.require(&[Role::Admin])?;
        if query.q.as_deref().is_some_and(|q| q.chars().count() > 100) {
            return Err(AppError::field("q", "must be at most 100 characters"));
        }
        self.users.list(&query).await
    }

    pub async fn create_user(&self, actor: &Actor, email: &str, password: &str, full_name: &str, role: Role) -> AppResult<User> {
        actor.require(&[Role::Admin])?;
        let email = normalize_email(email)?;
        validate_password(password)?;
        let full_name = validate_full_name(full_name)?;
        let hasher = Arc::clone(&self.hasher);
        let password = password.to_owned();
        let password_hash = blocking(move || hasher.hash(&password)).await??;
        let user = self.users.create(NewUser { email, password_hash, full_name, role }).await.map_err(|e| match e {
            AppError::Conflict(_) => AppError::Conflict("Email is already registered".into()),
            other => other,
        })?;
        self.audit
            .record(&AuditEntry::new(actor, "USER_CREATE", "user", user.id).after(json!({ "email": user.email, "role": user.role })))
            .await?;
        Ok(user)
    }

    pub async fn set_active(&self, actor: &Actor, id: Uuid, active: bool) -> AppResult<User> {
        actor.require(&[Role::Admin])?;
        if id == actor.id {
            return Err(AppError::validation("You cannot change the status of your own account"));
        }
        let before = self.users.find_by_id(id).await?.ok_or_else(|| AppError::not_found("user"))?;
        let user = self.users.set_active(id, active).await?.ok_or_else(|| AppError::not_found("user"))?;
        if !active {
            self.tokens.revoke_all_for_user(id).await?;
        }
        let action = if active { "USER_ENABLE" } else { "USER_DISABLE" };
        self.audit
            .record(
                &AuditEntry::new(actor, action, "user", id)
                    .before(json!({ "is_active": before.is_active }))
                    .after(json!({ "is_active": user.is_active })),
            )
            .await?;
        Ok(user)
    }

    pub async fn set_role(&self, actor: &Actor, id: Uuid, role: Role) -> AppResult<User> {
        actor.require(&[Role::Admin])?;
        if id == actor.id {
            return Err(AppError::validation("You cannot change your own role"));
        }
        let before = self.users.find_by_id(id).await?.ok_or_else(|| AppError::not_found("user"))?;
        let user = self.users.set_role(id, role).await?.ok_or_else(|| AppError::not_found("user"))?;
        self.audit
            .record(
                &AuditEntry::new(actor, "USER_ROLE_CHANGE", "user", id)
                    .before(json!({ "role": before.role }))
                    .after(json!({ "role": user.role })),
            )
            .await?;
        Ok(user)
    }

    pub async fn audit_logs(&self, actor: &Actor, query: AuditQuery) -> AppResult<Page<AuditLog>> {
        actor.require(&[Role::Admin])?;
        self.audit.list(&query).await
    }

    pub async fn coupons(&self, actor: &Actor) -> AppResult<Vec<Coupon>> {
        actor.require(&[Role::Admin])?;
        self.coupons.list().await
    }

    pub async fn create_coupon(&self, actor: &Actor, input: CouponInput) -> AppResult<Coupon> {
        actor.require(&[Role::Admin])?;
        let input = input.normalize()?;
        let coupon = self.coupons.create(&input).await.map_err(|e| match e {
            AppError::Conflict(_) => AppError::Conflict("A coupon with this code already exists".into()),
            other => other,
        })?;
        self.audit.record(&AuditEntry::new(actor, "COUPON_CREATE", "coupon", coupon.id).after(json!(coupon))).await?;
        Ok(coupon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{actor, FakeHasher, MemAudit, MemCoupons, MemTokens, MemUsers};
    use crate::domain::common::PageRequest;
    use crate::domain::order::CouponKind;
    use crate::domain::user::RefreshTokenRecord;

    struct Setup {
        service: AdminService,
        tokens: Arc<MemTokens>,
        audit: Arc<MemAudit>,
    }

    fn setup() -> Setup {
        let tokens = Arc::new(MemTokens::default());
        let audit = Arc::new(MemAudit::default());
        let service = AdminService::new(
            Arc::new(MemUsers::default()),
            tokens.clone(),
            Arc::new(FakeHasher),
            audit.clone(),
            Arc::new(MemCoupons::default()),
        );
        Setup { service, tokens, audit }
    }

    #[tokio::test]
    async fn everything_requires_admin() {
        let s = setup();
        let seller = actor(Role::Seller);
        let query = UserQuery { q: None, role: None, page: PageRequest::default() };
        assert!(matches!(s.service.list_users(&seller, query).await, Err(AppError::Forbidden(_))));
        assert!(s.service.create_user(&seller, "a@b.co", "password123", "A", Role::Admin).await.is_err());
        assert!(s.service.set_active(&seller, Uuid::new_v4(), false).await.is_err());
        assert!(s.service.coupons(&seller).await.is_err());
    }

    #[tokio::test]
    async fn create_and_disable_user_is_audited_and_revokes_tokens() {
        let s = setup();
        let admin = actor(Role::Admin);
        let user = s.service.create_user(&admin, "Seller@Shop.vn", "password123", "Shop", Role::Seller).await.unwrap();
        assert_eq!(user.email, "seller@shop.vn");
        assert!(s.service.create_user(&admin, "seller@shop.vn", "password123", "Dup", Role::Buyer).await.is_err());

        s.tokens
            .insert(&RefreshTokenRecord {
                id: Uuid::new_v4(),
                user_id: user.id,
                family_id: Uuid::new_v4(),
                token_hash: vec![1],
                expires_at: chrono::Utc::now() + chrono::Duration::days(1),
                revoked_at: None,
            })
            .await
            .unwrap();
        let disabled = s.service.set_active(&admin, user.id, false).await.unwrap();
        assert!(!disabled.is_active);
        assert!(s.tokens.records.lock().unwrap().iter().all(|r| r.revoked_at.is_some()));

        let actions: Vec<String> = s.audit.entries.lock().unwrap().iter().map(|e| e.action.clone()).collect();
        assert_eq!(actions, vec!["USER_CREATE", "USER_DISABLE"]);
        assert!(s.service.set_active(&admin, user.id, true).await.unwrap().is_active);
    }

    #[tokio::test]
    async fn cannot_change_self_and_role_changes_are_audited() {
        let s = setup();
        let admin = actor(Role::Admin);
        assert!(s.service.set_active(&admin, admin.id, false).await.is_err());
        assert!(s.service.set_role(&admin, admin.id, Role::Buyer).await.is_err());
        assert!(matches!(s.service.set_role(&admin, Uuid::new_v4(), Role::Buyer).await, Err(AppError::NotFound(_))));

        let user = s.service.create_user(&admin, "b@shop.vn", "password123", "B", Role::Buyer).await.unwrap();
        assert_eq!(s.service.set_role(&admin, user.id, Role::Seller).await.unwrap().role, Role::Seller);
        let last = s.audit.entries.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last.action, "USER_ROLE_CHANGE");
        assert_eq!(last.before.unwrap()["role"], "BUYER");

        let page = s.service.list_users(&admin, UserQuery { q: None, role: None, page: PageRequest::default() }).await.unwrap();
        assert_eq!(page.total, 1);
        let logs = s
            .service
            .audit_logs(&admin, AuditQuery { actor_id: None, action: None, from: None, to: None, page: PageRequest::default() })
            .await
            .unwrap();
        assert_eq!(logs.total, 2);
    }

    #[tokio::test]
    async fn coupons_are_validated_and_audited() {
        let s = setup();
        let admin = actor(Role::Admin);
        let input = |code: &str, value| CouponInput {
            code: code.into(),
            kind: CouponKind::Percent,
            value,
            min_order_vnd: 0,
            max_discount_vnd: Some(50_000),
            starts_at: None,
            ends_at: None,
            usage_limit: Some(100),
        };
        let coupon = s.service.create_coupon(&admin, input("welcome10", 10)).await.unwrap();
        assert_eq!(coupon.code, "WELCOME10");
        assert!(s.service.create_coupon(&admin, input("welcome10", 10)).await.is_err());
        assert!(s.service.create_coupon(&admin, input("BAD", 150)).await.is_err());
        assert_eq!(s.service.coupons(&admin).await.unwrap().len(), 1);
        assert_eq!(s.audit.entries.lock().unwrap()[0].action, "COUPON_CREATE");
    }
}
