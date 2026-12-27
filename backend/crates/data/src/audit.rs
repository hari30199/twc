use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

pub struct AuditEntry<'a> {
    /// None for actions taken by the system.
    pub actor: Option<Uuid>,
    /// For example "trip.member_removed".
    pub action: &'a str,
    pub target_type: &'a str,
    pub target_id: &'a str,
    /// Never put ID documents, message text, exact locations or secrets here.
    pub details: Value,
}

/// Takes a connection so the entry commits together with the change it describes.
pub async fn record(conn: &mut PgConnection, entry: AuditEntry<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (actor_id, action, target_type, target_id, details)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(entry.actor)
    .bind(entry.action)
    .bind(entry.target_type)
    .bind(entry.target_id)
    .bind(entry.details)
    .execute(conn)
    .await?;
    Ok(())
}
