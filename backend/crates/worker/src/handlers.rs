use sqlx::PgPool;
use twc_infrastructure::jobs::Job;

pub const CLEANUP: &str = "cleanup";

pub async fn handle(db: &PgPool, job: &Job) -> Result<(), String> {
    match job.kind.as_str() {
        CLEANUP => {
            let removed = twc_infrastructure::jobs::cleanup(db)
                .await
                .map_err(|e| e.to_string())?;
            tracing::info!(removed, "cleanup finished");
            Ok(())
        }
        other => Err(format!("no handler for job kind {other}")),
    }
}
