use sqlx::PgPool;

/// A regional setting wins over '*'. Anything not configured is off.
pub async fn is_enabled(db: &PgPool, key: &str, region: &str) -> sqlx::Result<bool> {
    let enabled: Option<bool> = sqlx::query_scalar(
        "SELECT enabled FROM feature_flags WHERE key = $1 AND region IN ($2, '*')
         ORDER BY region = '*' LIMIT 1",
    )
    .bind(key)
    .bind(region)
    .fetch_optional(db)
    .await?;
    Ok(enabled.unwrap_or(false))
}
