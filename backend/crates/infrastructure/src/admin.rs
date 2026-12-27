//! Low-volume writes share one transaction lock. Check authority after acquiring it,
//! so a queued request cannot use a grant revoked by an earlier transaction.
use crate::audit::{record, AuditEntry};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use twc_application::admin::Change;
use twc_domain::admin::{valid_name, Access, Action};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid staff session")]
    Unauthorized,
    #[error("access denied")]
    Forbidden,
    #[error("resource not found")]
    Missing,
    #[error("invalid change")]
    Invalid,
    #[error("conflicting change")]
    Conflict,
    #[error("last active Super Admin")]
    LastSuper,
    #[error("storage failure")]
    Storage,
}
impl From<sqlx::Error> for Error {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::RowNotFound => Self::Missing,
            sqlx::Error::Database(e) if e.is_unique_violation() => Self::Conflict,
            sqlx::Error::Database(e) if e.is_check_violation() => Self::Invalid,
            _ => Self::Storage,
        }
    }
}
type Result<T> = std::result::Result<T, Error>;

async fn lock(db: &PgPool) -> Result<Transaction<'_, Postgres>> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(18051, 1)")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

async fn authenticate(conn: &mut PgConnection, hash: &str) -> Result<Access> {
    let (staff_id, super_admin, permissions): (Uuid, bool, Vec<String>) = sqlx::query_as(
        "SELECT s.id, COALESCE(bool_or(e.system_key='super_admin'),false),
                COALESCE(array_agg(DISTINCT p.permission ORDER BY p.permission)
                    FILTER (WHERE p.permission IS NOT NULL), '{}')
         FROM admin_staff s LEFT JOIN admin_effective_roles e ON e.staff_id=s.id
         LEFT JOIN admin_role_permissions p ON p.role_id=e.role_id
         WHERE s.enabled AND s.token_hash=$1 AND s.token_expires_at>statement_timestamp()
         GROUP BY s.id",
    )
    .bind(hash)
    .fetch_optional(conn)
    .await?
    .ok_or(Error::Unauthorized)?;
    Ok(Access {
        staff_id,
        super_admin,
        permissions,
    })
}

async fn authorize(conn: &mut PgConnection, hash: &str, action: Action) -> Result<Uuid> {
    let access = authenticate(conn, hash).await?;
    if !access.allows(action) {
        return Err(Error::Forbidden);
    }
    Ok(access.staff_id)
}

async fn audit(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
    action: &str,
    kind: &str,
    id: Uuid,
    details: Value,
) -> Result<()> {
    record(
        conn,
        AuditEntry {
            actor,
            action,
            target_type: kind,
            target_id: &id.to_string(),
            details,
        },
    )
    .await
    .map_err(|_| Error::Storage)?;
    Ok(())
}

/// Called only by the local database operator tool. Never return a token via HTTP.
pub enum Provision {
    Bootstrap(String),
    Rotate(Uuid),
}
pub async fn provision(db: &PgPool, command: Provision, hash: &str) -> Result<Uuid> {
    let mut tx = lock(db).await?;
    let (id, action) = match command {
        Provision::Bootstrap(name) => {
            if !valid_name(&name) {
                return Err(Error::Invalid);
            }
            if sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT FROM admin_staff)")
                .fetch_one(&mut *tx)
                .await?
            {
                return Err(Error::Conflict);
            }
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO admin_staff(id,name) VALUES ($1,$2)")
                .bind(id)
                .bind(name)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO admin_staff_roles(staff_id,role_id) VALUES ($1,(SELECT id FROM admin_roles WHERE system_key='super_admin'))")
                .bind(id).execute(&mut *tx).await?;
            (id, "admin.bootstrap")
        }
        Provision::Rotate(id) => (id, "admin.token_rotated"),
    };
    sqlx::query("UPDATE admin_staff SET token_hash=$2,token_expires_at=statement_timestamp()+interval '8 hours'
        WHERE id=$1 AND enabled RETURNING id").bind(id).bind(hash).fetch_one(&mut *tx).await?;
    audit(&mut tx, None, action, "staff", id, json!({})).await?;
    tx.commit().await?;
    Ok(id)
}

