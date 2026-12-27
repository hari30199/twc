use sqlx::PgPool;

/// Deletes rows nothing reads any more. Dead jobs stay for investigation.
pub async fn cleanup(db: &PgPool) -> sqlx::Result<u64> {
    let mut removed = 0;
    for sql in [
        "DELETE FROM otp_challenges WHERE created_at < now() - interval '1 day'",
        "DELETE FROM sessions WHERE expires_at < now()",
        "DELETE FROM jobs WHERE status = 'done' AND finished_at < now() - interval '7 days'",
    ] {
        removed += sqlx::query(sql).execute(db).await?.rows_affected();
    }
    Ok(removed)
}
