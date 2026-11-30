use axum::{
    extract::{Path, State},
    Json,
};
use sea_orm::{ConnectionTrait, DbBackend, DbErr, RuntimeErr, Statement, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

use crate::{
    auth::Principal,
    error::{ApiError, Result},
    validation, AppState,
};

/// List only workspaces accessible to the signed-in person. System
/// administrators have global access without needing a membership.
pub async fn list(State(state): State<AppState>, principal: Principal) -> Result<Json<Vec<Value>>> {
    let statement = Statement::from_sql_and_values(
        DbBackend::Postgres,
        r#"
        SELECT jsonb_build_object(
            'id', w.id,
            'name', w.name,
            'role', CASE WHEN admin.user_id IS NOT NULL THEN 'system' ELSE membership.role END
        )
        FROM workspaces w
        JOIN users person ON person.id = $1 AND person.status = 'active'
        LEFT JOIN workspace_memberships membership
            ON membership.workspace_id = w.id AND membership.user_id = person.id
               AND membership.status = 'active'
        LEFT JOIN system_administrators admin ON admin.user_id = person.id
        WHERE w.active AND (membership.user_id IS NOT NULL OR admin.user_id IS NOT NULL)
        ORDER BY lower(w.name), w.id
        "#,
        vec![principal.id.into()],
    );
    let rows = state.db.query_all(statement).await?;
    let workspaces = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<Vec<Value>, _>>()?;
    Ok(Json(workspaces))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateWorkspace {
    name: String,
}

pub async fn create(
    State(state): State<AppState>,
    actor: Principal,
    Json(body): Json<CreateWorkspace>,
) -> Result<Json<Value>> {
    validation::text(body.name.trim(), 120)?;
    let tx = state.db.begin().await?;
    let allowed: bool=tx.query_one(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT EXISTS(SELECT 1 FROM system_administrators a JOIN users u ON u.id=a.user_id WHERE a.user_id=$1 AND u.status='active')",
        vec![actor.id.into()],
    )).await?.ok_or_else(ApiError::forbidden)?.try_get_by_index(0)?;
    if !allowed {
        return Err(ApiError::forbidden());
    }
    let workspace: Uuid = tx
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO workspaces(name) VALUES($1) RETURNING id",
            vec![body.name.trim().to_owned().into()],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,after_json) VALUES($1,$2,'workspace.created','workspace',$1,$3)",
        vec![workspace.into(),actor.id.into(),json!({"name":body.name.trim()}).into()],
    )).await?;
    tx.commit().await?;
    Ok(Json(json!({"id":workspace,"name":body.name.trim()})))
}