async fn set_permissions(conn: &mut PgConnection, role: Uuid, codes: &[String]) -> Result<()> {
    sqlx::query("DELETE FROM admin_role_permissions WHERE role_id=$1")
        .bind(role)
        .execute(&mut *conn)
        .await?;
    let inserted = sqlx::query(
        "INSERT INTO admin_role_permissions(role_id,permission)
        SELECT $1,code FROM admin_permissions WHERE code=ANY($2) AND NOT reserved",
    )
    .bind(role)
    .bind(codes)
    .execute(conn)
    .await?
    .rows_affected();
    if inserted != codes.len() as u64 {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub async fn change(db: &PgPool, hash: &str, change: Change) -> Result<Uuid> {
    let mut tx = lock(db).await?;
    let actor = authorize(&mut tx, hash, change.action()).await?;
    if !change.valid() {
        return Err(Error::Invalid);
    }
    let (id, action, kind, details) = match change {
        Change::CreateStaff(name) => {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO admin_staff(id,name) VALUES ($1,$2)")
                .bind(id)
                .bind(name)
                .execute(&mut *tx)
                .await?;
            (id, "admin.staff_created", "staff", json!({}))
        }
        Change::SetStaff { staff, enabled } => {
            sqlx::query(
                "UPDATE admin_staff SET enabled=$2,
                token_hash=CASE WHEN $2 THEN token_hash END,
                token_expires_at=CASE WHEN $2 THEN token_expires_at END
                WHERE id=$1 RETURNING id",
            )
            .bind(staff)
            .bind(enabled)
            .fetch_one(&mut *tx)
            .await?;
            (
                staff,
                "admin.staff_status",
                "staff",
                json!({"enabled":enabled}),
            )
        }
        Change::CreateRole { name, permissions } => {
            let id = sqlx::query_scalar("INSERT INTO admin_roles(name) VALUES ($1) RETURNING id")
                .bind(name)
                .fetch_one(&mut *tx)
                .await?;
            set_permissions(&mut tx, id, &permissions).await?;
            (
                id,
                "admin.role_created",
                "role",
                json!({"permissions":permissions}),
            )
        }
        Change::CloneRole { source, name } => {
            let id=sqlx::query_scalar("INSERT INTO admin_roles(name,enabled)
                SELECT $2,enabled FROM admin_roles WHERE id=$1 AND system_key IS DISTINCT FROM 'super_admin' RETURNING id")
                .bind(source).bind(name).fetch_optional(&mut *tx).await?.ok_or(Error::Invalid)?;
            sqlx::query("INSERT INTO admin_role_permissions(role_id,permission)
                SELECT $2,rp.permission FROM admin_role_permissions rp JOIN admin_permissions p ON p.code=rp.permission
                WHERE rp.role_id=$1 AND NOT p.reserved").bind(source).bind(id).execute(&mut *tx).await?;
            (id, "admin.role_cloned", "role", json!({"source":source}))
        }
        Change::EditRole {
            role,
            name,
            permissions,
            enabled,
        } => {
            let key: Option<String> =
                sqlx::query_scalar("SELECT system_key FROM admin_roles WHERE id=$1")
                    .bind(role)
                    .fetch_one(&mut *tx)
                    .await?;
            if key.as_deref() == Some("super_admin")
                || (key.is_some() && (name.is_some() || permissions.is_some()))
            {
                return Err(Error::Forbidden);
            }
            sqlx::query("UPDATE admin_roles SET name=COALESCE($2,name),enabled=COALESCE($3,enabled) WHERE id=$1")
                .bind(role).bind(&name).bind(enabled).execute(&mut *tx).await?;
            if let Some(codes) = &permissions {
                set_permissions(&mut tx, role, codes).await?;
            }
            (
                role,
                "admin.role_updated",
                "role",
                json!({"renamed":name.is_some(),"permissions":permissions,"enabled":enabled}),
            )
        }
        Change::Assign {
            staff,
            role,
            expires_at,
        } => {
            sqlx::query("INSERT INTO admin_staff_roles(staff_id,role_id,expires_at)
                SELECT s.id,r.id,$3 FROM admin_staff s CROSS JOIN admin_roles r
                WHERE s.id=$1 AND s.enabled AND r.id=$2 AND r.enabled
                  AND ($3::timestamptz IS NULL OR $3>statement_timestamp())
                ON CONFLICT(staff_id,role_id) DO UPDATE SET expires_at=EXCLUDED.expires_at RETURNING staff_id")
                .bind(staff).bind(role).bind(expires_at).fetch_one(&mut *tx).await?;
            (
                staff,
                "admin.role_assigned",
                "staff",
                json!({"role":role,"expires_at":expires_at}),
            )
        }
        Change::Revoke { staff, role } => {
            sqlx::query(
                "DELETE FROM admin_staff_roles WHERE staff_id=$1 AND role_id=$2 RETURNING staff_id",
            )
            .bind(staff)
            .bind(role)
            .fetch_one(&mut *tx)
            .await?;
            (staff, "admin.role_revoked", "staff", json!({"role":role}))
        }
    };
    // An unprovisioned or expired replacement cannot take over from the current operator.
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM admin_effective_roles e
          JOIN admin_staff s ON s.id=e.staff_id
          WHERE e.system_key='super_admin' AND s.token_expires_at>statement_timestamp())",
    )
    .fetch_one(&mut *tx)
    .await?;
    if !active {
        return Err(Error::LastSuper);
    }
    audit(&mut tx, Some(actor), action, kind, id, details).await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn me(db: &PgPool, hash: &str) -> Result<Access> {
    authenticate(&mut *db.acquire().await?, hash).await
}

pub async fn staff(
    db: &PgPool,
    hash: &str,
    after: Option<Uuid>,
) -> Result<Vec<(Uuid, String, bool)>> {
    let mut conn = db.acquire().await?;
    authorize(&mut conn, hash, Action::ListStaff).await?;
    Ok(sqlx::query_as("SELECT id,name,enabled FROM admin_staff WHERE $1::uuid IS NULL OR id>$1 ORDER BY id LIMIT 100")
        .bind(after).fetch_all(&mut *conn).await?)
}

pub type RoleRow = (Uuid, String, bool, bool, Vec<String>);
pub async fn roles(db: &PgPool, hash: &str, after: Option<Uuid>) -> Result<Vec<RoleRow>> {
    let mut conn = db.acquire().await?;
    authorize(&mut conn, hash, Action::ReadRoles).await?;
    Ok(sqlx::query_as("SELECT r.id,r.name,r.enabled,r.system_key IS NOT NULL,
        COALESCE(array_agg(p.permission ORDER BY p.permission) FILTER(WHERE p.permission IS NOT NULL),'{}')
        FROM admin_roles r LEFT JOIN admin_role_permissions p ON r.id=p.role_id
        WHERE $1::uuid IS NULL OR r.id>$1 GROUP BY r.id ORDER BY r.id LIMIT 100")
        .bind(after).fetch_all(&mut *conn).await?)
}

pub async fn catalog(db: &PgPool, hash: &str) -> Result<Vec<(String, bool)>> {
    let mut conn = db.acquire().await?;
    authorize(&mut conn, hash, Action::ReadRoles).await?;
    Ok(
        sqlx::query_as("SELECT code,reserved FROM admin_permissions ORDER BY code")
            .fetch_all(&mut *conn)
            .await?,
    )
}

pub type Grants = (Vec<Uuid>, Vec<Option<DateTime<Utc>>>, Vec<String>);
pub async fn grants(db: &PgPool, hash: &str, staff: Uuid) -> Result<Grants> {
    let mut conn = db.acquire().await?;
    authorize(&mut conn, hash, Action::ReadStaff(staff)).await?;
    Ok(sqlx::query_as("SELECT
        ARRAY(SELECT role_id FROM admin_staff_roles WHERE staff_id=s.id ORDER BY role_id),
        ARRAY(SELECT expires_at FROM admin_staff_roles WHERE staff_id=s.id ORDER BY role_id),
        ARRAY(SELECT DISTINCT p.permission FROM admin_effective_roles e
              JOIN admin_role_permissions p USING(role_id) WHERE e.staff_id=s.id ORDER BY p.permission)
        FROM admin_staff s WHERE id=$1").bind(staff).fetch_one(&mut *conn).await?)
}

pub type AuditRow = (i64, Option<Uuid>, String, String, String, DateTime<Utc>);
pub async fn events(db: &PgPool, hash: &str, before: Option<i64>) -> Result<Vec<AuditRow>> {
    let mut conn = db.acquire().await?;
    authorize(&mut conn, hash, Action::ReadAudit).await?;
    // Deliberately exclude arbitrary audit details and all non-administrative events.
    Ok(sqlx::query_as(
        "SELECT id,actor_id,action,target_type,target_id,created_at FROM audit_log
        WHERE action LIKE 'admin.%' AND ($1::bigint IS NULL OR id<$1) ORDER BY id DESC LIMIT 100",
    )
    .bind(before)
    .fetch_all(&mut *conn)
    .await?)
}
