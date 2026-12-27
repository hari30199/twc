//! PostgreSQL account transactions and session lookups.
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use twc_domain::{accounts::*, IdentityStatus, Phone};
use uuid::Uuid;

pub struct Postgres<'a>(pub &'a PgPool);

const USER_COLUMNS: &str =
    "id, phone, display_name, account_status, identity_status, identity_is_mock, created_at";

#[derive(Debug, Clone, FromRow)]
struct UserRow {
    id: Uuid,
    phone: String,
    display_name: Option<String>,
    account_status: String,
    #[sqlx(try_from = "String")]
    identity_status: DbIdentityStatus,
    identity_is_mock: bool,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy)]
struct DbIdentityStatus(IdentityStatus);

impl TryFrom<String> for DbIdentityStatus {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        IdentityStatus::parse(&s)
            .map(Self)
            .ok_or_else(|| format!("unknown identity status {s}"))
    }
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            phone: row.phone,
            display_name: row.display_name,
            account_status: row.account_status,
            identity_status: row.identity_status.0,
            identity_is_mock: row.identity_is_mock,
            created_at: row.created_at,
        }
    }
}

impl Accounts for Postgres<'_> {
    type Error = sqlx::Error;
    /// Stores a challenge. Returns false when the phone has hit its request limit.
    async fn create_otp(&self, phone: &Phone, code_hash: &str) -> sqlx::Result<bool> {
        let mut tx = self.0.begin().await?;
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
    async fn login_with_otp(
        &self,
        phone: &Phone,
        code_hash: &str,
        token_hash: &str,
    ) -> sqlx::Result<Option<User>> {
        let mut tx = self.0.begin().await?;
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
        let user: UserRow = sqlx::query_as::<_, UserRow>(&format!(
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
        Ok(Some(user.into()))
    }

    async fn user_by_session(&self, token_hash: &str) -> sqlx::Result<Option<User>> {
        sqlx::query_as::<_, UserRow>(&format!(
            "SELECT {USER_COLUMNS} FROM users WHERE id = (
            SELECT user_id FROM sessions
            WHERE token_hash = $1 AND revoked_at IS NULL AND expires_at > now())"
        ))
        .bind(token_hash)
        .fetch_optional(self.0)
        .await
        .map(|row| row.map(User::from))
    }

    async fn revoke_session(&self, token_hash: &str) -> sqlx::Result<()> {
        sqlx::query(
            "UPDATE sessions SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL",
        )
        .bind(token_hash)
        .execute(self.0)
        .await?;
        Ok(())
    }

    async fn set_display_name(&self, user: Uuid, name: &str) -> sqlx::Result<User> {
        sqlx::query_as::<_, UserRow>(&format!(
            "UPDATE users SET display_name = $2 WHERE id = $1 RETURNING {USER_COLUMNS}"
        ))
        .bind(user)
        .bind(name)
        .fetch_one(self.0)
        .await
        .map(User::from)
    }

    /// Applies a mock-provider status change and records it. None if not allowed.
    async fn mock_identity_transition(
        &self,
        user: Uuid,
        next: IdentityStatus,
    ) -> sqlx::Result<Option<User>> {
        let mut tx = self.0.begin().await?;
        let current: UserRow = sqlx::query_as::<_, UserRow>(&format!(
            "SELECT {USER_COLUMNS} FROM users WHERE id = $1 FOR UPDATE"
        ))
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        let from = current.identity_status.0;
        if !from.can_become(next) {
            return Ok(None);
        }
        let updated: UserRow = sqlx::query_as::<_, UserRow>(&format!(
            "UPDATE users SET identity_status = $2, identity_is_mock = true
         WHERE id = $1 RETURNING {USER_COLUMNS}"
        ))
        .bind(user)
        .bind(next.as_str())
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO identity_events (id, user_id, from_status, to_status, provider)
         VALUES ($1, $2, $3, $4, 'mock')",
        )
        .bind(Uuid::new_v4())
        .bind(user)
        .bind(from.as_str())
        .bind(next.as_str())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(updated.into()))
    }
}
