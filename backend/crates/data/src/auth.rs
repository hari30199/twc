//! Sign-in codes and sessions.
use crate::users::{User, USER_COLUMNS};
use sqlx::PgPool;
use twc_domain::Phone;
use uuid::Uuid;

pub const OTP_TTL_SECS: i32 = 300;
pub const OTP_MAX_ATTEMPTS: i32 = 5;
pub const OTP_WINDOW_SECS: i32 = 900;
pub const OTP_MAX_PER_WINDOW: i64 = 3;
pub const SESSION_TTL_SECS: i32 = 30 * 24 * 3600;

/// Stores a challenge. Returns false when the phone has hit its request limit.
pub async fn create_otp(db: &PgPool, phone: &Phone, code_hash: &str) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    // Serialise requests for one phone so parallel calls cannot pass the limit.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(phone.as_str())
        .execute(&mut *tx)
        .await?;
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM otp_challenges
         WHERE phone = $1 AND created_at > now() - make_interval(secs => $2)",
    )
    .bind(phone.as_str())
    .bind(OTP_WINDOW_SECS)
    .fetch_one(&mut *tx)
    .await?;
    if recent >= OTP_MAX_PER_WINDOW {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO otp_challenges (id, phone, code_hash, expires_at)
         VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
    )
    .bind(Uuid::new_v4())
    .bind(phone.as_str())
    .bind(code_hash)
    .bind(OTP_TTL_SECS)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Checks the newest code and, if right, consumes it and opens a session.
/// Creates the user on first login. None covers every failure alike.
pub async fn login_with_otp(
    db: &PgPool,
    phone: &Phone,
    code_hash: &str,
    token_hash: &str,
) -> sqlx::Result<Option<User>> {
    let mut tx = db.begin().await?;
    // The row lock makes attempts count correctly under parallel guesses.
    let row: Option<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT id, code_hash, (consumed_at IS NULL AND expires_at > now() AND attempts < $2)
         FROM otp_challenges WHERE phone = $1 ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
    )
    .bind(phone.as_str())
    .bind(OTP_MAX_ATTEMPTS)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((challenge, expected, true)) = row else {
        return Ok(None);
    };
    // Both sides are keyed hashes, so comparison timing reveals nothing about the code.
    if expected != code_hash {
        sqlx::query("UPDATE otp_challenges SET attempts = attempts + 1 WHERE id = $1")
            .bind(challenge)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(None);
    }
    sqlx::query("UPDATE otp_challenges SET consumed_at = now() WHERE id = $1")
        .bind(challenge)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO users (id, phone) VALUES ($1, $2) ON CONFLICT (phone) DO NOTHING")
        .bind(Uuid::new_v4())
        .bind(phone.as_str())
        .execute(&mut *tx)
        .await?;
    let user: User = sqlx::query_as(&format!(
        "SELECT {USER_COLUMNS} FROM users WHERE phone = $1"
    ))
    .bind(phone.as_str())
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO sessions (id, user_id, token_hash, expires_at)
         VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
    )
    .bind(Uuid::new_v4())
    .bind(user.id)
    .bind(token_hash)
    .bind(SESSION_TTL_SECS)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(user))
}

pub async fn user_by_session(db: &PgPool, token_hash: &str) -> sqlx::Result<Option<User>> {
    sqlx::query_as(&format!(
        "SELECT {USER_COLUMNS} FROM users WHERE id = (
            SELECT user_id FROM sessions
            WHERE token_hash = $1 AND revoked_at IS NULL AND expires_at > now())"
    ))
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn revoke_session(db: &PgPool, token_hash: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE sessions SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL",
    )
    .bind(token_hash)
    .execute(db)
    .await?;
    Ok(())
}