// The database functions check authorization and perform the complete copy in
// one transaction. Translate their expected failures without exposing SQL.
fn copy_error(error: DbErr) -> ApiError {
    let code = match &error {
        DbErr::Exec(RuntimeErr::SqlxError(error)) | DbErr::Query(RuntimeErr::SqlxError(error)) => {
            error
                .as_database_error()
                .and_then(|database| database.code())
                .map(|code| code.into_owned())
        }
        _ => None,
    };
    match code.as_deref() {
        Some("42501") => ApiError::forbidden(),
        Some("P0002") => ApiError::missing(),
        Some("22023") => ApiError::bad("Invalid workspace copy or role"),
        _ => ApiError::from(error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyCopy {
    source_workspace_id: Uuid,
    term_id: Uuid,
    version_id: Uuid,
}

pub async fn copy_policy(
    State(state): State<AppState>,
    actor: Principal,
    Path(target): Path<Uuid>,
    Json(body): Json<PolicyCopy>,
) -> Result<Json<Value>> {
    let row = state
        .db
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT copy_workspace_policy($1,$2,$3,$4,$5)",
            vec![
                actor.id.into(),
                body.source_workspace_id.into(),
                target.into(),
                body.term_id.into(),
                body.version_id.into(),
            ],
        ))
        .await
        .map_err(copy_error)?
        .ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    Ok(Json(json!({"id":id})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleCopy {
    source_workspace_id: Uuid,
    source_event_id: Uuid,
    target_event_id: Uuid,
    department_map: HashMap<Uuid, Uuid>,
    offset_seconds: Option<i32>,
}

pub async fn copy_schedule(
    State(state): State<AppState>,
    actor: Principal,
    Path(target): Path<Uuid>,
    Json(body): Json<ScheduleCopy>,
) -> Result<Json<Value>> {
    let mapping = serde_json::to_value(body.department_map)
        .map_err(|_| ApiError::bad("Invalid department mapping"))?;
    let row = state
        .db
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT copy_workspace_schedule($1,$2,$3,$4,$5,$6,$7)",
            vec![
                actor.id.into(),
                body.source_workspace_id.into(),
                target.into(),
                body.source_event_id.into(),
                body.target_event_id.into(),
                mapping.into(),
                body.offset_seconds.unwrap_or(0).into(),
            ],
        ))
        .await
        .map_err(copy_error)?
        .ok_or_else(ApiError::missing)?;
    Ok(Json(row.try_get_by_index(0)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonShare {
    source_workspace_id: Uuid,
    user_id: Uuid,
}

pub async fn share_person(
    State(state): State<AppState>,
    actor: Principal,
    Path(target): Path<Uuid>,
    Json(body): Json<PersonShare>,
) -> Result<Json<Value>> {
    let row = state
        .db
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT share_workspace_person($1,$2,$3,$4)",
            vec![
                actor.id.into(),
                body.source_workspace_id.into(),
                target.into(),
                body.user_id.into(),
            ],
        ))
        .await
        .map_err(copy_error)?
        .ok_or_else(ApiError::missing)?;
    let added: bool = row.try_get_by_index(0)?;
    Ok(Json(json!({"added":added})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleChange {
    role: String,
}

pub async fn set_role(
    State(state): State<AppState>,
    actor: Principal,
    Path((workspace, person)): Path<(Uuid, Uuid)>,
    Json(body): Json<RoleChange>,
) -> Result<Json<Value>> {
    state
        .db
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT set_workspace_role($1,$2,$3,$4)",
            vec![
                actor.id.into(),
                workspace.into(),
                person.into(),
                body.role.into(),
            ],
        ))
        .await
        .map_err(copy_error)?
        .ok_or_else(ApiError::missing)?;
    Ok(Json(json!({"ok":true})))
}

async fn require_workspace_hr<C: ConnectionTrait>(
    db: &C,
    actor: Uuid,
    workspace: Uuid,
) -> Result<()> {
    let row = db
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT has_workspace_permission($1,$2,'workspace.roles.manage',NULL)",
            vec![actor.into(), workspace.into()],
        ))
        .await?
        .ok_or_else(ApiError::forbidden)?;
    if row.try_get_by_index::<bool>(0)? {
        Ok(())
    } else {
        Err(ApiError::forbidden())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePerson {
    display_name: String,
    email: Option<String>,
}

/// Provision a pending identity in one workspace. Existing identities are added
/// through the sharing operation, so an email collision never creates a copy.
pub async fn create_person(
    State(state): State<AppState>,
    actor: Principal,
    Path(workspace): Path<Uuid>,
    Json(body): Json<CreatePerson>,
) -> Result<Json<Value>> {
    validation::text(body.display_name.trim(), 120)?;
    let email = body
        .email
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if email
        .as_ref()
        .is_some_and(|value| value.len() > 254 || !value.contains('@'))
    {
        return Err(ApiError::bad("Invalid contact email"));
    }
    let tx = state.db.begin().await?;
    require_workspace_hr(&tx, actor.id, workspace).await?;
    let person: Uuid = tx.query_one(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO users(display_name,email,status) VALUES($1,$2,'pending_identity') RETURNING id",
        vec![body.display_name.trim().to_owned().into(), email.into()],
    )).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO workspace_memberships(workspace_id,user_id,status) VALUES($1,$2,'pending_identity')",
        vec![workspace.into(), person.into()],
    )).await?;
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,after_json) VALUES($1,$2,'workspace.person_created','user',$3,$4)",
        vec![workspace.into(), actor.id.into(), person.into(), json!({"status":"pending_identity"}).into()],
    )).await?;
    tx.commit().await?;
    Ok(Json(json!({"id":person,"status":"pending_identity"})))
}

