use serde_json::{json, Value};
#[test]
fn published_contract_matches_handlers() {
    let spec = serde_json::to_value(twc_api::openapi()).unwrap();
    let published: Value =
        serde_json::from_str(include_str!("../contracts/openapi/twc.json")).unwrap();
    assert_eq!(published, spec, "regenerate with scripts/openapi.sh");
    for (path, method, protected) in [
        ("/health", "get", false),
        ("/v1/auth/otp/request", "post", false),
        ("/v1/auth/otp/verify", "post", false),
        ("/v1/auth/logout", "post", true),
        ("/v1/me", "get", true),
        ("/v1/me", "patch", true),
        ("/v1/identity/mock", "post", true),
    ] {
        let op = &spec["paths"][path][method];
        assert!(op["responses"].is_object());
        if protected {
            assert_eq!(op["security"], json!([{"bearer":[]}]))
        }
    }
}

#[tokio::test]
async fn axum_methods_match_openapi_in_each_environment() {
    use axum::{
        body::Body,
        http::{header::ALLOW, Request, StatusCode},
    };
    use std::collections::BTreeSet;
    use tower::ServiceExt;
    use twc_api::{endpoints::identity, router, AppState, Env};
    use twc_infrastructure::cache::Cache;

    let spec = serde_json::to_value(twc_api::openapi()).unwrap();
    for env in [Env::Development, Env::Production] {
        // OPTIONS exercises Axum's method matching without running handlers or opening connections.
        let app = router(AppState {
            db: sqlx::PgPool::connect_lazy("postgres://localhost/twc").unwrap(),
            cache: Cache::new("redis://127.0.0.1:6380").unwrap(),
            env,
            secret: Default::default(),
        });
        for (path, item) in spec["paths"].as_object().unwrap() {
            let uri = path
                .replace("{staff_id}", "00000000-0000-4000-8000-000000000001")
                .replace("{role_id}", "00000000-0000-4000-8000-000000000002");
            if path.starts_with("/v1/admin/") {
                for op in item.as_object().unwrap().values() {
                    assert_eq!(op["security"], json!([{"staffBearer":[]}]));
                }
            }
            let req = Request::builder()
                .method("OPTIONS")
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(req).await.unwrap();
            if env == Env::Production && path == identity::MOCK {
                assert_eq!(response.status(), StatusCode::NOT_FOUND);
                continue;
            }
            assert_eq!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "{env:?} {path}"
            );
            let actual: BTreeSet<_> = response.headers()[ALLOW]
                .to_str()
                .unwrap()
                .split(',')
                .map(str::trim)
                .map(str::to_owned)
                .collect();
            let mut expected: BTreeSet<_> = item
                .as_object()
                .unwrap()
                .iter()
                .filter(|(_, op)| op.get("responses").is_some())
                .map(|(method, _)| method.to_ascii_uppercase())
                .collect();
            if expected.contains("GET") {
                expected.insert("HEAD".into());
            }
            assert_eq!(actual, expected, "{env:?} {path}");
        }
    }
}
