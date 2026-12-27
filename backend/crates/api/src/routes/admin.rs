//! Staff tokens have their own namespace and are never resolved through consumer sessions.
use crate::{endpoints::admin as paths, ApiError, AppState};
use axum::{
    extract::{FromRequestParts, Path, Query, State},
    http::{header::AUTHORIZATION, request::Parts, StatusCode},
    routing::{get, patch, post, put},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use twc_application::{admin::Change, auth::hash_token};
use twc_infrastructure::admin::{self, Error};
use utoipa::ToSchema;
use uuid::Uuid;

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route(paths::ME, get(me))
        .route(paths::STAFF, get(staff).post(create_staff))
        .route(paths::STAFF_ACCOUNT, patch(set_staff))
        .route(paths::GRANTS, get(grants))
        .route(paths::ASSIGNMENT, put(assign).delete(revoke))
        .route(paths::ROLES, get(roles).post(create_role))
        .route(paths::ROLE, patch(edit_role))
        .route(paths::CLONE, post(clone_role))
        .route(paths::PERMISSIONS, get(permissions))
        .route(paths::AUDIT, get(audit))
}

impl From<Error> for ApiError {
    fn from(err: Error) -> Self {
        match err {
            Error::Unauthorized => Self::new(
                StatusCode::UNAUTHORIZED,
                "staff_unauthenticated",
                "A valid staff token is required.",
            ),
            Error::Forbidden => Self::new(
                StatusCode::FORBIDDEN,
                "staff_forbidden",
                "Insufficient privileges.",
            ),
            Error::Invalid => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_change",
                "Invalid administrative change.",
            ),
            Error::Missing => {
                Self::new(StatusCode::NOT_FOUND, "not_found", "Resource unavailable.")
            }
            Error::Conflict => Self::new(
                StatusCode::CONFLICT,
                "conflict",
                "Conflicting administrative change.",
            ),
            Error::LastSuper => Self::new(
                StatusCode::CONFLICT,
                "last_super_admin",
                "At least one active Super Admin is required.",
            ),
            Error::Storage => twc_application::Error::Storage.into(),
        }
    }
}

// Only parse here. The repository checks the live token and grants at the point of use.
struct StaffToken(String);

impl FromRequestParts<AppState> for StaffToken {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .filter(|s| {
                s.len() == 70
                    && s.starts_with("staff_")
                    && s.as_bytes()[6..].iter().all(u8::is_ascii_hexdigit)
            })
            .ok_or(Error::Unauthorized)?;
        Ok(Self(hash_token(token)))
    }
}

#[derive(Serialize, ToSchema)]
#[schema(example=json!({"id": "00000000-0000-4000-8000-000000000001"}))]
struct Id {
    id: Uuid,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct AdminName {
    #[schema(example = "Duty team")]
    name: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct StaffStatus {
    enabled: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example=json!({"name": "Reviewers", "permissions": ["audit.read"]}))]
struct CreateRole {
    name: String,
    #[schema(example=json!(["audit.read"]))]
    permissions: Vec<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example=json!({"permissions": ["roles.read", "audit.read"]}))]
struct EditRole {
    name: Option<String>,
    permissions: Option<Vec<String>>,
    enabled: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example=json!({"expires_at": "2030-01-01T00:00:00Z"}))]
