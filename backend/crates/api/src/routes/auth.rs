//! OTP sign-in and session logout.
use super::users::Me;
use crate::{auth::AuthUser, endpoints::auth, ApiError, AppState, Env};
use axum::{extract::State, http::StatusCode, routing::post, Json, Router};
use serde::Deserialize;
use twc_domain::{
    accounts::{Accounts, OTP_TTL_SECS, SESSION_TTL_SECS},
    Phone,
};
use utoipa::ToSchema;

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route(auth::OTP_REQUEST, post(request_otp))
        .route(auth::OTP_VERIFY, post(verify_otp))
        .route(auth::LOGOUT, post(logout))
}

fn parse_phone(raw: &str) -> Result<Phone, ApiError> {
    Phone::parse(raw).ok_or(ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_phone",
        "Enter a phone number with its country code, like +91.",
    ))
}

#[derive(ToSchema, serde::Serialize)]
struct Challenge {
    expires_in: i32,
    dev_code: String,
}
#[derive(ToSchema, serde::Serialize)]
#[schema(example=json!({"token":"<session-token>","expires_in":2592000,"user":{"id":"00000000-0000-4000-8000-000000000001","phone":"+12025550100","display_name":null,"identity_status":"not_started","account_status":"active","identity_is_mock":false,"created_at":"2026-01-01T00:00:00Z"}}))]
struct Session {
    token: String,
    expires_in: i32,
    user: Me,
}

#[derive(Deserialize, ToSchema)]
struct RequestOtp {
    phone: String,
}

/// Development returns the code directly. Production returns 503 until SMS delivery is available.
#[utoipa::path(post,path = auth::OTP_REQUEST,
    tag="v1::auth::otp::request", operation_id="auth_otp_request",
    request_body=RequestOtp,
    responses(
        (status=200,body=Challenge,example=json!({"expires_in":300,"dev_code":"123456"})),
        (status=422,body=super::Failure),
        (status=429,body=super::Failure),
        (status=503,body=super::Failure)))]
async fn request_otp(
    State(s): State<AppState>,
    Json(body): Json<RequestOtp>,
) -> Result<Json<Challenge>, ApiError> {
    // No SMS provider yet, so outside development nothing could deliver the code.
    if s.env != Env::Development {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "otp_unavailable",
            "Sign-in is not available yet.",
        ));
    }
    let phone = parse_phone(&body.phone)?;
    let code = twc_application::auth::request(&s.accounts(), &s.secret, &phone).await?;
    Ok(Json(Challenge {
        expires_in: OTP_TTL_SECS,
        dev_code: code,
    }))
}

#[derive(Deserialize, ToSchema)]
struct VerifyOtp {
    phone: String,
    code: String,
}

#[utoipa::path(post,path = auth::OTP_VERIFY,
    tag="v1::auth::otp::verify", operation_id="auth_otp_verify",
    request_body=VerifyOtp,
    responses(
        (status=200,body=Session),
        (status=401,body=super::Failure),
        (status=422,body=super::Failure)))]
async fn verify_otp(
    State(s): State<AppState>,
    Json(body): Json<VerifyOtp>,
) -> Result<Json<Session>, ApiError> {
    let phone = parse_phone(&body.phone)?;
    let (token, user) =
        twc_application::auth::verify(&s.accounts(), &s.secret, &phone, &body.code).await?;
    Ok(Json(Session {
        token,
        expires_in: SESSION_TTL_SECS,
        user: user.into(),
    }))
}

#[utoipa::path(post,path = auth::LOGOUT,
    tag="v1::auth::logout", operation_id="auth_logout",security(("bearer"=[])),
    responses(
        (status=204),
        (status=401,body=super::Failure)))]
async fn logout(State(s): State<AppState>, auth: AuthUser) -> Result<StatusCode, ApiError> {
    s.accounts().revoke_session(&auth.token_hash).await?;
    Ok(StatusCode::NO_CONTENT)
}
