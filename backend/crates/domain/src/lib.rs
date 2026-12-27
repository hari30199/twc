//! Business rules with no I/O. One module per concept.
mod identity;
mod phone;

pub use identity::IdentityStatus;
pub use phone::Phone;
pub mod accounts;
pub mod admin;