struct Assignment {
    /// Omit for permanent membership. Super Admin membership must be permanent.
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct Page {
    after: Option<Uuid>,
}

#[derive(Deserialize)]
struct History {
    before: Option<i64>,
}

#[derive(Serialize, ToSchema)]
#[schema(example=json!({"id": "00000000-0000-4000-8000-000000000001", "name": "Operator", "enabled": true}))]
struct Staff {
    id: Uuid,
    name: String,
    enabled: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(example=json!({"staff_id": "00000000-0000-4000-8000-000000000001", "permissions": ["audit.read"]}))]
struct StaffAccess {
    staff_id: Uuid,
    permissions: Vec<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(example=json!({"id": "00000000-0000-4000-8000-000000000002", "name": "Reviewers", "enabled": true, "system": false, "permissions": ["audit.read"]}))]
struct Role {
    id: Uuid,
    name: String,
    enabled: bool,
    system: bool,
    permissions: Vec<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(example=json!({"code": "roles.assign", "reserved": true}))]
struct Permission {
    code: String,
    reserved: bool,
}

#[derive(Serialize, ToSchema)]
struct Membership {
    role_id: Uuid,
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
#[schema(example=json!({"assignments": [{"role_id": "00000000-0000-4000-8000-000000000002", "expires_at": null}], "permissions": ["audit.read"]}))]
struct Grants {
    assignments: Vec<Membership>,
    permissions: Vec<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(example=json!({"id": 1, "actor_id": "00000000-0000-4000-8000-000000000001", "action": "admin.role_created", "target_type": "role", "target_id": "00000000-0000-4000-8000-000000000002", "created_at": "2026-01-01T00:00:00Z"}))]
struct AdminEvent {
    id: i64,
    actor_id: Option<Uuid>,
    action: String,
    target_type: String,
    target_id: String,
    created_at: DateTime<Utc>,
}

async fn apply(s: AppState, token: StaffToken, change: Change) -> Result<Json<Id>, ApiError> {
    Ok(Json(Id {
        id: admin::change(&s.db, &token.0, change).await?,
    }))
}

/// Read your live staff permissions.
#[utoipa::path(get,path=paths::ME,tag="Admin",operation_id="admin_me",security(("staffBearer"=[])),
    responses((status=200,body=StaffAccess), (status=401,body=super::Failure),(status=403,body=super::Failure)))]
async fn me(State(s): State<AppState>, token: StaffToken) -> Result<Json<StaffAccess>, ApiError> {
    let a = admin::me(&s.db, &token.0).await?;
    Ok(Json(StaffAccess {
        staff_id: a.staff_id,
        permissions: a.permissions,
    }))
}

/// List up to 100 staff accounts. Requires staff.read.
#[utoipa::path(get,path=paths::STAFF,tag="Admin",operation_id="admin_staff",security(("staffBearer"=[])),
    params(("after"=Option<Uuid>,Query)),
    responses((status=200,body=[Staff]), (status=401,body=super::Failure),(status=403,body=super::Failure)))]
async fn staff(
    State(s): State<AppState>,
    token: StaffToken,
    Query(page): Query<Page>,
) -> Result<Json<Vec<Staff>>, ApiError> {
    Ok(Json(
        admin::staff(&s.db, &token.0, page.after)
            .await?
            .into_iter()
            .map(|(id, name, enabled)| Staff { id, name, enabled })
            .collect(),
    ))
}

/// Create staff without credentials. Issue a token locally. Super Admin only.
#[utoipa::path(post,path=paths::STAFF,tag="Admin",operation_id="admin_create_staff",security(("staffBearer"=[])),
    request_body=AdminName,
    responses((status=200,body=Id), (status=401,body=super::Failure),(status=403,body=super::Failure),
        (status=409,body=super::Failure),(status=422,body=super::Failure)))]
async fn create_staff(
    State(s): State<AppState>,
    token: StaffToken,
    Json(body): Json<AdminName>,
) -> Result<Json<Id>, ApiError> {
    apply(s, token, Change::CreateStaff(body.name)).await
}

/// Disabling staff revokes their token. Re-enable and reissue locally. Super Admin only.
#[utoipa::path(patch,path=paths::STAFF_ACCOUNT,tag="Admin",operation_id="admin_set_staff",security(("staffBearer"=[])),
    params(("staff_id"=Uuid,Path)),
    request_body=StaffStatus,
    responses((status=200,body=Id), (status=401,body=super::Failure),(status=403,body=super::Failure),(status=404,body=super::Failure),
        (status=409,body=super::Failure),(status=422,body=super::Failure)))]