/// HR can view each person's workspace-specific employment and team details.
pub async fn members(
    State(state): State<AppState>,
    actor: Principal,
    Path(workspace): Path<Uuid>,
) -> Result<Json<Value>> {
    require_workspace_hr(&state.db, actor.id, workspace).await?;
    let rows = state.db.query_all(Statement::from_sql_and_values(
        DbBackend::Postgres,
        r#"SELECT jsonb_build_object(
          'user_id',u.id,'display_name',u.display_name,'email',u.email,'role',m.role,'status',m.status,
          'personnel_level_id',m.personnel_level_id,'primary_department_id',m.primary_department_id,
          'volunteer_eligible',m.volunteer_eligible,
          'departments',COALESCE((SELECT jsonb_agg(d.department_id ORDER BY d.department_id)
             FROM user_departments d WHERE d.workspace_id=m.workspace_id AND d.user_id=m.user_id AND d.ended_at IS NULL),'[]'::jsonb))
          FROM workspace_memberships m JOIN users u ON u.id=m.user_id
          WHERE m.workspace_id=$1 ORDER BY u.display_name,u.id"#,
        vec![workspace.into()],
    )).await?;
    let members: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(members)))
}

/// HR needs the full event list when copying schedules, including past events.
pub async fn events(
    State(state): State<AppState>,
    actor: Principal,
    Path(workspace): Path<Uuid>,
) -> Result<Json<Value>> {
    require_workspace_hr(&state.db, actor.id, workspace).await?;
    let rows = state.db.query_all(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT to_jsonb(e) FROM event_editions e WHERE e.workspace_id=$1 ORDER BY e.year DESC,e.name,e.id",
        vec![workspace.into()],
    )).await?;
    let events: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(events)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MembershipUpdate {
    status: String,
    personnel_level_id: Option<Uuid>,
    volunteer_eligible: bool,
}

/// Employment data belongs to the membership; the shared identity is unchanged.
pub async fn update_membership(
    State(state): State<AppState>,
    actor: Principal,
    Path((workspace, person)): Path<(Uuid, Uuid)>,
    Json(body): Json<MembershipUpdate>,
) -> Result<Json<Value>> {
    if !["pending_identity", "active", "inactive", "former"].contains(&body.status.as_str())
        || (body.volunteer_eligible && body.personnel_level_id.is_some())
    {
        return Err(ApiError::bad(
            "Choose a valid status and either staff or volunteer eligibility",
        ));
    }
    let tx = state.db.begin().await?;
    require_workspace_hr(&tx, actor.id, workspace).await?;
    let row=tx.query_one(Statement::from_sql_and_values(
        DbBackend::Postgres,"SELECT to_jsonb(m),u.status AS identity_status FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE m.workspace_id=$1 AND m.user_id=$2 FOR UPDATE OF m",
        vec![workspace.into(),person.into()],
    )).await?.ok_or_else(ApiError::missing)?;
    let before: Value = row.try_get_by_index(0)?;
    if body.status == "active"
        && row.try_get::<String>("", "identity_status")? == "pending_identity"
    {
        return Err(ApiError::bad(
            "Verify and link the external identity before activating this membership",
        ));
    }
    if let Some(level) = body.personnel_level_id {
        if before["personnel_level_id"].as_str() != Some(level.to_string().as_str())
            || (body.status == "active" && before["status"] != "active")
        {
            crate::auth::require_assignable_level(&tx, actor.id, workspace, level).await?;
        }
        let valid:bool=tx.query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,"SELECT EXISTS(SELECT 1 FROM personnel_levels WHERE id=$1 AND workspace_id=$2 AND active)",
            vec![level.into(),workspace.into()],
        )).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !valid {
            return Err(ApiError::bad(
                "Choose an active personnel level in this workspace",
            ));
        }
    }
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,"UPDATE workspace_memberships SET status=$3,personnel_level_id=$4,volunteer_eligible=$5 WHERE workspace_id=$1 AND user_id=$2",
        vec![workspace.into(),person.into(),body.status.clone().into(),body.personnel_level_id.into(),body.volunteer_eligible.into()],
    )).await?;
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,"INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,before_json,after_json) VALUES($1,$2,'workspace.membership_updated','user',$3,$4,$5)",
        vec![workspace.into(),actor.id.into(),person.into(),before.into(),json!({"status":body.status,"personnel_level_id":body.personnel_level_id,"volunteer_eligible":body.volunteer_eligible}).into()],
    )).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepartmentMemberships {
    department_ids: Vec<Uuid>,
    primary_department_id: Option<Uuid>,
}

