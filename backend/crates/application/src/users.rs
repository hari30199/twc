use crate::Error;
use twc_domain::{
    accounts::{display_name, Accounts, User},
    IdentityStatus,
};

pub async fn rename(repo: &impl Accounts, actor: &User, raw: &str) -> Result<User, Error> {
    let name = display_name(raw).ok_or(Error::InvalidName)?;
    repo.set_display_name(actor.id, name)
        .await
        .map_err(|_| Error::Storage)
}

pub async fn mock_identity(
    repo: &impl Accounts,
    actor: &User,
    status: IdentityStatus,
) -> Result<User, Error> {
    repo.mock_identity_transition(actor.id, status)
        .await
        .map_err(|_| Error::Storage)?
        .ok_or(Error::InvalidTransition)
}

pub fn authorize(user: &User, allow_mock: bool) -> Result<(), Error> {
    if user.account_status != "active" {
        return Err(Error::Suspended);
    }
    if user.identity_status != IdentityStatus::Verified || (user.identity_is_mock && !allow_mock) {
        return Err(Error::Unverified);
    }
    Ok(())
}
