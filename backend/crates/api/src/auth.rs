use crate::{ApiError, AppState, Env};
use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts, StatusCode},
};
use twc_application::auth::hash_token;
use twc_domain::accounts::Accounts;
use twc_domain::accounts::User;

/// Any signed-in user, including unverified and suspended ones.
pub struct AuthUser {
    pub user: User,
    pub token_hash: String,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        const DENIED: ApiError = ApiError::new(
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "Please sign in.",
        );
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(DENIED)?;
        let token_hash = hash_token(token);
        let user = state
            .accounts()
            .user_by_session(&token_hash)
            .await?
            .ok_or(DENIED)?;
        Ok(Self { user, token_hash })
    }
}

/// Take this in any handler for a protected action (posting, trips, messages).
/// Status is read from the database on each request, so revocation is immediate.
pub struct VerifiedUser(pub User);

impl FromRequestParts<AppState> for VerifiedUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let AuthUser { user, .. } = AuthUser::from_request_parts(parts, state).await?;
        twc_application::users::authorize(&user, state.env == Env::Development)?;
        Ok(Self(user))
    }
}
