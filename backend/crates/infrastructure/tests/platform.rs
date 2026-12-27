use serde_json::json;
use sqlx::PgPool;
use std::time::Duration;
use twc_infrastructure::{
    audit::{self, AuditEntry},
    cache::Cache,
    feature_flags::is_enabled,
    jobs::{self, NewJob},
};

async fn add(db: &PgPool, kind: &str, priority: i16, dedupe_key: Option<&str>) -> bool {
    let job = NewJob {
        kind,
        payload: json!({}),
        priority,
        dedupe_key,
    };
    jobs::enqueue(&mut db.acquire().await.unwrap(), job)
        .await
        .unwrap()
}

async fn run(db: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(db).await.unwrap();
}

async fn status(db: &PgPool) -> String {
    sqlx::query_scalar("SELECT status FROM jobs")
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn jobs_run_once_in_priority_order(db: PgPool) {
    assert!(add(&db, "media", 0, None).await);
    assert!(add(&db, "notify", 10, Some("a")).await);
    assert!(!add(&db, "notify", 10, Some("a")).await);

    let first = jobs::claim(&db, 60).await.unwrap().unwrap();
    let second = jobs::claim(&db, 60).await.unwrap().unwrap();
    assert_eq!(
        (first.kind.as_str(), second.kind.as_str()),
        ("notify", "media")
    );
    assert!(jobs::claim(&db, 60).await.unwrap().is_none());
    assert!(jobs::complete(&db, &first).await.unwrap());
    assert!(!jobs::complete(&db, &first).await.unwrap());
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn parallel_workers_never_share_a_job(db: PgPool) {
    for _ in 0..5 {
        add(&db, "x", 0, None).await;
    }
    let claims: Vec<_> = (0..5)
        .map(|_| {
            let db = db.clone();
            tokio::spawn(async move { jobs::claim(&db, 60).await.unwrap().map(|j| j.id) })
        })
        .collect();
    let mut ids = std::collections::HashSet::new();
    for c in claims {
        if let Some(id) = c.await.unwrap() {
            assert!(ids.insert(id));
        }
    }
    assert!(!ids.is_empty());
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn rolled_back_work_leaves_no_job(db: PgPool) {
    let mut tx = db.begin().await.unwrap();
    let job = NewJob {
        kind: "x",
        payload: json!({}),
        priority: 0,
        dedupe_key: None,
    };
    jobs::enqueue(&mut tx, job).await.unwrap();
    tx.rollback().await.unwrap();
    assert!(jobs::claim(&db, 60).await.unwrap().is_none());
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn failures_back_off_then_die(db: PgPool) {
    add(&db, "x", 0, None).await;
    for attempt in 1..=5 {
        let job = jobs::claim(&db, 60).await.unwrap().unwrap();
        assert_eq!(job.attempts, attempt);
        assert!(jobs::fail(&db, &job, "boom").await.unwrap());
        // Backed off, so not ready yet.
        assert!(jobs::claim(&db, 60).await.unwrap().is_none());
        run(&db, "UPDATE jobs SET run_at = now()").await;
    }
    assert_eq!(status(&db).await, "dead");
    assert!(jobs::claim(&db, 60).await.unwrap().is_none());
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn a_lost_lease_is_recovered_and_the_old_worker_ignored(db: PgPool) {
    add(&db, "x", 0, None).await;
    let old = jobs::claim(&db, 60).await.unwrap().unwrap();
    assert_eq!(jobs::recover_expired(&db).await.unwrap(), 0);
    run(
        &db,
        "UPDATE jobs SET lease_until = now() - interval '1 second'",
    )
    .await;
    assert_eq!(jobs::recover_expired(&db).await.unwrap(), 1);

    let new = jobs::claim(&db, 60).await.unwrap().unwrap();
    assert_eq!(new.id, old.id);
    assert!(!jobs::complete(&db, &old).await.unwrap());
    assert!(!jobs::fail(&db, &old, "late").await.unwrap());
    assert!(jobs::complete(&db, &new).await.unwrap());
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn features_are_off_until_enabled_and_regions_win(db: PgPool) {
    assert!(!is_enabled(&db, "rides", "IN-TN").await.unwrap());
    run(
        &db,
        "INSERT INTO feature_flags (key, region, enabled)
         VALUES ('rides', '*', true), ('rides', 'IN-KL', false)",
    )
    .await;
    assert!(is_enabled(&db, "rides", "IN-TN").await.unwrap());
    assert!(!is_enabled(&db, "rides", "IN-KL").await.unwrap());
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn audit_entries_cannot_be_changed(db: PgPool) {
    let entry = AuditEntry {
        actor: None,
        action: "flag.changed",
        target_type: "feature_flag",
        target_id: "rides",
        details: json!({ "enabled": true }),
    };
    audit::record(&mut db.acquire().await.unwrap(), entry)
        .await
        .unwrap();
    for sql in ["UPDATE audit_log SET action = 'x'", "DELETE FROM audit_log"] {
        assert!(sqlx::query(sql).execute(&db).await.is_err());
    }
}

#[tokio::test]
async fn rate_limit_counts_per_window() {
    let url = std::env::var("REDIS_URL").unwrap_or("redis://127.0.0.1:6380".into());
    let cache = Cache::new(&url).unwrap();
    cache
        .ping()
        .await
        .expect("Redis is needed: scripts/dev.sh start");
    let key = format!("test:{}", uuid::Uuid::new_v4());
    let window = Duration::from_millis(300);
    assert!(cache.allow(&key, 2, window).await);
    assert!(cache.allow(&key, 2, window).await);
    assert!(!cache.allow(&key, 2, window).await);
    tokio::time::sleep(window * 2).await;
    assert!(cache.allow(&key, 2, window).await);
}

#[tokio::test]
async fn rate_limit_allows_requests_when_redis_is_down() {
    let cache = Cache::new("redis://127.0.0.1:1").unwrap();
    assert!(cache.ping().await.is_err());
    assert!(cache.allow("x", 0, Duration::from_secs(1)).await);
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn migrations_are_repeatable_and_otp_lookup_is_indexed(db: PgPool) {
    twc_infrastructure::MIGRATOR.run(&db).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    // Verify index eligibility independently of statistics on an empty test database.
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    let plan:Vec<String>=sqlx::query_scalar("EXPLAIN SELECT id FROM otp_challenges WHERE phone = $1 ORDER BY created_at DESC LIMIT 1 FOR UPDATE")
.bind("+12025550100").fetch_all(&mut *tx).await.unwrap();
    assert!(
        plan.iter()
            .any(|line| line.contains("otp_challenges_phone_created")),
        "{plan:?}"
    );
}
