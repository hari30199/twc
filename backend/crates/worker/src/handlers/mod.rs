//! One module per job kind. To add a job, add its constant, module and `handle` arm.
mod cleanup;

use sqlx::PgPool;
use twc_data::jobs::Job;

pub const CLEANUP: &str = "cleanup";

pub async fn handle(db: &PgPool, job: &Job) -> Result<(), String> {
    match job.kind.as_str() {
        CLEANUP => cleanup::run(db).await,
        other => Err(format!("no handler for job kind {other}")),
    }
}
