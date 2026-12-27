//! Runs background jobs from PostgreSQL. Job kinds live in `handlers`.
mod handlers;

use serde_json::json;
use sqlx::PgPool;
use std::{future::Future, sync::Arc, time::Duration};
use tokio::{
    task::JoinSet,
    time::{interval, sleep, timeout},
};
use twc_infrastructure::jobs::{self, Job, NewJob};

const POLL: Duration = Duration::from_secs(1);
const UPKEEP: Duration = Duration::from_secs(30);
const JOB_TIMEOUT: Duration = Duration::from_secs(60);
/// Longer than JOB_TIMEOUT, so a live worker never loses its lease mid-job.
const LEASE_SECS: i32 = 90;

/// Runs one claimed job and records the outcome.
async fn process(db: PgPool, job: Job) {
    let job = Arc::new(job);
    let (id, kind) = (job.id, job.kind.as_str());
    // A separate task, so a panic becomes a failed attempt. Dropping the set stops the task.
    let mut task = JoinSet::new();
    task.spawn({
        let (db, job) = (db.clone(), job.clone());
        async move { handlers::handle(&db, &job).await }
    });
    let result = match timeout(JOB_TIMEOUT, task.join_next()).await {
        Ok(Some(Ok(result))) => result,
        Ok(_) => Err("job panicked".into()),
        Err(_) => Err("job timed out".into()),
    };
    let saved = match &result {
        Ok(()) => jobs::complete(&db, &job).await,
        Err(e) => {
            tracing::warn!(%id, kind, attempt = job.attempts, error = e, "job failed");
            jobs::fail(&db, &job, e).await
        }
    };
    match saved {
        Ok(true) => {}
        Ok(false) => tracing::warn!(%id, kind, "job lease was lost"),
        // The lease expires and the job runs again.
        Err(e) => tracing::error!(%id, kind, error = %e, "could not save job result"),
    }
}

/// Recovers abandoned jobs and makes sure this hour's cleanup is queued.
async fn upkeep(db: &PgPool) -> sqlx::Result<()> {
    let recovered = jobs::recover_expired(db).await?;
    if recovered > 0 {
        tracing::warn!(recovered, "recovered jobs with expired leases");
    }
    let hour = chrono::Utc::now().format("%Y-%m-%dT%H").to_string();
    let job = NewJob {
        kind: handlers::CLEANUP,
        payload: json!({}),
        priority: -10,
        dedupe_key: Some(&hour),
    };
    jobs::enqueue(&mut *db.acquire().await?, job).await?;
    Ok(())
}

/// Works until `shutdown` resolves, then lets running jobs finish.
pub async fn run(db: PgPool, concurrency: usize, shutdown: impl Future<Output = ()>) {
    tokio::pin!(shutdown);
    let mut running = JoinSet::new();
    let mut upkeep_due = interval(UPKEEP);
    loop {
        // Only claim what can start now, so leases never tick while a job waits.
        let mut idle = running.len() >= concurrency;
        if !idle {
            match jobs::claim(&db, LEASE_SECS).await {
                Ok(Some(job)) => {
                    running.spawn(process(db.clone(), job));
                }
                Ok(None) => idle = true,
                Err(e) => {
                    tracing::error!(error = %e, "could not claim a job");
                    idle = true;
                }
            }
        }
        let pause = if idle { POLL } else { Duration::ZERO };
        tokio::select! {
            biased;
            _ = &mut shutdown => break,
            _ = upkeep_due.tick() => {
                if let Err(e) = upkeep(&db).await {
                    tracing::error!(error = %e, "upkeep failed");
                }
            }
            Some(_) = running.join_next() => {}
            _ = sleep(pause) => {}
        }
    }
    tracing::info!(jobs = running.len(), "stopping, waiting for running jobs");
    while running.join_next().await.is_some() {}
}
