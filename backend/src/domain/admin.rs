use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::common::PageRequest;
use super::user::Actor;

/// One append-only audit record of an admin mutation (FR-014).
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub actor_id: Uuid,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<String>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub ip: Option<String>,
}

impl AuditEntry {
    pub fn new(actor: &Actor, action: &str, target_type: &str, target_id: impl ToString) -> Self {
        Self {
            actor_id: actor.id,
            action: action.to_string(),
            target_type: target_type.to_string(),
            target_id: Some(target_id.to_string()),
            before: None,
            after: None,
            ip: actor.ip.clone(),
        }
    }

    pub fn before(mut self, value: Value) -> Self {
        self.before = Some(value);
        self
    }

    pub fn after(mut self, value: Value) -> Self {
        self.after = Some(value);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditLog {
    pub id: Uuid,
    pub actor_id: Uuid,
    pub actor_email: String,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<String>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub ip: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct AuditQuery {
    pub actor_id: Option<Uuid>,
    pub action: Option<String>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub page: PageRequest,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::user::Role;

    #[test]
    fn audit_entry_builder() {
        let actor = Actor { id: Uuid::new_v4(), role: Role::Admin, ip: Some("10.0.0.1".into()) };
        let target = Uuid::new_v4();
        let entry = AuditEntry::new(&actor, "USER_DISABLE", "user", target)
            .before(json!({"is_active": true}))
            .after(json!({"is_active": false}));
        assert_eq!(entry.actor_id, actor.id);
        assert_eq!(entry.target_id, Some(target.to_string()));
        assert_eq!(entry.ip.as_deref(), Some("10.0.0.1"));
        assert_eq!(entry.after.unwrap()["is_active"], false);
    }
}
