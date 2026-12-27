use axum::{
    body::Body,
    http::{Request, StatusCode},
    routing::post,
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;
use twc_api::{auth::VerifiedUser, router, AppState, Env};
use twc_infrastructure::cache::Cache;

const PHONE: &str = "+919876543210";

fn app(db: &PgPool, env: Env) -> Router {
    let state = AppState {
        db: db.clone(),
        // No route here uses Redis; connections are only made on first use.
        cache: Cache::new("redis://127.0.0.1:6380").unwrap(),
        env,
        secret: b"test-secret".to_vec().into(),
    };
    // Stand-in for any protected action until trips exist.
    let protected = Router::new()
        .route(
            "/protected",
            post(|_: VerifiedUser| async { StatusCode::OK }),
        )
        .with_state(state.clone());
    router(state).merge(protected)
}

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn request_code(app: &Router) -> String {
    let (status, body) = call(
        app,
        "POST",
        "/v1/auth/otp/request",
        "",
        json!({ "phone": PHONE }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["dev_code"].as_str().unwrap().into()
}

async fn verify(app: &Router, code: &str) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        "/v1/auth/otp/verify",
        "",
        json!({ "phone": PHONE, "code": code }),
    )
    .await
}

async fn login(app: &Router) -> String {
    let code = request_code(app).await;
    let (status, body) = verify(app, &code).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["token"].as_str().unwrap().into()
}

async fn set_identity(app: &Router, token: &str, status: &str) -> StatusCode {
    call(
        app,
        "POST",
        "/v1/identity/mock",
        token,
        json!({ "status": status }),
    )
    .await
    .0
}

fn wrong(code: &str) -> &'static str {
    if code == "000000" {
        "000001"
    } else {
        "000000"
    }
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn login_profile_and_logout(db: PgPool) {
    let app = app(&db, Env::Development);
    let token = login(&app).await;
    let (_, me) = call(&app, "GET", "/v1/me", &token, Value::Null).await;
    assert_eq!(me["identity_status"], "not_started");

    let (status, me) = call(
        &app,
        "PATCH",
        "/v1/me",
        &token,
        json!({ "display_name": "  Asha " }),
    )
    .await;
    assert_eq!(
        (status, &me["display_name"]),
        (StatusCode::OK, &json!("Asha"))
    );
    let (status, _) = call(
        &app,
        "PATCH",
        "/v1/me",
        &token,
        json!({ "display_name": " " }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // A second login is the same person.
    let second = login(&app).await;
    let (_, again) = call(&app, "GET", "/v1/me", &second, Value::Null).await;
    assert_eq!(again["id"], me["id"]);

    // Logout ends only that session.
    assert_eq!(
        call(&app, "POST", "/v1/auth/logout", &token, Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, "GET", "/v1/me", &token, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, "GET", "/v1/me", &second, Value::Null).await.0,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn codes_are_single_use_and_expire(db: PgPool) {
    let app = app(&db, Env::Development);
    let code = request_code(&app).await;
    assert_eq!(verify(&app, &code).await.0, StatusCode::OK);
    assert_eq!(verify(&app, &code).await.0, StatusCode::UNAUTHORIZED);

    let code = request_code(&app).await;
    sqlx::query("UPDATE otp_challenges SET expires_at = now()")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(verify(&app, &code).await.0, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn parallel_guesses_lock_the_code(db: PgPool) {
    let app = app(&db, Env::Development);
    let code = request_code(&app).await;
    let guesses: Vec<_> = (0..5)
        .map(|_| {
            let (app, bad) = (app.clone(), wrong(&code));
            tokio::spawn(async move { verify(&app, bad).await.0 })
        })
        .collect();
    for g in guesses {
        assert_eq!(g.await.unwrap(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(verify(&app, &code).await.0, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn parallel_code_requests_respect_the_limit(db: PgPool) {
    let app = app(&db, Env::Development);
    let calls: Vec<_> = (0..8)
        .map(|_| {
            let app = app.clone();
            tokio::spawn(async move {
                call(
                    &app,
                    "POST",
                    "/v1/auth/otp/request",
                    "",
                    json!({ "phone": PHONE }),
                )
                .await
                .0
            })
        })
        .collect();
    let mut ok = 0;
    for c in calls {
        match c.await.unwrap() {
            StatusCode::OK => ok += 1,
            s => assert_eq!(s, StatusCode::TOO_MANY_REQUESTS),
        }
    }
    assert_eq!(ok, 3);
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn only_verified_active_users_pass_the_guard(db: PgPool) {
    let app = app(&db, Env::Development);
    assert_eq!(
        call(&app, "POST", "/protected", "nope", Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );

    let token = login(&app).await;
    let (status, body) = call(&app, "POST", "/protected", &token, Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "identity_verification_required");

    assert_eq!(
        set_identity(&app, &token, "verified").await,
        StatusCode::CONFLICT
    );
    assert_eq!(set_identity(&app, &token, "pending").await, StatusCode::OK);
    assert_eq!(set_identity(&app, &token, "verified").await, StatusCode::OK);
    assert_eq!(
        call(&app, "POST", "/protected", &token, Value::Null)
            .await
            .0,
        StatusCode::OK
    );

    sqlx::query("UPDATE users SET account_status = 'suspended'")
        .execute(&db)
        .await
        .unwrap();
    let (_, body) = call(&app, "POST", "/protected", &token, Value::Null).await;
    assert_eq!(body["error"]["code"], "account_suspended");
    sqlx::query("UPDATE users SET account_status = 'active'")
        .execute(&db)
        .await
        .unwrap();

    // Revocation blocks protected actions at once but keeps account access.
    assert_eq!(set_identity(&app, &token, "revoked").await, StatusCode::OK);
    assert_eq!(
        call(&app, "POST", "/protected", &token, Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, "GET", "/v1/me", &token, Value::Null).await.0,
        StatusCode::OK
    );

    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM identity_events")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(events, 3);
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn production_rejects_mocks(db: PgPool) {
    let dev = app(&db, Env::Development);
    let token = login(&dev).await;
    set_identity(&dev, &token, "pending").await;
    assert_eq!(set_identity(&dev, &token, "verified").await, StatusCode::OK);

    let prod = app(&db, Env::Production);
    assert_eq!(
        call(&prod, "POST", "/protected", &token, Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        set_identity(&prod, &token, "expired").await,
        StatusCode::NOT_FOUND
    );
    let (status, body) = call(
        &prod,
        "POST",
        "/v1/auth/otp/request",
        "",
        json!({ "phone": PHONE }),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body.get("dev_code").is_none());
}
