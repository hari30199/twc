//! The signed-in user's own profile.
use crate::{auth::AuthUser, ApiError, AppState};
use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use twc_data::users::{self, User};
use twc_domain::IdentityStatus;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new().route("/v1/me", get(me).patch(update_me))
}

#[derive(Serialize)]
pub struct Me {
    id: Uuid,
    phone: String,
    display_name: Option<String>,
    account_status: String,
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
            identity_status: u.identity_status.0,
            identity_is_mock: u.identity_is_mock,
            created_at: u.created_at,
        }
    }
}

async fn me(auth: AuthUser) -> Json<Me> {
    Json(auth.user.into())
}

#[derive(Deserialize)]
struct UpdateMe {
    display_name: String,
}

async fn update_me(
    State(s): State<AppState>,
    auth: AuthUser,
    Json(body): Json<UpdateMe>,
) -> Result<Json<Me>, ApiError> {
    let name = body.display_name.trim();
    if !(1..=50).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_name",
            "Use a name between 1 and 50 characters.",
        ));
    }
    Ok(Json(
        users::set_display_name(&s.db, auth.user.id, name)
            .await?
            .into(),
    ))
}
