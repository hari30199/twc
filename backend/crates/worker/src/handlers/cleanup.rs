use sqlx::PgPool;

pub async fn run(db: &PgPool) -> Result<(), String> {
    let removed = twc_data::maintenance::cleanup(db)
        .await
        .map_err(|e| e.to_string())?;
    tracing::info!(removed, "cleanup finished");
    Ok(())
}
