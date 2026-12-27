use std::error::Error;
use twc_api::{router, AppState};
use twc_common::{init_logging, shutdown_signal, ApiConfig};
use twc_infrastructure::cache::Cache;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let config = ApiConfig::from_env()?;
    let env = config.common.env;
    init_logging(env);

    let db = twc_infrastructure::connect(
        &config.common.database_url,
        config.common.db_max_connections,
    )
    .await?;
    let cache = Cache::new(&config.common.redis_url)?;
    if cache.ping().await.is_err() {
        tracing::warn!("Redis is unavailable, continuing without it");
    }

    let listener = tokio::net::TcpListener::bind(&config.addr).await?;
    tracing::info!(addr = %config.addr, ?env, "listening");
    let app = router(AppState {
        db,
        cache,
        env,
        secret: config.otp_secret.into_bytes().into(),
    });
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}
