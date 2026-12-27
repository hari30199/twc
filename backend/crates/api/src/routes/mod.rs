mod admin;
mod auth;
mod identity;
mod users;

use crate::{endpoints::HEALTH, ApiError, AppState, Env};
use axum::{extract::State, routing::get, Json, Router};
use utoipa::{
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
    Modify, OpenApi, ToSchema,
};

pub(super) fn all(env: Env) -> Router<AppState> {
    Router::new()
        .route(HEALTH, get(health))
        .merge(admin::router())
        .merge(auth::router())
        .merge(users::router())
        .merge(identity::router(env))
}

#[derive(ToSchema, serde::Serialize)]
struct Health {
    status: &'static str,
}

#[utoipa::path(get,path = HEALTH,
    tag="health", operation_id="health",
    responses(
        (status=200,body=Health,example=json!({"status":"ok"})),
        (status=500,body=crate::routes::Failure)))]
async fn health(State(s): State<AppState>) -> Result<Json<Health>, ApiError> {
    twc_infrastructure::ping(&s.db).await?;
    Ok(Json(Health { status: "ok" }))
}

#[derive(ToSchema, serde::Serialize)]
#[schema(example=json!({"error":{"code":"unauthenticated","message":"Please sign in."}}))]
struct Failure {
    error: Detail,
}

#[derive(ToSchema, serde::Serialize)]
struct Detail {
    code: String,
    message: String,
}

struct Bearer;
impl Modify for Bearer {
    fn modify(&self, doc: &mut utoipa::openapi::OpenApi) {
        doc.components.get_or_insert_default().add_security_scheme(
            "staffBearer",
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
        doc.components.get_or_insert_default().add_security_scheme(
            "bearer",
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        health,
        auth::request_otp, auth::verify_otp, auth::logout,
        users::show, users::update,
        identity::mock,
        admin::me,
        admin::staff,
        admin::create_staff,
        admin::set_staff,
        admin::grants,
        admin::assign,
        admin::revoke,
        admin::roles,
        admin::create_role,
        admin::edit_role,
        admin::clone_role,
        admin::permissions,
        admin::audit
    ),
    modifiers(&Bearer)
)]
struct Contract;

pub fn openapi() -> utoipa::openapi::OpenApi {
    Contract::openapi()
}
