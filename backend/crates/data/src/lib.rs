//! PostgreSQL and Redis access. PostgreSQL is the source of truth for permissions.
//! One module per feature.
pub mod audit;
pub mod auth;
pub mod cache;
pub mod feature_flags;
pub mod identity;
pub mod jobs;
pub mod maintenance;
pub mod users;

use sqlx::{postgres::PgPoolOptions, PgPool};
use std::time::Duration;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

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
