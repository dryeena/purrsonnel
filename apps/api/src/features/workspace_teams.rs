//! Department and division updates always use the selected workspace.
use super::lifecycle::{DepartmentPatch, MemberActivity};
use crate::{
    auth::WorkspacePrincipal,
    error::{ApiError, Result},
    validation, AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::{json, Value};
use uuid::Uuid;

fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

pub async fn department(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<DepartmentPatch>,
) -> Result<Json<Value>> {
    actor
        .require(&state, "organization.manage", Some(id))
        .await?;
    if let Some(name) = &body.name {
        validation::text(name, 100)?;
    }
    if body
        .description
        .as_ref()
        .is_some_and(|text| text.len() > 4000)
    {
        return Err(ApiError::bad("Description is too long"));
    }
    let tx = state.db.begin().await?;
    if let Some(lead) = body.lead_user_id {
        let member:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM user_departments d JOIN workspace_memberships m ON m.workspace_id=d.workspace_id AND m.user_id=d.user_id WHERE d.workspace_id=$1 AND d.department_id=$2 AND d.user_id=$3 AND d.ended_at IS NULL AND d.membership_status='active' AND m.status='active')",vec![actor.workspace_id.into(),id.into(),lead.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !member {
            return Err(ApiError::bad(
                "Department lead must be an active department member",
            ));
        }
    }
    let result=tx.execute(sql("UPDATE departments SET name=COALESCE($3,name),description=COALESCE($4,description),lead_user_id=CASE WHEN $6 THEN NULL ELSE COALESCE($5,lead_user_id) END,active=COALESCE($7,active) WHERE workspace_id=$1 AND id=$2",vec![actor.workspace_id.into(),id.into(),body.name.into(),body.description.into(),body.lead_user_id.into(),body.clear_lead.unwrap_or(false).into(),body.active.into()])).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::missing());
    }
    super::audit_workspace(
        &tx,
        &actor,
        "department.updated",
        "department",
        id,
        json!({"updated":true}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn division(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<DepartmentPatch>,
) -> Result<Json<Value>> {
    actor.require(&state, "organization.manage", None).await?;
    if let Some(name) = &body.name {
        validation::text(name, 100)?;
    }
    if body
        .description
        .as_ref()
        .is_some_and(|text| text.len() > 4000)
    {
        return Err(ApiError::bad("Description is too long"));
    }
    let tx = state.db.begin().await?;
    if let Some(lead) = body.lead_user_id {
        let member:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2 AND status='active')",vec![actor.workspace_id.into(),lead.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !member {
            return Err(ApiError::bad(
                "Division lead must be an active member of this workspace",
            ));
        }
    }
    let result=tx.execute(sql("UPDATE divisions SET name=COALESCE($3,name),description=COALESCE($4,description),lead_user_id=CASE WHEN $6 THEN NULL ELSE COALESCE($5,lead_user_id) END,active=COALESCE($7,active) WHERE workspace_id=$1 AND id=$2",vec![actor.workspace_id.into(),id.into(),body.name.into(),body.description.into(),body.lead_user_id.into(),body.clear_lead.unwrap_or(false).into(),body.active.into()])).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::missing());
    }
    super::audit_workspace(
        &tx,
        &actor,
        "division.updated",
        "division",
        id,
        json!({"updated":true}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

async fn check_team(
    state: &AppState,
    actor: &WorkspacePrincipal,
    id: Uuid,
    permission: &str,
) -> Result<()> {
    let row=state.db.query_one(sql("SELECT COALESCE(d.lead_user_id=$3,false) AND EXISTS(SELECT 1 FROM user_departments m WHERE m.workspace_id=d.workspace_id AND m.department_id=d.id AND m.user_id=$3 AND m.ended_at IS NULL AND m.membership_status='active') FROM departments d WHERE d.workspace_id=$1 AND d.id=$2",vec![actor.workspace_id.into(),id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    let lead: bool = row.try_get_by_index(0)?;
    if !lead {
        actor.require(state, permission, Some(id)).await?;
    }
    Ok(())
}

pub async fn members(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    check_team(&state, &actor, id, "people.read").await?;
    let rows=state.db.query_all(sql("SELECT jsonb_build_object('id',u.id,'display_name',u.display_name,'membership_status',d.membership_status) FROM user_departments d JOIN users u ON u.id=d.user_id WHERE d.workspace_id=$1 AND d.department_id=$2 AND d.ended_at IS NULL ORDER BY u.display_name,u.id",vec![actor.workspace_id.into(),id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn member_activity(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Json(body): Json<MemberActivity>,
) -> Result<Json<Value>> {
    if !["active", "inactive"].contains(&body.membership_status.as_str()) {
        return Err(ApiError::bad("Choose active or inactive"));
    }
    check_team(&state, &actor, id, "people.edit").await?;
    let tx = state.db.begin().await?;
    let result=tx.execute(sql("UPDATE user_departments SET membership_status=$4 WHERE workspace_id=$1 AND department_id=$2 AND user_id=$3 AND ended_at IS NULL",vec![actor.workspace_id.into(),id.into(),person.into(),body.membership_status.clone().into()])).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::missing());
    }
    super::audit_workspace(
        &tx,
        &actor,
        "department.member_activity_updated",
        "user",
        person,
        json!({"department_id":id,"membership_status":body.membership_status}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
