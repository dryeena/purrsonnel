//! Workspace HR controls advance authorization for sensitive hiring actions.
use axum::{extract::{Path, State}, Json};
use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{auth::WorkspacePrincipal, error::{ApiError, Result}, AppState};

fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

async fn is_hr(db: &impl ConnectionTrait, actor: &WorkspacePrincipal) -> Result<bool> {
    Ok(db.query_one(sql("SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1) OR EXISTS(SELECT 1 FROM workspace_memberships WHERE workspace_id=$2 AND user_id=$1 AND role='hr' AND status='active')", vec![actor.id.into(), actor.workspace_id.into()])).await?.ok_or_else(ApiError::forbidden)?.try_get_by_index(0)?)
}

pub async fn require_advance_approval(tx: &DatabaseTransaction, actor: &WorkspacePrincipal, interview: bool) -> Result<()> {
    if is_hr(tx, actor).await? { return Ok(()); }
    // A shared row lock serializes settings and authorization changes with the action.
    let setting = tx.query_one(sql("SELECT require_interview_approval,require_hiring_approval FROM hiring_approval_settings WHERE workspace_id=$1 FOR SHARE",vec![actor.workspace_id.into()])).await?;
    let required: bool = if let Some(row) = setting { row.try_get_by_index(if interview {0} else {1})? } else { false };
    if required {
        let authorization = tx.query_one(sql("SELECT can_schedule_interviews,can_approve_applications FROM hiring_lead_authorizations WHERE workspace_id=$1 AND user_id=$2 FOR SHARE",vec![actor.workspace_id.into(),actor.id.into()])).await?;
        let allowed = if let Some(row) = authorization {row.try_get_by_index::<bool>(if interview {0} else {1})?} else {false};
        if !allowed { return Err(ApiError(axum::http::StatusCode::FORBIDDEN, if interview { "Ask HR to authorize you to schedule interviews" } else { "Ask HR to authorize you to approve applications" }.into())); }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings { require_interview_approval: bool, require_hiring_approval: bool }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Authorization { can_schedule_interviews: bool, can_approve_applications: bool }

pub async fn get(State(state):State<AppState>, actor:WorkspacePrincipal) -> Result<Json<Value>> {
    let manager = is_hr(&state.db,&actor).await?;
    let setting: Option<Value> = state.db.query_one(sql("SELECT to_jsonb(s) FROM hiring_approval_settings s WHERE workspace_id=$1",vec![actor.workspace_id.into()])).await?.map(|r|r.try_get_by_index(0)).transpose()?;
    let rows=state.db.query_all(sql("SELECT jsonb_build_object('user_id',a.user_id,'display_name',u.display_name,'can_schedule_interviews',a.can_schedule_interviews,'can_approve_applications',a.can_approve_applications) FROM hiring_lead_authorizations a JOIN users u ON u.id=a.user_id JOIN workspace_memberships m ON m.user_id=a.user_id AND m.workspace_id=a.workspace_id WHERE a.workspace_id=$1 AND ($2 OR a.user_id=$3) AND m.status='active' ORDER BY u.display_name,u.id",vec![actor.workspace_id.into(),manager.into(),actor.id.into()])).await?;
    let authorizations:Vec<Value>=rows.into_iter().map(|r|r.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
    Ok(Json(json!({"can_manage":manager,"require_interview_approval":setting.as_ref().is_some_and(|s|s["require_interview_approval"]==true),"require_hiring_approval":setting.as_ref().is_some_and(|s|s["require_hiring_approval"]==true),"authorizations":authorizations})))
}

pub async fn update(State(state):State<AppState>, actor:WorkspacePrincipal, Json(body):Json<Settings>) -> Result<Json<Value>> {
    if !is_hr(&state.db,&actor).await? {return Err(ApiError::forbidden());}
    let tx=state.db.begin().await?;
    tx.execute(sql("INSERT INTO hiring_approval_settings(workspace_id,require_interview_approval,require_hiring_approval) VALUES($1,$2,$3) ON CONFLICT(workspace_id) DO UPDATE SET require_interview_approval=$2,require_hiring_approval=$3",vec![actor.workspace_id.into(),body.require_interview_approval.into(),body.require_hiring_approval.into()])).await?;
    super::audit_workspace(&tx,&actor,"hiring.approval_settings_updated","workspace",actor.workspace_id,json!({"require_interview_approval":body.require_interview_approval,"require_hiring_approval":body.require_hiring_approval})).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn authorize(State(state):State<AppState>, actor:WorkspacePrincipal, Path(person):Path<Uuid>, Json(body):Json<Authorization>) -> Result<Json<Value>> {
    if !is_hr(&state.db,&actor).await? {return Err(ApiError::forbidden());}
    let tx=state.db.begin().await?;
    let exists:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE m.workspace_id=$1 AND m.user_id=$2 AND m.status='active' AND u.status='active' AND m.personnel_level_id IS NOT NULL)",vec![actor.workspace_id.into(),person.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if !exists {return Err(ApiError::bad("Choose an active staff member in this workspace"));}
    tx.execute(sql("INSERT INTO hiring_lead_authorizations(workspace_id,user_id,can_schedule_interviews,can_approve_applications,updated_by) VALUES($1,$2,$3,$4,$5) ON CONFLICT(workspace_id,user_id) DO UPDATE SET can_schedule_interviews=$3,can_approve_applications=$4,updated_by=$5,updated_at=now()",vec![actor.workspace_id.into(),person.into(),body.can_schedule_interviews.into(),body.can_approve_applications.into(),actor.id.into()])).await?;
    super::audit_workspace(&tx,&actor,"hiring.lead_authorization_updated","user",person,json!({"can_schedule_interviews":body.can_schedule_interviews,"can_approve_applications":body.can_approve_applications})).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
