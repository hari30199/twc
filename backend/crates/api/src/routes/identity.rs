//! Identity verification.
use super::profile::Me;
use crate::{auth::AuthUser, ApiError, AppState};
use axum::{extract::State, http::StatusCode, routing::post, Json, Router};
use serde::Deserialize;
use twc_domain::IdentityStatus;

/// Mount in development only.
pub fn mock_router() -> Router<AppState> {
    Router::new().route("/v1/identity/mock", post(mock_identity))
}

#[derive(Deserialize)]
struct MockIdentity {
    status: IdentityStatus,
}

/// Development only: stands in for a real provider's decisions.
async fn mock_identity(
    State(s): State<AppState>,
    auth: AuthUser,
    Json(body): Json<MockIdentity>,
) -> Result<Json<Me>, ApiError> {
    let user = twc_data::identity::mock_identity_transition(&s.db, auth.user.id, body.status)
        .await?
        .ok_or(ApiError::new(
            StatusCode::CONFLICT,
            "invalid_transition",
            "Identity status cannot change that way.",
        ))?;
    Ok(Json(user.into()))
}
