//! PostgreSQL and Redis access. PostgreSQL is the source of truth for permissions.
//! One module per feature.
pub mod accounts;
pub mod audit;
pub mod cache;
pub mod feature_flags;
pub mod jobs;

use sqlx::{postgres::PgPoolOptions, PgPool};
use std::time::Duration;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// Opens the pool and applies pending migrations. Safe to run from several processes.
pub async fn connect(url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    let db = PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(url)
        .await?;
    MIGRATOR.run(&db).await?;
    Ok(db)
}
pub async fn ping(db: &PgPool) -> sqlx::Result<()> {
    sqlx::query("SELECT 1").execute(db).await?;
    Ok(())
}
pub mod admin;
