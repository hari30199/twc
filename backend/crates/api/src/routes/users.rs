//! The signed-in user’s profile.
use crate::{auth::AuthUser, endpoints::users, ApiError, AppState};
use axum::{extract::State, routing::get, Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use twc_domain::accounts::User;
use twc_domain::IdentityStatus;
use utoipa::ToSchema;
use uuid::Uuid;

pub(super) fn router() -> Router<AppState> {
    Router::new().route(users::ME, get(show).patch(update))
}

/// The profile as version 1 of the API returns it.
#[derive(Serialize, ToSchema)]
#[schema(example=json!({"id":"00000000-0000-4000-8000-000000000001","phone":"+12025550100","display_name":"Sam","identity_status":"pending","account_status":"active","identity_is_mock":true,"created_at":"2026-01-01T00:00:00Z"}))]
pub(super) struct Me {
    id: Uuid,
    phone: String,
    display_name: Option<String>,
    account_status: String,
    #[schema(value_type=String)]
    identity_status: IdentityStatus,
    identity_is_mock: bool,
    created_at: DateTime<Utc>,
}

impl From<User> for Me {
    fn from(u: User) -> Self {
        Self {
            id: u.id,
            phone: u.phone,
            display_name: u.display_name,
            account_status: u.account_status,
            identity_status: u.identity_status,
            identity_is_mock: u.identity_is_mock,
            created_at: u.created_at,
        }
    }
}

#[utoipa::path(get,path = users::ME,
    tag="v1::me::show", operation_id="me_show",security(("bearer"=[])),
    responses(
        (status=200,body=Me),
        (status=401,body=super::Failure)))]
async fn show(auth: AuthUser) -> Json<Me> {
    Json(auth.user.into())
}

#[derive(Deserialize, ToSchema)]
struct UpdateProfile {
    display_name: String,
}

#[utoipa::path(patch,path = users::ME,
    tag="v1::me::update", operation_id="me_update",
    request_body=UpdateProfile,security(("bearer"=[])),
    responses(
        (status=200,body=Me),
        (status=401,body=super::Failure),
        (status=422,body=super::Failure)))]
async fn update(
    State(s): State<AppState>,
    auth: AuthUser,
    Json(body): Json<UpdateProfile>,
) -> Result<Json<Me>, ApiError> {
    Ok(Json(
        twc_application::users::rename(&s.accounts(), &auth.user, &body.display_name)
            .await?
            .into(),
    ))
}
