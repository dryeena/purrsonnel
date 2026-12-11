use crate::{
    error::{ApiError, Result},
    AppState,
};
use axum::{
    extract::{FromRequestParts, State},
    http::{request::Parts, HeaderMap, HeaderValue},
    response::IntoResponse,
    Json,
};
use sea_orm::TransactionTrait;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;
pub mod providers;
use providers::{AuthProvider, DevAuthProvider};
pub fn token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}
pub fn hash(value: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(value.as_bytes()))
}

/// Only a system administrator may assign a level that grants settings access.
pub async fn require_assignable_level<C: sea_orm::ConnectionTrait>(
    db: &C,
    actor: Uuid,
    workspace: Uuid,
    level: Uuid,
) -> Result<()> {
    use sea_orm::{DbBackend, Statement};
    let allowed: bool = db.query_one(Statement::from_sql_and_values(DbBackend::Postgres,
        "SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1) OR NOT EXISTS(SELECT 1 FROM personnel_levels l JOIN workspace_permission_thresholds t ON t.workspace_id=l.workspace_id AND t.permission='settings.manage' WHERE l.id=$3 AND l.workspace_id=$2 AND l.rank>=t.minimum_rank)",
        vec![actor.into(),workspace.into(),level.into()])).await?.ok_or_else(ApiError::forbidden)?.try_get_by_index(0)?;
    if allowed {
        Ok(())
    } else {
        Err(ApiError::forbidden())
    }
}
pub fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("cookie")?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| part.trim().strip_prefix("purrsonnel_session="))
}
#[derive(Clone, Debug)]
pub struct Principal {
    pub id: Uuid,
}
impl FromRequestParts<AppState> for Principal {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        let raw = cookie(&parts.headers).ok_or_else(ApiError::unauthorized)?;
        let id = crate::repositories::auth::from_request_parts_select_sessions(
            &state.db,
            (hash(raw)).to_owned(),
        )
        .await?
        .ok_or_else(ApiError::unauthorized)?;
        Ok(Self { id })
    }
}
impl Principal {
    pub async fn can(
        &self,
        s: &AppState,
        permission: &str,
        department: Option<Uuid>,
    ) -> Result<bool> {
        Ok(crate::repositories::auth::can_select_policy(
            &s.db,
            (self.id).to_owned(),
            (permission).to_owned(),
            (department).to_owned(),
        )
        .await?)
    }
    pub async fn require(
        &self,
        s: &AppState,
        permission: &str,
        department: Option<Uuid>,
    ) -> Result<()> {
        if self.can(s, permission, department).await? {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
    pub async fn person(&self, s: &AppState, id: Uuid, permission: &str) -> Result<()> {
        let ok: bool = crate::repositories::auth::person_select_policy(
            &s.db,
            (self.id).to_owned(),
            (id).to_owned(),
            (permission).to_owned(),
        )
        .await?;
        if ok {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
}

/// Request context for endpoints that have been converted to workspace scoping.
/// Unconverted endpoints must not interpret the workspace header yet.
#[derive(Clone, Debug)]
pub struct WorkspacePrincipal {
    pub id: Uuid,
    pub workspace_id: Uuid,
}

impl FromRequestParts<AppState> for WorkspacePrincipal {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        let principal = Principal::from_request_parts(parts, state).await?;
        let workspace_id = match parts.headers.get("x-workspace-id") {
            Some(value) => value
                .to_str()
                .ok()
                .and_then(|value| Uuid::parse_str(value).ok())
                .ok_or_else(|| ApiError::bad("Invalid workspace"))?,
            None => Uuid::from_u128(0x00000000_0000_4000_8000_000000000001),
        };
        use sea_orm::{ConnectionTrait, DbBackend, Statement};
        let row = state.db.query_one(Statement::from_sql_and_values(
   DbBackend::Postgres,
   "SELECT EXISTS(SELECT 1 FROM workspaces w JOIN users u ON u.id=$1 AND u.status='active' WHERE w.id=$2 AND w.active AND (EXISTS(SELECT 1 FROM system_administrators s WHERE s.user_id=u.id) OR EXISTS(SELECT 1 FROM workspace_memberships m WHERE m.workspace_id=w.id AND m.user_id=u.id AND m.status='active')))",
   vec![principal.id.into(), workspace_id.into()],
  )).await?.ok_or_else(ApiError::unauthorized)?;
        let allowed: bool = row.try_get_by_index(0)?;
        if !allowed {
            return Err(ApiError::forbidden());
        }
        Ok(Self {
            id: principal.id,
            workspace_id,
        })
    }
}

impl WorkspacePrincipal {
    pub async fn person(&self, state: &AppState, subject: Uuid, permission: &str) -> Result<()> {
        use sea_orm::{ConnectionTrait, DbBackend, Statement};
        let row = state
            .db
            .query_one(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT visible_workspace_person($1,$2,$3,$4)",
                vec![
                    self.id.into(),
                    self.workspace_id.into(),
                    subject.into(),
                    permission.to_owned().into(),
                ],
            ))
            .await?
            .ok_or_else(ApiError::forbidden)?;
        if row.try_get_by_index::<bool>(0)? {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
    pub async fn require(
        &self,
        state: &AppState,
        permission: &str,
        department: Option<Uuid>,
    ) -> Result<()> {
        use sea_orm::{ConnectionTrait, DbBackend, Statement};
        let row = state
            .db
            .query_one(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT has_workspace_permission($1,$2,$3,$4)",
                vec![
                    self.id.into(),
                    self.workspace_id.into(),
                    permission.to_owned().into(),
                    department.into(),
                ],
            ))
            .await?
            .ok_or_else(ApiError::forbidden)?;
        if row.try_get_by_index::<bool>(0)? {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
}
pub async fn csrf(
    State(s): State<AppState>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response> {
    // Until each endpoint is workspace-aware, fail closed rather than returning
    // FWA data in response to a request explicitly targeting another workspace.
    if let Some(value) = req.headers().get("x-workspace-id") {
        let workspace = value
            .to_str()
            .ok()
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| ApiError::bad("Invalid workspace"))?;
        let default = Uuid::from_u128(0x00000000_0000_4000_8000_000000000001);
        let path = req.uri().path();
        let workspace_aware = path == "/api/v1/schedules"
            || path == "/api/v1/auth/me"
            || path == "/api/auth/me"
            || path == "/api/v1/auth/logout"
            || path == "/api/v1/auth/dev/switch"
            || path == "/api/auth/dev/switch"
            || path.starts_with("/api/v1/schedules/")
            || path == "/api/v1/hiring/approval-settings"
            || path.starts_with("/api/v1/hiring/authorizations/")
            || path == "/api/v1/terms"
            || path.starts_with("/api/v1/terms/")
            || path.starts_with("/api/v1/term-versions/")
            || path == "/api/v1/organization/tree"
            || path == "/api/v1/profile-fields"
            || (req.method() == axum::http::Method::PATCH && path.strip_prefix("/api/v1/profile-fields/").is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || path == "/api/v1/people-page-fields"
            || path == "/api/v1/skills"
            || path.strip_prefix("/api/v1/users/").is_some_and(|tail| {
                let Some((person,skill))=tail.split_once("/skills/") else { return false; };
                (req.method()==axum::http::Method::PUT || req.method()==axum::http::Method::DELETE)
                    && Uuid::parse_str(person).is_ok() && Uuid::parse_str(skill).is_ok()
            })
            || path == "/api/v1/permission-thresholds"
            || path == "/api/v1/levels"
            || (req.method() == axum::http::Method::PATCH && path.strip_prefix("/api/v1/levels/").is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::PATCH
                && path
                    .strip_prefix("/api/v1/position-levels/")
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || path == "/api/v1/permission-grants"
            || path.starts_with("/api/v1/permission-grants/")
            || path == "/api/v1/dashboard"
            || path == "/api/v1/audit-events"
            || path == "/api/v1/notifications"
            || path.starts_with("/api/v1/notifications/")
            || path == "/api/v1/notification-preferences"
            || path.starts_with("/api/v1/push/")
            || path == "/api/v1/requests"
            || path == "/api/v1/requests/recipients"
            || path.strip_prefix("/api/v1/requests/").is_some_and(|tail| {
                (req.method() == axum::http::Method::GET && Uuid::parse_str(tail).is_ok())
                    || (req.method() == axum::http::Method::POST
                        && tail
                            .strip_suffix("/respond")
                            .is_some_and(|id| Uuid::parse_str(id).is_ok()))
                    || ((req.method() == axum::http::Method::GET
                        || req.method() == axum::http::Method::PUT)
                        && tail
                            .strip_suffix("/follow-up")
                            .is_some_and(|id| Uuid::parse_str(id).is_ok()))
                    || (req.method() == axum::http::Method::POST
                        && tail
                            .strip_suffix("/remind")
                            .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            })
            || (path == "/api/v1/users" && req.method() == axum::http::Method::GET)
            || ((req.method() == axum::http::Method::GET
                || req.method() == axum::http::Method::PATCH)
                && path
                    .strip_prefix("/api/v1/users/")
                    .is_some_and(|tail| !tail.contains('/')))
            || (req.method() == axum::http::Method::GET
                && path
                    .strip_prefix("/api/v1/users/")
                    .and_then(|tail| tail.strip_suffix("/directs"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::GET
                && path.strip_prefix("/api/v1/users/").and_then(|tail| tail.strip_suffix("/export"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || ((req.method() == axum::http::Method::GET
                || req.method() == axum::http::Method::PATCH)
                && path
                    .strip_prefix("/api/v1/users/")
                    .and_then(|tail| tail.strip_suffix("/profile-fields"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || path.strip_prefix("/api/v1/users/").is_some_and(|tail| {
                if let Some(id) = tail.strip_suffix("/service-years") {
                    return req.method() == axum::http::Method::GET && Uuid::parse_str(id).is_ok();
                }
                if let Some((id, year)) = tail.split_once("/service-years/") {
                    return (req.method() == axum::http::Method::PUT
                        || req.method() == axum::http::Method::DELETE)
                        && Uuid::parse_str(id).is_ok()
                        && year.parse::<i32>().is_ok();
                }
                false
            })
            || path == "/api/v1/departments"
            || path == "/api/v1/divisions"
            || path.starts_with("/api/v1/departments/")
            || path.starts_with("/api/v1/divisions/")
            || path == "/api/v1/saved-lists"
            || path.starts_with("/api/v1/saved-lists/")
            || path == "/api/v1/bulk-changes"
            || path.starts_with("/api/v1/bulk-changes/")
            || path.starts_with("/api/v1/volunteer/")
            || (req.method() == axum::http::Method::GET
                && [
                    "/api/v1/positions",
                    "/api/v1/applications",
                    "/api/v1/interviews",
                ]
                .contains(&path))
            || (req.method() == axum::http::Method::POST
                && [
                    "/api/v1/positions",
                    "/api/v1/applications",
                    "/api/v1/interviews",
                ]
                .contains(&path))
            || path == "/api/v1/default-questions"
            || (req.method() == axum::http::Method::PATCH && path.strip_prefix("/api/v1/default-questions/").is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || path == "/api/v1/form-templates"
            || (req.method() == axum::http::Method::POST
                && path
                    .strip_prefix("/api/v1/form-templates/")
                    .and_then(|tail| tail.strip_suffix("/versions"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::GET
                && [
                    "/api/v1/positions/",
                    "/api/v1/applications/",
                    "/api/v1/interviews/",
                ]
                .iter()
                .any(|prefix| {
                    path.strip_prefix(prefix)
                        .is_some_and(|id| Uuid::parse_str(id).is_ok())
                }))
            || (req.method() == axum::http::Method::PATCH
                && path
                    .strip_prefix("/api/v1/applications/")
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::PATCH
                && path
                    .strip_prefix("/api/v1/positions/")
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::PATCH
                && path
                    .strip_prefix("/api/v1/interviews/")
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::POST
                && path
                    .strip_prefix("/api/v1/interviews/")
                    .and_then(|tail| tail.strip_suffix("/interviewers"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::POST
                && path
                    .strip_prefix("/api/v1/positions/")
                    .and_then(|tail| tail.strip_suffix("/owner"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::POST
                && path
                    .strip_prefix("/api/v1/applications/")
                    .and_then(|tail| tail.strip_suffix("/submit"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::POST
                && path
                    .strip_prefix("/api/v1/applications/")
                    .and_then(|tail| tail.strip_suffix("/finalize"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || (req.method() == axum::http::Method::PUT
                && path
                    .strip_prefix("/api/v1/interviews/")
                    .and_then(|tail| tail.strip_suffix("/my-decision"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || ((req.method() == axum::http::Method::GET
                || req.method() == axum::http::Method::POST)
                && path
                    .strip_prefix("/api/v1/interviews/")
                    .and_then(|tail| tail.strip_suffix("/notes"))
                    .is_some_and(|id| Uuid::parse_str(id).is_ok()))
            || path == "/api/v1/events"
            || path.starts_with("/api/v1/events/")
            || path == "/api/v1/workspaces"
            || path.starts_with("/api/v1/workspaces/");
        if workspace != default && !workspace_aware {
            return Err(ApiError::forbidden());
        }
    }
    if !req.uri().path().starts_with("/health/") {
        let expected = s.config.origin.split("://").nth(1).unwrap_or("");
        if req.headers().get("host").and_then(|h| h.to_str().ok()) != Some(expected) {
            return Err(ApiError::forbidden());
        }
    }
    // Origin is mandatory on all browser mutations, including bootstrap. No CORS wildcard.
    if !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    ) {
        if req.headers().get("origin").and_then(|v| v.to_str().ok())
            != Some(s.config.origin.as_str())
        {
            return Err(ApiError::forbidden());
        }
        if req
            .headers()
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v != "same-origin" && v != "none")
        {
            return Err(ApiError::forbidden());
        }
        {
            let key = if req.uri().path().ends_with("/auth/dev/bootstrap") {
                "bootstrap".into()
            } else {
                cookie(req.headers())
                    .map(hash)
                    .unwrap_or_else(|| "bootstrap".into())
            };
            let mut limits = s
                .mutation_limits
                .lock()
                .map_err(|_| ApiError::bad("Please retry"))?;
            limits.retain(|_, (at, _)| at.elapsed().as_secs() < 60);
            if limits.len() > 10000 {
                return Err(ApiError(
                    axum::http::StatusCode::TOO_MANY_REQUESTS,
                    "Please retry in a minute".into(),
                ));
            }
            let limit = if key == "bootstrap" { 30 } else { 120 };
            let entry = limits.entry(key).or_insert((std::time::Instant::now(), 0));
            entry.1 += 1;
            if entry.1 > limit {
                return Err(ApiError(
                    axum::http::StatusCode::TOO_MANY_REQUESTS,
                    "Too many mutations. Please retry in a minute".into(),
                ));
            }
        }
        if !req.uri().path().ends_with("/auth/dev/bootstrap") {
            let raw = cookie(req.headers()).ok_or_else(ApiError::unauthorized)?;
            let csrf = req
                .headers()
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(ApiError::forbidden)?;
            let valid: bool = crate::repositories::auth::csrf_select_sessions(
                &s.db,
                (hash(raw)).to_owned(),
                (csrf).to_owned(),
            )
            .await?;
            if !valid {
                return Err(ApiError::forbidden());
            }
        }
    }
    Ok(next.run(req).await)
}
async fn establish(s: &AppState, id: Uuid, old: Option<&str>) -> Result<impl IntoResponse> {
    let raw = token();
    let csrf = token();
    let mut tx = s.db.begin().await?;
    if let Some(old) = old {
        crate::repositories::auth::establish_delete_sessions(&tx, (hash(old)).to_owned()).await?;
    }
    crate::repositories::auth::establish_delete_sessions_2(&tx).await?;
    crate::repositories::auth::establish_insert_sessions(
        &tx,
        (hash(&raw)).to_owned(),
        (id).to_owned(),
        (&csrf).to_owned(),
    )
    .await?;
    crate::repositories::auth::establish_update_users(&tx, (id).to_owned()).await?;
    crate::repositories::auth::establish_insert_audit_events(&tx, (id).to_owned()).await?;
    tx.commit().await?;
    let secure = if s.config.origin.starts_with("https:") {
        "; Secure"
    } else {
        ""
    };
    Ok((
        [(
            axum::http::header::SET_COOKIE,
            HeaderValue::from_str(&format!(
                "purrsonnel_session={raw}; HttpOnly; SameSite=Lax; Path=/; Max-Age=43200{secure}"
            ))
            .unwrap(),
        )],
        Json(json!({"csrf_token":csrf})),
    ))
}
pub async fn bootstrap(
    State(s): State<AppState>,
    headers: HeaderMap,
) -> Result<axum::response::Response> {
    if !s.config.dev_auth {
        return Err(ApiError::missing());
    }
    if let Some(raw) = cookie(&headers) {
        if let Some(csrf) = crate::repositories::auth::bootstrap_select_sessions::<_, String>(
            &s.db,
            (hash(raw)).to_owned(),
        )
        .await?
        {
            return Ok(Json(json!({"csrf_token":csrf})).into_response());
        }
    }
    let id = DevAuthProvider
        .resolve(&s.db, &s.config.default_user)
        .await?;
    Ok(establish(&s, id, cookie(&headers)).await?.into_response())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    user_id: Uuid,
}
pub async fn switch(
    State(s): State<AppState>,
    _: Principal,
    headers: HeaderMap,
    Json(body): Json<Switch>,
) -> Result<axum::response::Response> {
    if !s.config.dev_auth {
        return Err(ApiError::missing());
    }
    let id =
        crate::repositories::auth::switch_select_users(&s.db, (body.user_id).to_owned()).await?;
    Ok(establish(&s, id, cookie(&headers)).await?.into_response())
}
pub async fn me(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let user: Value =
        crate::repositories::auth::me_select_people_directory(&s.db, p.id, p.workspace_id).await?;
    let grants: Vec<Value> =
        crate::repositories::auth::me_select_permission_grants(&s.db, p.id, p.workspace_id).await?;
    let identities: Vec<Value> = if s.config.dev_auth {
        crate::repositories::auth::me_select_users(&s.db).await?
    } else {
        vec![]
    };
    let row = crate::repositories::auth::me_select_sessions(
        &s.db,
        (hash(cookie(&headers).unwrap_or(""))).to_owned(),
    )
    .await?;
    Ok(Json(
        json!({"user":user,"workspace_id":p.workspace_id,"grants":grants,"dev_mode":s.config.dev_auth,"identities":identities,"csrf_token":row.try_get::<String>("", "csrf_token")?}),
    ))
}
pub async fn logout(
    State(s): State<AppState>,
    _: Principal,
    headers: HeaderMap,
) -> Result<impl IntoResponse> {
    crate::repositories::auth::logout_delete_sessions(
        &s.db,
        (hash(cookie(&headers).unwrap_or(""))).to_owned(),
    )
    .await?;
    Ok((
        [(
            axum::http::header::SET_COOKIE,
            "purrsonnel_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0",
        )],
        Json(json!({"ok":true})),
    ))
}
