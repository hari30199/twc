//! User accounts and profiles.
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use twc_domain::IdentityStatus;
use uuid::Uuid;

pub(crate) const USER_COLUMNS: &str =
    "id, phone, display_name, account_status, identity_status, identity_is_mock, created_at";

#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: Uuid,
    pub phone: String,
    pub display_name: Option<String>,
    pub account_status: String,
    #[sqlx(try_from = "String")]
    pub identity_status: DbIdentityStatus,
    pub identity_is_mock: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy)]
pub struct DbIdentityStatus(pub IdentityStatus);

impl TryFrom<String> for DbIdentityStatus {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        IdentityStatus::parse(&s)
            .map(Self)
            .ok_or(format!("unknown identity status {s}"))
    }
}

pub async fn set_display_name(db: &PgPool, user: Uuid, name: &str) -> sqlx::Result<User> {
    sqlx::query_as(&format!(
        "UPDATE users SET display_name = $2 WHERE id = $1 RETURNING {USER_COLUMNS}"
    ))
    .bind(user)
    .bind(name)
    .fetch_one(db)
    .await
}