async fn set_staff(
    State(s): State<AppState>,
    token: StaffToken,
    Path(staff_id): Path<Uuid>,
    Json(body): Json<StaffStatus>,
) -> Result<Json<Id>, ApiError> {
    apply(
        s,
        token,
        Change::SetStaff {
            staff: staff_id,
            enabled: body.enabled,
        },
    )
    .await
}

/// List assignments including expired grants and effective permissions. Other accounts require staff.read.
#[utoipa::path(get,path=paths::GRANTS,tag="Admin",operation_id="admin_grants",security(("staffBearer"=[])),
    params(("staff_id"=Uuid,Path)),
    responses((status=200,body=Grants), (status=401,body=super::Failure),(status=403,body=super::Failure),(status=404,body=super::Failure)))]
async fn grants(
    State(s): State<AppState>,
    token: StaffToken,
    Path(staff_id): Path<Uuid>,
) -> Result<Json<Grants>, ApiError> {
    let (roles, expiry, permissions) = admin::grants(&s.db, &token.0, staff_id).await?;
    Ok(Json(Grants {
        assignments: roles
            .into_iter()
            .zip(expiry)
            .map(|(role_id, expires_at)| Membership {
                role_id,
                expires_at,
            })
            .collect(),
        permissions,
    }))
}

/// Assign or replace a role expiry. Returns the staff ID. Super Admin only.
#[utoipa::path(put,path=paths::ASSIGNMENT,tag="Admin",operation_id="admin_assign",security(("staffBearer"=[])),
    params(("staff_id"=Uuid,Path),("role_id"=Uuid,Path)),
    request_body=Assignment,
    responses((status=200,body=Id), (status=401,body=super::Failure),(status=403,body=super::Failure),(status=404,body=super::Failure),
        (status=409,body=super::Failure),(status=422,body=super::Failure)))]
async fn assign(
    State(s): State<AppState>,
    token: StaffToken,
    Path((staff_id, role_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<Assignment>,
) -> Result<Json<Id>, ApiError> {
    apply(
        s,
        token,
        Change::Assign {
            staff: staff_id,
            role: role_id,
            expires_at: body.expires_at,
        },
    )
    .await
}

/// Revoke one role immediately. Returns the staff ID. Super Admin only.
#[utoipa::path(delete,path=paths::ASSIGNMENT,tag="Admin",operation_id="admin_revoke",security(("staffBearer"=[])),
    params(("staff_id"=Uuid,Path),("role_id"=Uuid,Path)),
    responses((status=200,body=Id), (status=401,body=super::Failure),(status=403,body=super::Failure),(status=404,body=super::Failure),
        (status=409,body=super::Failure),(status=422,body=super::Failure)))]
async fn revoke(
    State(s): State<AppState>,
    token: StaffToken,
    Path((staff_id, role_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Id>, ApiError> {
    apply(
        s,
        token,
        Change::Revoke {
            staff: staff_id,
            role: role_id,
        },
    )
    .await
}

/// List up to 100 roles with permissions. Requires roles.read.
#[utoipa::path(get,path=paths::ROLES,tag="Admin",operation_id="admin_roles",security(("staffBearer"=[])),
    params(("after"=Option<Uuid>,Query)),
    responses((status=200,body=[Role]), (status=401,body=super::Failure),(status=403,body=super::Failure)))]
async fn roles(
    State(s): State<AppState>,
    token: StaffToken,
    Query(page): Query<Page>,
) -> Result<Json<Vec<Role>>, ApiError> {
    Ok(Json(
        admin::roles(&s.db, &token.0, page.after)
            .await?
            .into_iter()
            .map(|(id, name, enabled, system, permissions)| Role {
                id,
                name,
                enabled,
                system,
                permissions,
            })
            .collect(),
    ))
}

/// Create a custom role using non-reserved permission codes. Super Admin only.
#[utoipa::path(post,path=paths::ROLES,tag="Admin",operation_id="admin_create_role",security(("staffBearer"=[])),
    request_body=CreateRole,
    responses((status=200,body=Id), (status=401,body=super::Failure),(status=403,body=super::Failure),
        (status=409,body=super::Failure),(status=422,body=super::Failure)))]
