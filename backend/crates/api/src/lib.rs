//! HTTP API: phone login, sessions, profile and identity checks.
pub mod auth;
pub mod endpoints;
mod error;
mod routes;

use axum::{extract::Request, Router};
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use tower_http::{
    limit::RequestBodyLimitLayer,
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, RequestId, SetRequestIdLayer},
    timeout::TimeoutLayer,
    trace::TraceLayer,
};
use twc_infrastructure::cache::Cache;

pub use error::ApiError;
pub use twc_common::Env;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    /// Rate limits and other short-lived data. Never the source of truth.
    pub cache: Cache,
    pub env: Env,
    /// Keys the hashes of OTP codes, which are too short to hash unkeyed.
    pub secret: Arc<[u8]>,
}

pub fn router(state: AppState) -> Router {
    routes::all(state.env)
        .with_state(state)
        .layer(tower::limit::GlobalConcurrencyLimitLayer::new(256))
        .layer(RequestBodyLimitLayer::new(64 * 1024))
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(10),
        ))
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(TraceLayer::new_for_http().make_span_with(request_span))
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
}

/// Puts the `x-request-id` response header on every log line for the request.
/// Logs the path without its query string, which can hold personal data.
fn request_span(req: &Request) -> tracing::Span {
    let id = req
        .extensions()
        .get::<RequestId>()
        .and_then(|id| id.header_value().to_str().ok())
        .unwrap_or_default();
    tracing::info_span!("request", id, method = %req.method(), path = req.uri().path())
}
impl AppState {
    fn accounts(&self) -> twc_infrastructure::accounts::Postgres<'_> {
        twc_infrastructure::accounts::Postgres(&self.db)
    }
}
pub use routes::openapi;
