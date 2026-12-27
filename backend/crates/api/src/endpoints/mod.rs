//! Full paths shared by Axum and Utoipa. Merge feature routers at the root.
pub const HEALTH: &str = "/health";

// concat! needs literals, so keep the version prefix here.
macro_rules! v1 {
    ($path:literal) => {
        concat!("/v1", $path)
    };
}

pub mod admin;
pub mod auth;
pub mod identity;
pub mod users;
