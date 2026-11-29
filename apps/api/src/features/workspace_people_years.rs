//! Service-year evidence is recorded for one person's workspace membership.
use axum::{extract::{Path, State}, Json};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{auth::WorkspacePrincipal, error::{ApiError, Result}, validation, AppState};
use super::people::YearBody;

fn sql(query:&str,values:Vec<sea_orm::Value>)->Statement { Statement::from_sql_and_values(DbBackend::Postgres,query,values) }

pub async fn list(State(state):State<AppState>,actor:WorkspacePrincipal,Path(person):Path<Uuid>)->Result<Json<Value>> {
    if person!=actor.id { actor.person(&state,person,"people.read").await?; }
    let rows=state.db.query_all(sql("SELECT to_jsonb(y) FROM user_service_years y WHERE workspace_id=$1 AND user_id=$2 ORDER BY year",vec![actor.workspace_id.into(),person.into()])).await?;
    let values:Vec<Value>=rows.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;Ok(Json(json!(values)))
}

pub async fn set(State(state):State<AppState>,actor:WorkspacePrincipal,Path((person,year)):Path<(Uuid,i32)>,Json(body):Json<YearBody>)->Result<Json<Value>> {
    actor.person(&state,person,"people.edit").await?;validation::years(year)?;
    if !["verified","self_reported"].contains(&body.verification_status.as_str()) { return Err(ApiError::bad("Invalid verification status")); }
    let tx=state.db.begin().await?;
    if body.verification_status=="verified" {
        let active=tx.query_one(sql("SELECT d.id FROM user_departments d JOIN workspace_memberships m ON m.workspace_id=d.workspace_id AND m.user_id=d.user_id WHERE d.workspace_id=$1 AND d.user_id=$2 AND m.status='active' AND d.ended_at IS NULL AND d.membership_status='active' LIMIT 1 FOR SHARE OF d,m",vec![actor.workspace_id.into(),person.into()])).await?;
        if active.is_none() { return Err(ApiError::bad("A person needs an active team membership in this workspace before HR can credit a verified year")); }
    }
    tx.execute(sql("INSERT INTO user_service_years(workspace_id,user_id,year,verification_status,verified_by_user_id) VALUES($1,$2,$3,$4,$5) ON CONFLICT(workspace_id,user_id,year) DO UPDATE SET verification_status=EXCLUDED.verification_status,verified_by_user_id=EXCLUDED.verified_by_user_id",vec![actor.workspace_id.into(),person.into(),year.into(),body.verification_status.clone().into(),actor.id.into()])).await?;
    tx.execute(sql("UPDATE users SET updated_at=now() WHERE id=$1",vec![person.into()])).await?;
    super::audit_workspace(&tx,&actor,"service_year.recorded","user",person,json!({"year":year,"verification_status":body.verification_status})).await?;
    tx.commit().await?;Ok(Json(json!({"ok":true})))
}

pub async fn delete(State(state):State<AppState>,actor:WorkspacePrincipal,Path((person,year)):Path<(Uuid,i32)>)->Result<Json<Value>> {
    actor.person(&state,person,"people.edit").await?;validation::years(year)?;
    let tx=state.db.begin().await?;
    tx.execute(sql("DELETE FROM user_service_years WHERE workspace_id=$1 AND user_id=$2 AND year=$3",vec![actor.workspace_id.into(),person.into(),year.into()])).await?;
    tx.execute(sql("UPDATE users SET updated_at=now() WHERE id=$1",vec![person.into()])).await?;
    super::audit_workspace(&tx,&actor,"service_year.removed","user",person,json!({"year":year})).await?;
    tx.commit().await?;Ok(Json(json!({"ok":true})))
}
