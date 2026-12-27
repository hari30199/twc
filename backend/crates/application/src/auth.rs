use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use twc_domain::Phone;
use twc_domain::{accounts::Accounts, accounts::User};

fn new_otp() -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("system randomness");
    format!("{:06}", u64::from_le_bytes(b) % 1_000_000)
}

pub(crate) fn new_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("system randomness");
    hex::encode(b)
}

fn hash_otp(secret: &[u8], phone: &Phone, code: &str) -> String {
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

pub async fn request(
    repo: &impl Accounts,
    secret: &[u8],
    phone: &Phone,
) -> Result<String, crate::Error> {
    let code = new_otp();
    if !repo
        .create_otp(phone, &hash_otp(secret, phone, &code))
        .await
        .map_err(|_| crate::Error::Storage)?
    {
        return Err(crate::Error::Limited);
    }
    Ok(code)
}
pub async fn verify(
    repo: &impl Accounts,
    secret: &[u8],
    phone: &Phone,
    code: &str,
) -> Result<(String, User), crate::Error> {
    let token = new_token();
    let user = repo
        .login_with_otp(phone, &hash_otp(secret, phone, code), &hash_token(&token))
        .await
        .map_err(|_| crate::Error::Storage)?
        .ok_or(crate::Error::InvalidCode)?;
    Ok((token, user))
}
