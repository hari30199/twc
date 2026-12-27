//! One module per feature, each with its own `router()`.
mod auth;
mod health;
mod identity;
mod profile;

use crate::{AppState, Env};
use axum::Router;

pub fn all(env: Env) -> Router<AppState> {
    let app = Router::new()
        .merge(health::router())
        .merge(auth::router())
        .merge(profile::router());
    match env {
        Env::Development => app.merge(identity::mock_router()),
        Env::Production => app,
    }
}
