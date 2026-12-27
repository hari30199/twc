use serde_json::json;
use sqlx::PgPool;
use std::time::Duration;
use twc_infrastructure::jobs::{enqueue, NewJob};
use uuid::Uuid;

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn cleans_up_and_retries_unknown_jobs(db: PgPool) {
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, phone) VALUES ($1, '+919876543210')")
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
    for (hash, days) in [("old", -1), ("live", 1)] {
        sqlx::query(
            "INSERT INTO sessions (id, user_id, token_hash, expires_at)
             VALUES ($1, $2, $3, now() + make_interval(days => $4))",
        )
        .bind(Uuid::new_v4())
        .bind(user)
        .bind(hash)
        .bind(days)
        .execute(&db)
        .await
        .unwrap();
    }
    let unknown = NewJob {
        kind: "unknown",
        payload: json!({}),
        priority: 0,
        dedupe_key: None,
    };
    enqueue(&mut db.acquire().await.unwrap(), unknown)
        .await
        .unwrap();

    let stop = tokio::time::sleep(Duration::from_secs(3));
    twc_worker::run(db.clone(), 2, stop).await;

    let sessions: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(sessions, ["live"]);
    let jobs: Vec<(String, String, i32)> =
        sqlx::query_as("SELECT kind, status, attempts FROM jobs ORDER BY kind")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(
        jobs,
        [
            ("cleanup".into(), "done".into(), 1),
            ("unknown".into(), "queued".into(), 1)
        ]
    );
}
