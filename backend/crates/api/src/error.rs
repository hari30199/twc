use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

/// `code` is stable for clients; `message` is for people.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: &'static str,
}

impl ApiError {
    pub const fn new(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self {
            status,
            code,
            message,
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(_: sqlx::Error) -> Self {
        internal()
    }
}
fn internal() -> ApiError {
    tracing::error!("database operation failed");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "Something went wrong.",
    )
}
impl From<twc_application::Error> for ApiError {
    fn from(e: twc_application::Error) -> Self {
        use twc_application::Error::*;
        match e {
            Storage => internal(),
            Suspended => ApiError::new(
                StatusCode::FORBIDDEN,
                "account_suspended",
                "This account is suspended.",
            ),
            Unverified => ApiError::new(
                StatusCode::FORBIDDEN,
                "identity_verification_required",
                "Verify your identity to do this.",
            ),
            Limited => ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_codes",
                "Too many codes requested. Try again in 15 minutes.",
            ),
            InvalidCode => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "invalid_code",
                "That code is wrong or has expired.",
            ),
            InvalidName => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_name",
                "Use a name between 1 and 50 characters.",
            ),
            InvalidTransition => ApiError::new(
                StatusCode::CONFLICT,
                "invalid_transition",
                "Identity status cannot change that way.",
            ),
        }
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({ "error": { "code": self.code, "message": self.message } });
        (self.status, Json(body)).into_response()
    }
}
