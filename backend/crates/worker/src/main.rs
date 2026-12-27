use std::error::Error;
use twc_common::{init_logging, shutdown_signal, WorkerConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let config = WorkerConfig::from_env()?;
    init_logging(config.common.env);
    let db = twc_infrastructure::connect(
        &config.common.database_url,
        config.common.db_max_connections,
    )
    .await?;
    tracing::info!(concurrency = config.concurrency, env = ?config.common.env, "worker started");
    twc_worker::run(db, config.concurrency, shutdown_signal()).await;
    Ok(())
}
