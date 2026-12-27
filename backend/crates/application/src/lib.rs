pub mod auth;
pub mod users;
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("suspended account")]
    Suspended,
    #[error("verification required")]
    Unverified,
    #[error("storage failure")]
    Storage,
    #[error("invalid name")]
    InvalidName,
    #[error("invalid transition")]
    InvalidTransition,
    #[error("request limit reached")]
    Limited,
    #[error("invalid code")]
    InvalidCode,
}
pub mod admin;
