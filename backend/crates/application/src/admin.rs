//! Each command requires a fresh staff authorization check and an atomic audit write.
use chrono::{DateTime, Utc};
use twc_domain::admin::{valid_name, Action};
use uuid::Uuid;

pub enum Change {
    CreateStaff(String),
    SetStaff {
        staff: Uuid,
        enabled: bool,
    },
    CreateRole {
        name: String,
        permissions: Vec<String>,
    },
    CloneRole {
        source: Uuid,
        name: String,
    },
    EditRole {
        role: Uuid,
        name: Option<String>,
        permissions: Option<Vec<String>>,
        enabled: Option<bool>,
    },
    Assign {
        staff: Uuid,
        role: Uuid,
        expires_at: Option<DateTime<Utc>>,
    },
    Revoke {
        staff: Uuid,
        role: Uuid,
    },
}

impl Change {
    pub fn action(&self) -> Action {
        match self {
            Self::CreateStaff(_) | Self::SetStaff { .. } => Action::ManageStaff,
            Self::CreateRole { .. } | Self::CloneRole { .. } | Self::EditRole { .. } => {
                Action::ManageRoles
            }
            Self::Assign { .. } | Self::Revoke { .. } => Action::Assign,
        }
    }

    pub fn valid(&self) -> bool {
        match self {
            Self::CreateStaff(name) | Self::CloneRole { name, .. } => valid_name(name),
            Self::CreateRole { name, permissions } => valid_name(name) && permissions.len() <= 128,
            Self::EditRole {
                name,
                permissions,
                enabled,
                ..
            } => {
                (name.is_some() || permissions.is_some() || enabled.is_some())
                    && name.as_deref().is_none_or(valid_name)
                    && permissions.as_ref().is_none_or(|p| p.len() <= 128)
            }
            Self::Assign { expires_at, .. } => expires_at.is_none_or(|t| t > Utc::now()),
            _ => true,
        }
    }
}

/// Distinct from the unprefixed bearer tokens issued by consumer sign-in.
pub fn new_staff_token() -> String {
    format!("staff_{}", crate::auth::new_token())
}
