use axum::{body::Body, http::Request, Router};
use chrono::{Duration, Utc};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;
use twc_api::{endpoints::admin::*, router, AppState, Env};
use twc_application::{admin::new_staff_token, auth::hash_token};
use twc_infrastructure::{
    admin::{provision, Provision},
    cache::Cache,
};
use uuid::Uuid;

struct Client {
    app: Router,
    token: String,
    id: Uuid,
}

fn at(template: &str, key: &str, id: Uuid) -> String {
    template.replace(key, &id.to_string())
}
fn assignment(staff: Uuid, role: Uuid) -> String {
    at(&at(ASSIGNMENT, "{staff_id}", staff), "{role_id}", role)
}
fn id(body: Value) -> Uuid {
    body["id"].as_str().unwrap().parse().unwrap()
}

impl Client {
    async fn root(db: &PgPool) -> Self {
        let app = router(AppState {
            db: db.clone(),
            env: Env::Development,
            secret: Default::default(),
            cache: Cache::new("redis://127.0.0.1:6380").unwrap(),
        });
        let token = new_staff_token();
        let id = provision(
            db,
            Provision::Bootstrap("Owner".into()),
            &hash_token(&token),
        )
        .await
        .unwrap();
        Self { app, token, id }
    }
    async fn new_staff(&self, db: &PgPool) -> Self {
        let id = id(self
            .call("POST", STAFF, json!({"name":"Operator"}), 200)
            .await);
        let token = new_staff_token();
        provision(db, Provision::Rotate(id), &hash_token(&token))
            .await
            .unwrap();
        Self {
            app: self.app.clone(),
            token,
            id,
        }
    }
    async fn call(&self, method: &str, path: &str, body: Value, status: u16) -> Value {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json");
        if !self.token.is_empty() {
            req = req.header("authorization", format!("Bearer {}", self.token));
        }
        let response = self
            .app
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let actual = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(actual, status, "{method} {path}: {bytes:?}");
        serde_json::from_slice(&bytes).unwrap()
    }
    async fn role(&self, name: &str) -> Uuid {
        let list = self.call("GET", ROLES, Value::Null, 200).await;
        id(list
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap()
            .clone())
    }
    async fn assign(&self, staff: Uuid, role: Uuid) {
        self.call("PUT", &assignment(staff, role), json!({}), 200)
            .await;
    }
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn separate_realm_deny_by_default_and_resource_scope(db: PgPool) {
    let root = Client::root(&db).await;
    assert!(provision(
        &db,
        Provision::Bootstrap("Duplicate".into()),
        &hash_token(&new_staff_token())
    )
    .await
    .is_err());
    assert_eq!(
        root.call("GET", ROLES, Value::Null, 200)
            .await
            .as_array()
            .unwrap()
            .len(),
        13
    );
    for token in [String::new(), "a".repeat(64), new_staff_token()] {
        let invalid = Client {
            app: root.app.clone(),
            id: root.id,
            token,
        };
        invalid.call("GET", STAFF, Value::Null, 401).await;
    }
    root.call("GET", "/v1/me", Value::Null, 401).await;
    let staff = root.new_staff(&db).await;
    let own = staff
        .call("GET", &at(GRANTS, "{staff_id}", staff.id), Value::Null, 200)
        .await;
    assert_eq!(own["permissions"], json!([]));
    staff
        .call("GET", &at(GRANTS, "{staff_id}", root.id), Value::Null, 403)
        .await;
    staff.call("GET", STAFF, Value::Null, 403).await;
    staff.call("GET", AUDIT, Value::Null, 403).await;
    root.assign(staff.id, root.role("Admin").await).await;
    staff.call("GET", STAFF, Value::Null, 200).await;
    staff
        .call(
            "PUT",
            &assignment(staff.id, root.role("Super Admin").await),
            json!({}),
            403,
        )
        .await;
    staff
        .call(
            "POST",
            ROLES,
            json!({"name":"Escalate","permissions":["roles.assign"]}),
            403,
        )
        .await;
    staff
        .call(
            "PATCH",
            &at(STAFF_ACCOUNT, "{staff_id}", root.id),
            json!({"enabled":false}),
            403,
        )
        .await;
    let path = at(STAFF_ACCOUNT, "{staff_id}", staff.id);
    for enabled in [false, true] {
        root.call("PATCH", &path, json!({"enabled":enabled}), 200)
            .await;
        staff.call("GET", ME, Value::Null, 401).await;
    }
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn custom_clone_multiple_roles_and_live_revocation(db: PgPool) {
    let root = Client::root(&db).await;
    let staff = root.new_staff(&db).await;
    let original = id(root
        .call(
            "POST",
            ROLES,
            json!({"name":"Readers","permissions":["audit.read"]}),
            200,
        )
        .await);
    let copy = id(root
        .call(
            "POST",
            &at(CLONE, "{role_id}", original),
            json!({"name":"Night"}),
            200,
        )
        .await);
    let role = at(ROLE, "{role_id}", copy);
    root.assign(staff.id, copy).await;
    let analyst = root.role("Analyst").await;
    root.assign(staff.id, analyst).await;
    let view = staff.call("GET", ME, Value::Null, 200).await;
    assert_eq!(view["permissions"], json!(["analytics.read", "audit.read"]));
    staff.call("GET", AUDIT, Value::Null, 200).await;
    root.call("PATCH", &role, json!({"enabled":false}), 200)
        .await;
    staff.call("GET", AUDIT, Value::Null, 403).await;
    root.call("PATCH", &role, json!({"enabled":true}), 200)
        .await;
    staff.call("GET", AUDIT, Value::Null, 200).await;
    root.call(
        "PATCH",
        &role,
        json!({"name":"Night reader","permissions":["roles.read"]}),
        200,
    )
    .await;
    staff.call("GET", AUDIT, Value::Null, 403).await;
    staff.call("GET", PERMISSIONS, Value::Null, 200).await;
    root.call("DELETE", &assignment(staff.id, copy), Value::Null, 200)
        .await;
    staff.call("GET", PERMISSIONS, Value::Null, 403).await;
    root.assign(staff.id, original).await;
    staff.call("GET", AUDIT, Value::Null, 200).await;
    let grants = root
        .call("GET", &at(GRANTS, "{staff_id}", staff.id), Value::Null, 200)
        .await;
    assert_eq!(grants["assignments"].as_array().unwrap().len(), 2);
    assert_eq!(grants["permissions"], view["permissions"]);
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn temporary_access_and_token_expiry(db: PgPool) {
    let root = Client::root(&db).await;
    let staff = root.new_staff(&db).await;
    let path = assignment(staff.id, root.role("Auditor").await);
    root.call(
        "PUT",
        &path,
        json!({"expires_at":Utc::now()-Duration::hours(1)}),
        422,
    )
    .await;
    root.call(
        "PUT",
        &path,
        json!({"expires_at":Utc::now()+Duration::hours(1)}),
        200,
    )
    .await;
    staff.call("GET", AUDIT, Value::Null, 200).await;
    sqlx::query(
        "UPDATE admin_staff_roles SET expires_at=now()-interval '1 second' WHERE staff_id=$1",
    )
    .bind(staff.id)
    .execute(&db)
    .await
    .unwrap();
    staff.call("GET", AUDIT, Value::Null, 403).await;
    assert_eq!(
        staff.call("GET", ME, Value::Null, 200).await["permissions"],
        json!([])
    );
    sqlx::query("UPDATE admin_staff SET token_expires_at=now() WHERE id=$1")
        .bind(staff.id)
        .execute(&db)
        .await
        .unwrap();
    staff.call("GET", ME, Value::Null, 401).await;
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn immutable_super_and_concurrent_last_admin_protection(db: PgPool) {
    let root = Client::root(&db).await;
    let role = root.role("Super Admin").await;
    let own = assignment(root.id, role);
    root.call("DELETE", &own, Value::Null, 409).await;
    root.call(
        "PATCH",
        &at(STAFF_ACCOUNT, "{staff_id}", root.id),
        json!({"enabled":false}),
        409,
    )
    .await;
    root.call(
        "PUT",
        &own,
        json!({"expires_at":Utc::now()+Duration::hours(1)}),
        422,
    )
    .await;
    root.call(
        "PATCH",
        &at(ROLE, "{role_id}", role),
        json!({"enabled":false}),
        403,
    )
    .await;
    root.call(
        "POST",
        &at(CLONE, "{role_id}", role),
        json!({"name":"Copy"}),
        422,
    )
    .await;
    root.call(
        "POST",
        ROLES,
        json!({"name":"Custom","permissions":["roles.assign"]}),
        422,
    )
    .await;
    let pending = id(root
        .call("POST", STAFF, json!({"name":"Pending"}), 200)
        .await);
    root.assign(pending, role).await;
    root.call("DELETE", &own, Value::Null, 409).await;
    root.call("DELETE", &assignment(pending, role), Value::Null, 200)
        .await;
    let other = root.new_staff(&db).await;
    root.assign(other.id, role).await;
    let pool = &db;
    let remove = |client: Client| async move {
        twc_infrastructure::admin::change(
            pool,
            &hash_token(&client.token),
            twc_application::admin::Change::Revoke {
                staff: client.id,
                role,
            },
        )
        .await
    };
    let (a, b) = tokio::join!(remove(root), remove(other));
    assert!(matches!(
        (a, b),
        (Ok(_), Err(twc_infrastructure::admin::Error::LastSuper))
            | (Err(twc_infrastructure::admin::Error::LastSuper), Ok(_))
    ));
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn audit_commit_and_rollback(db: PgPool) {
    let root = Client::root(&db).await;
    let staff = root.new_staff(&db).await;
    let role = root.role("Analyst").await;
    root.assign(staff.id, role).await;
    let events = root.call("GET", AUDIT, Value::Null, 200).await;
    assert_eq!(events[0]["action"], "admin.role_assigned");
    assert_eq!(events[0]["actor_id"], json!(root.id));
    assert_eq!(events[0]["target_id"], json!(staff.id));
    assert!(!events.to_string().contains(&root.token));
    assert_eq!(events.as_array().unwrap().len(), 4);
    sqlx::query(
        "ALTER TABLE audit_log ADD CONSTRAINT reject_revoke CHECK(action <> 'admin.role_revoked')",
    )
    .execute(&db)
    .await
    .unwrap();
    root.call("DELETE", &assignment(staff.id, role), Value::Null, 500)
        .await;
    assert_eq!(
        staff.call("GET", ME, Value::Null, 200).await["permissions"],
        json!(["analytics.read"])
    );
}

#[sqlx::test(migrator = "twc_infrastructure::MIGRATOR")]
async fn rotation_and_invalid_role_edits_fail_closed(db: PgPool) {
    let mut root = Client::root(&db).await;
    let fresh = new_staff_token();
    provision(&db, Provision::Rotate(root.id), &hash_token(&fresh))
        .await
        .unwrap();
    root.call("GET", ME, Value::Null, 401).await;
    root.token = fresh;
    let role = id(root
        .call(
            "POST",
            ROLES,
            json!({"name":"Limited","permissions":["audit.read"]}),
            200,
        )
        .await);
    let path = at(ROLE, "{role_id}", role);
    for permissions in [
        json!(["staff.manage"]),
        json!(["does.not.exist"]),
        json!(["audit.read", "audit.read"]),
    ] {
        root.call(
            "PATCH",
            &path,
            json!({"permissions":permissions,"name":"Changed"}),
            422,
        )
        .await;
    }
    let roles = root.call("GET", ROLES, Value::Null, 200).await;
    let original = roles
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(role))
        .unwrap();
    assert_eq!(original["name"], "Limited");
    assert_eq!(original["permissions"], json!(["audit.read"]));
}
