//! Account data, rules and atomic storage operations.
use crate::{IdentityStatus, Phone};
use chrono::{DateTime, Utc};
use std::future::Future;
use uuid::Uuid;

pub const OTP_TTL_SECS: i32 = 300;
pub const OTP_MAX_ATTEMPTS: i32 = 5;
pub const OTP_WINDOW_SECS: i32 = 900;
pub const OTP_MAX_PER_WINDOW: i64 = 3;
pub const SESSION_TTL_SECS: i32 = 30 * 24 * 3600;

#[derive(Debug, Clone)]
pub struct User {
    pub id: Uuid,
    pub phone: String,
    pub display_name: Option<String>,
    pub account_status: String,
    pub identity_status: IdentityStatus,
    pub identity_is_mock: bool,
    pub created_at: DateTime<Utc>,
}

pub fn display_name(raw: &str) -> Option<&str> {
    let name = raw.trim();
    ((1..=50).contains(&name.chars().count()) && !name.chars().any(char::is_control))
        .then_some(name)
}

/// Each write completes atomically, including dependent session or audit writes.
pub trait Accounts: Sync {
    type Error;
    fn create_otp(
        &self,
        phone: &Phone,
        hash: &str,
    ) -> impl Future<Output = Result<bool, Self::Error>> + Send;
    fn login_with_otp(
        &self,
        phone: &Phone,
        hash: &str,
        token: &str,
    ) -> impl Future<Output = Result<Option<User>, Self::Error>> + Send;
    fn user_by_session(
        &self,
        hash: &str,
    ) -> impl Future<Output = Result<Option<User>, Self::Error>> + Send;
    fn revoke_session(&self, hash: &str) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn mock_identity_transition(
        &self,
        id: Uuid,
        status: IdentityStatus,
    ) -> impl Future<Output = Result<Option<User>, Self::Error>> + Send;
    fn set_display_name(
        &self,
        id: Uuid,
        name: &str,
    ) -> impl Future<Output = Result<User, Self::Error>> + Send;
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        use super::display_name;
        assert_eq!(display_name("  Zoë "), Some("Zoë"));
        for bad in [" ", "a\nb", &"字".repeat(51)] {
            assert_eq!(display_name(bad), None)
        }
    }
}