async fn create_role(
    State(s): State<AppState>,
    token: StaffToken,
    Json(body): Json<CreateRole>,
) -> Result<Json<Id>, ApiError> {
    apply(
        s,
        token,
        Change::CreateRole {
            name: body.name,
            permissions: body.permissions,
        },
    )
    .await
}

/// Replace the supplied fields. System roles only allow status changes except Super Admin, which is immutable. Super Admin only.
#[utoipa::path(patch,path=paths::ROLE,tag="Admin",operation_id="admin_edit_role",security(("staffBearer"=[])),
    params(("role_id"=Uuid,Path)),
    request_body=EditRole,
    responses((status=200,body=Id), (status=401,body=super::Failure),(status=403,body=super::Failure),(status=404,body=super::Failure),
        (status=409,body=super::Failure),(status=422,body=super::Failure)))]
async fn edit_role(
    State(s): State<AppState>,
    token: StaffToken,
    Path(role_id): Path<Uuid>,
    Json(body): Json<EditRole>,
) -> Result<Json<Id>, ApiError> {
    apply(
        s,
        token,
        Change::EditRole {
            role: role_id,
            name: body.name,
            permissions: body.permissions,
            enabled: body.enabled,
        },
    )
    .await
}

/// Copy permissions and enabled status into an independent custom role. Super Admin cannot be cloned. Super Admin only.
#[utoipa::path(post,path=paths::CLONE,tag="Admin",operation_id="admin_clone_role",security(("staffBearer"=[])),
    params(("role_id"=Uuid,Path)),
    request_body=AdminName,
    responses((status=200,body=Id), (status=401,body=super::Failure),(status=403,body=super::Failure),(status=404,body=super::Failure),
        (status=409,body=super::Failure),(status=422,body=super::Failure)))]
async fn clone_role(
    State(s): State<AppState>,
    token: StaffToken,
    Path(role_id): Path<Uuid>,
    Json(body): Json<AdminName>,
) -> Result<Json<Id>, ApiError> {
    apply(
        s,
        token,
        Change::CloneRole {
            source: role_id,
            name: body.name,
        },
    )
    .await
}

/// List permission codes and delegation restrictions. Requires roles.read.
#[utoipa::path(get,path=paths::PERMISSIONS,tag="Admin",operation_id="admin_permissions",security(("staffBearer"=[])),
    responses((status=200,body=[Permission]), (status=401,body=super::Failure),(status=403,body=super::Failure)))]
async fn permissions(
    State(s): State<AppState>,
    token: StaffToken,
) -> Result<Json<Vec<Permission>>, ApiError> {
    Ok(Json(
        admin::catalog(&s.db, &token.0)
            .await?
            .into_iter()
            .map(|(code, reserved)| Permission { code, reserved })
            .collect(),
    ))
}

/// Read up to 100 administrative events, newest first. Requires audit.read.
#[utoipa::path(get,path=paths::AUDIT,tag="Admin",operation_id="admin_audit",security(("staffBearer"=[])),
    params(("before"=Option<i64>,Query)),
    responses((status=200,body=[AdminEvent]), (status=401,body=super::Failure),(status=403,body=super::Failure)))]
async fn audit(
    State(s): State<AppState>,
    token: StaffToken,
    Query(page): Query<History>,
) -> Result<Json<Vec<AdminEvent>>, ApiError> {
    Ok(Json(
        admin::events(&s.db, &token.0, page.before)
            .await?
            .into_iter()
            .map(
                |(id, actor_id, action, target_type, target_id, created_at)| AdminEvent {
                    id,
                    actor_id,
                    action,
                    target_type,
                    target_id,
                    created_at,
                },
            )
            .collect(),
    ))
}
