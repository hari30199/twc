//! Identity verification status and its history.
use crate::users::{User, USER_COLUMNS};
use sqlx::PgPool;
use twc_domain::IdentityStatus;
use uuid::Uuid;

/// Applies a mock-provider status change and records it. None if not allowed.
pub async fn mock_identity_transition(
    db: &PgPool,
    user: Uuid,
    next: IdentityStatus,
) -> sqlx::Result<Option<User>> {
    let mut tx = db.begin().await?;
    let current: User = sqlx::query_as(&format!(
        "SELECT {USER_COLUMNS} FROM users WHERE id = $1 FOR UPDATE"
    ))
    .bind(user)
    .fetch_one(&mut *tx)
    .await?;
    let from = current.identity_status.0;
    if !from.can_become(next) {
        return Ok(None);
    }
    let updated = sqlx::query_as(&format!(
        "UPDATE users SET identity_status = $2, identity_is_mock = true
         WHERE id = $1 RETURNING {USER_COLUMNS}"
    ))
    .bind(user)
    .bind(next.as_str())
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO identity_events (id, user_id, from_status, to_status, provider)
         VALUES ($1, $2, $3, $4, 'mock')",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(from.as_str())
    .bind(next.as_str())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(updated))
}
