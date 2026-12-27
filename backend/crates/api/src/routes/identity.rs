//! Mock verification is available only in development.
use super::users::Me;
use crate::{auth::AuthUser, endpoints::identity, ApiError, AppState, Env};
use axum::{extract::State, routing::post, Json, Router};
use serde::Deserialize;
use twc_domain::IdentityStatus;
use utoipa::ToSchema;

pub(super) fn router(env: Env) -> Router<AppState> {
    match env {
        Env::Development => Router::new().route(identity::MOCK, post(mock)),
        Env::Production => Router::new(),
    }
}

#[derive(Deserialize, ToSchema)]
struct MockIdentity {
    #[schema(value_type=String)]
    status: IdentityStatus,
}

/// Development only: stands in for a real provider's decisions.
#[utoipa::path(post,path = identity::MOCK,
    tag="v1::identity::mock", operation_id="identity_mock",
    request_body=MockIdentity,security(("bearer"=[])),
    responses(
        (status=200,body=Me),
        (status=401,body=super::Failure),
        (status=409,body=super::Failure)))]
async fn mock(
    State(s): State<AppState>,
    auth: AuthUser,
    Json(body): Json<MockIdentity>,
) -> Result<Json<Me>, ApiError> {
    let user =
        twc_application::users::mock_identity(&s.accounts(), &auth.user, body.status).await?;
    Ok(Json(user.into()))
}