pub async fn set_departments(
    State(state): State<AppState>,
    actor: Principal,
    Path((workspace, person)): Path<(Uuid, Uuid)>,
    Json(body): Json<DepartmentMemberships>,
) -> Result<Json<Value>> {
    let unique: std::collections::HashSet<_> = body.department_ids.iter().copied().collect();
    if body.department_ids.len() > 20
        || unique.len() != body.department_ids.len()
        || body
            .primary_department_id
            .is_some_and(|id| !unique.contains(&id))
    {
        return Err(ApiError::bad(
            "Choose up to 20 distinct departments and a primary department from that list",
        ));
    }
    let tx = state.db.begin().await?;
    require_workspace_hr(&tx, actor.id, workspace).await?;
    tx.query_one(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT user_id FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2 FOR UPDATE",
        vec![workspace.into(), person.into()],
    ))
    .await?
    .ok_or_else(ApiError::missing)?;
    let valid:i64=tx.query_one(Statement::from_sql_and_values(
        DbBackend::Postgres,"SELECT count(*) FROM departments WHERE workspace_id=$1 AND active AND id=ANY($2::uuid[])",
        vec![workspace.into(),body.department_ids.clone().into()],
    )).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if valid != body.department_ids.len() as i64 {
        return Err(ApiError::bad("Choose active departments in this workspace"));
    }
    let leads_removed:bool=tx.query_one(Statement::from_sql_and_values(
        DbBackend::Postgres,"SELECT EXISTS(SELECT 1 FROM departments WHERE workspace_id=$1 AND lead_user_id=$2 AND NOT (id=ANY($3::uuid[])))",
        vec![workspace.into(),person.into(),body.department_ids.clone().into()],
    )).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if leads_removed {
        return Err(ApiError::conflict(
            "Choose another department lead before removing this membership",
        ));
    }
    // Preserve historical team memberships; never touch the person's other workspaces.
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,"UPDATE user_departments SET ended_at=now(),is_primary=false WHERE workspace_id=$1 AND user_id=$2 AND ended_at IS NULL AND NOT (department_id=ANY($3::uuid[]))",
        vec![workspace.into(),person.into(),body.department_ids.clone().into()],
    )).await?;
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,"UPDATE user_departments SET is_primary=false WHERE workspace_id=$1 AND user_id=$2 AND ended_at IS NULL AND is_primary",
        vec![workspace.into(),person.into()],
    )).await?;
    for department in &body.department_ids {
        tx.execute(Statement::from_sql_and_values(
            DbBackend::Postgres,"INSERT INTO user_departments(workspace_id,user_id,department_id,is_primary) VALUES($1,$2,$3,$4) ON CONFLICT(user_id,department_id) WHERE ended_at IS NULL DO UPDATE SET is_primary=EXCLUDED.is_primary",
            vec![workspace.into(),person.into(),(*department).into(),(body.primary_department_id==Some(*department)).into()],
        )).await?;
    }
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,"UPDATE workspace_memberships SET primary_department_id=$3 WHERE workspace_id=$1 AND user_id=$2",
        vec![workspace.into(),person.into(),body.primary_department_id.into()],
    )).await?;
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,"INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,after_json) VALUES($1,$2,'workspace.departments_updated','user',$3,$4)",
        vec![workspace.into(),actor.id.into(),person.into(),json!({"department_ids":body.department_ids,"primary_department_id":body.primary_department_id}).into()],
    )).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
