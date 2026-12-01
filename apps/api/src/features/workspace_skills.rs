//! Workspace-local skill catalogs and assignments for shared people.
use axum::{extract::{Path, State}, Json};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;
use crate::{auth::WorkspacePrincipal,error::{ApiError,Result},validation,AppState};

fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

pub async fn list(State(state):State<AppState>, actor:WorkspacePrincipal)->Result<Json<Value>> {
    let rows=state.db.query_all(sql("SELECT to_jsonb(s) FROM skills s WHERE workspace_id=$1 ORDER BY name,id",vec![actor.workspace_id.into()])).await?;
    let items:Vec<Value>=rows.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
    Ok(Json(json!(items)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillName { name:String }
pub async fn create(State(state):State<AppState>,actor:WorkspacePrincipal,Json(body):Json<SkillName>)->Result<Json<Value>> {
    actor.require(&state,"people.edit",None).await?;
    validation::text(&body.name,80)?;
    let tx=state.db.begin().await?;
    let id:Uuid=tx.query_one(sql("INSERT INTO skills(workspace_id,name) VALUES($1,$2) RETURNING id",vec![actor.workspace_id.into(),body.name.trim().to_owned().into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    super::audit_workspace(&tx,&actor,"skill.created","skill",id,json!({"name":body.name})).await?;
    tx.commit().await?; Ok(Json(json!({"id":id})))
}

pub async fn assign(State(state):State<AppState>,actor:WorkspacePrincipal,Path((person,skill)):Path<(Uuid,Uuid)>)->Result<Json<Value>> {
    change(state,actor,person,skill,true).await
}
pub async fn remove(State(state):State<AppState>,actor:WorkspacePrincipal,Path((person,skill)):Path<(Uuid,Uuid)>)->Result<Json<Value>> {
    change(state,actor,person,skill,false).await
}
async fn change(state:AppState,actor:WorkspacePrincipal,person:Uuid,skill:Uuid,add:bool)->Result<Json<Value>> {
    actor.person(&state,person,"people.edit").await?;
    let tx=state.db.begin().await?;
    let valid:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM skills WHERE id=$1 AND workspace_id=$2)",vec![skill.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if !valid {return Err(ApiError::missing());}
    let query=if add {"INSERT INTO user_skills(user_id,skill_id) VALUES($1,$2) ON CONFLICT DO NOTHING"} else {"DELETE FROM user_skills WHERE user_id=$1 AND skill_id=$2"};
    tx.execute(sql(query,vec![person.into(),skill.into()])).await?;
    tx.execute(sql("UPDATE users SET updated_at=now() WHERE id=$1",vec![person.into()])).await?;
    super::audit_workspace(&tx,&actor,"skill.assignment_changed","user",person,json!({"skill_id":skill,"added":add})).await?;
    tx.commit().await?; Ok(Json(json!({"ok":true})))
}
