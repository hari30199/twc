use crate::{ApiError, AppState, Env};
use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts, StatusCode},
};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use twc_data::users::User;
use twc_domain::{IdentityStatus, Phone};

pub fn new_otp() -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("system randomness");
    format!("{:06}", u64::from_le_bytes(b) % 1_000_000)
}

pub fn new_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("system randomness");
    hex::encode(b)
}

pub fn hash_otp(secret: &[u8], phone: &Phone, code: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("any key length works");
    mac.update(phone.as_str().as_bytes());
    mac.update(b":");
    mac.update(code.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// Tokens carry 256 random bits, so a plain hash is enough.
pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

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
        let user = twc_data::auth::user_by_session(&state.db, &token_hash)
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
        if user.account_status != "active" {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "account_suspended",
                "This account is suspended.",
            ));
        }
        let mock_in_production = user.identity_is_mock && state.env == Env::Production;
        if user.identity_status.0 != IdentityStatus::Verified || mock_in_production {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "identity_verification_required",
                "Verify your identity to do this.",
            ));
        }
        Ok(Self(user))
    }
}
