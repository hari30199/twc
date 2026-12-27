//! Only the permanent system role can exercise control-plane permissions.
use uuid::Uuid;

pub struct Access {
    pub staff_id: Uuid,
    pub super_admin: bool,
    pub permissions: Vec<String>,
}

#[derive(Clone, Copy)]
pub enum Action {
    ReadStaff(Uuid),
    ListStaff,
    ReadRoles,
    ReadAudit,
    ManageStaff,
    ManageRoles,
    Assign,
}

impl Access {
    pub fn allows(&self, action: Action) -> bool {
        use Action::*;
        let required = match action {
            ReadStaff(id) if id == self.staff_id => return true,
            ListStaff | ReadStaff(_) => "staff.read",
            ReadRoles => "roles.read",
            ReadAudit => "audit.read",
            ManageStaff if self.super_admin => "staff.manage",
            ManageRoles if self.super_admin => "roles.manage",
            Assign if self.super_admin => "roles.assign",
            ManageStaff | ManageRoles | Assign => return false,
        };
        self.permissions.iter().any(|p| p == required)
    }
}

pub fn valid_name(name: &str) -> bool {
    name == name.trim()
        && (1..=80).contains(&name.chars().count())
        && !name.chars().any(char::is_control)
}
