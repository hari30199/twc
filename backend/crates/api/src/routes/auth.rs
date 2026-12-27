//! Phone sign-in and sign-out.
use super::profile::Me;
use crate::{
    auth::{hash_otp, hash_token, new_otp, new_token, AuthUser},
    ApiError, AppState, Env,
};
use axum::{extract::State, http::StatusCode, routing::post, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use twc_data::auth as store;
use twc_domain::Phone;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/auth/otp/request", post(request_otp))
        .route("/v1/auth/otp/verify", post(verify_otp))
        .route("/v1/auth/logout", post(logout))
}

fn parse_phone(raw: &str) -> Result<Phone, ApiError> {
    Phone::parse(raw).ok_or(ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_phone",
        "Enter a phone number with its country code, like +91.",
    ))
}

#[derive(Deserialize)]
struct OtpRequest {
    phone: String,
}

async fn request_otp(
    State(s): State<AppState>,
    Json(body): Json<OtpRequest>,
) -> Result<Json<Value>, ApiError> {
    // No SMS provider yet, so outside development nothing could deliver the code.
    if s.env != Env::Development {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "otp_unavailable",
            "Sign-in is not available yet.",
        ));
    }
    let phone = parse_phone(&body.phone)?;
    let code = new_otp();
    if !store::create_otp(&s.db, &phone, &hash_otp(&s.secret, &phone, &code)).await? {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_codes",
            "Too many codes requested. Try again in 15 minutes.",
        ));
    }
    Ok(Json(
        json!({ "expires_in": store::OTP_TTL_SECS, "dev_code": code }),
    ))
}

#[derive(Deserialize)]
struct OtpVerify {
    phone: String,
    code: String,
}

async fn verify_otp(
    State(s): State<AppState>,
    Json(body): Json<OtpVerify>,
) -> Result<Json<Value>, ApiError> {
    let phone = parse_phone(&body.phone)?;
    let token = new_token();
    let code_hash = hash_otp(&s.secret, &phone, &body.code);
    let user = store::login_with_otp(&s.db, &phone, &code_hash, &hash_token(&token))
        .await?
        .ok_or(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "invalid_code",
            "That code is wrong or has expired.",
        ))?;
    Ok(Json(json!({
        "token": token,
        "expires_in": store::SESSION_TTL_SECS,
        "user": Me::from(user),
    })))
}

async fn logout(State(s): State<AppState>, auth: AuthUser) -> Result<StatusCode, ApiError> {
    store::revoke_session(&s.db, &auth.token_hash).await?;
    Ok(StatusCode::NO_CONTENT)
}
