//! PostgreSQL job queue with leases, retries and dead-lettering.
//! Delivery is at least once, so handlers must be safe to repeat.
use serde_json::Value;
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

const MAX_BACKOFF_SECS: i32 = 3600;

pub struct NewJob<'a> {
    pub kind: &'a str,
    pub payload: Value,
    /// Higher runs first. Keep media work below notifications.
    pub priority: i16,
    /// A second job with the same kind and key is ignored while the first is on record.
    pub dedupe_key: Option<&'a str>,
}

#[derive(Debug, FromRow)]
pub struct Job {
    pub id: Uuid,
    pub kind: String,
    pub payload: Value,
    pub attempts: i32,
    lease_token: Uuid,
}

/// Takes a connection so callers can enqueue inside their own transaction.
/// Returns false for a duplicate.
pub async fn enqueue(conn: &mut PgConnection, job: NewJob<'_>) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "INSERT INTO jobs (id, kind, payload, priority, dedupe_key) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (kind, dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(job.kind)
    .bind(job.payload)
    .bind(job.priority)
    .bind(job.dedupe_key)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Returns jobs whose worker vanished to the queue, or buries them if out of attempts.
pub async fn recover_expired(db: &PgPool) -> sqlx::Result<u64> {
    let done = sqlx::query(
        "UPDATE jobs SET
            status = CASE WHEN attempts >= max_attempts THEN 'dead' ELSE 'queued' END,
            finished_at = CASE WHEN attempts >= max_attempts THEN now() END,
            last_error = 'lease expired', lease_token = NULL, lease_until = NULL
         WHERE status = 'running' AND lease_until < now()",
    )
    .execute(db)
    .await?;
    Ok(done.rows_affected())
}

/// Leases the next ready job. Parallel workers never receive the same one.
pub async fn claim(db: &PgPool, lease_secs: i32) -> sqlx::Result<Option<Job>> {
    sqlx::query_as(
        "UPDATE jobs SET status = 'running', attempts = attempts + 1,
            lease_token = $1, lease_until = now() + make_interval(secs => $2)
         WHERE id = (
            SELECT id FROM jobs WHERE status = 'queued' AND run_at <= now()
            ORDER BY priority DESC, run_at LIMIT 1 FOR UPDATE SKIP LOCKED)
         RETURNING id, kind, payload, attempts, lease_token",
    )
    .bind(Uuid::new_v4())
    .bind(lease_secs)
    .fetch_optional(db)
    .await
}

/// Returns false if the lease was lost to another worker.
pub async fn complete(db: &PgPool, job: &Job) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE jobs SET status = 'done', finished_at = now(), last_error = NULL,
            lease_token = NULL, lease_until = NULL
         WHERE id = $1 AND lease_token = $2",
    )
    .bind(job.id)
    .bind(job.lease_token)
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Schedules a retry with exponential backoff, or buries the job after its last attempt.
/// Returns false if the lease was lost to another worker.
pub async fn fail(db: &PgPool, job: &Job, error: &str) -> sqlx::Result<bool> {
    let backoff = 5i32
        .saturating_mul(2i32.saturating_pow(job.attempts.max(1) as u32 - 1))
        .min(MAX_BACKOFF_SECS);
    let done = sqlx::query(
        "UPDATE jobs SET
            status = CASE WHEN attempts >= max_attempts THEN 'dead' ELSE 'queued' END,
            finished_at = CASE WHEN attempts >= max_attempts THEN now() END,
            run_at = now() + make_interval(secs => $3), last_error = $4,
            lease_token = NULL, lease_until = NULL
         WHERE id = $1 AND lease_token = $2",
    )
    .bind(job.id)
    .bind(job.lease_token)
    .bind(backoff)
    .bind(error)
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}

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
