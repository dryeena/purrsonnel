//! Saved lists and bulk jobs belong to one workspace, even for shared people.
use axum::{
    extract::{Path, State},
    Json,
};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    lifecycle::SavedPatch,
    lists::{self, Execute, Saved},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {
    filter: Option<Value>,
    user_ids: Option<Vec<Uuid>>,
    operation: Value,
}

async fn validate_operation(
    db: &impl ConnectionTrait,
    workspace: Uuid,
    operation: &Value,
) -> Result<Option<Value>> {
    if operation["field"] == "primary_department_id" || operation["field"] == "personnel_level_id" {
        let id = Uuid::parse_str(operation["value"].as_str().unwrap_or(""))
            .map_err(|_| ApiError::bad("Choose an active workspace option"))?;
        let query = if operation["field"] == "primary_department_id" {
            "SELECT EXISTS(SELECT 1 FROM departments WHERE id=$1 AND workspace_id=$2 AND active)"
        } else {
            "SELECT EXISTS(SELECT 1 FROM personnel_levels WHERE id=$1 AND workspace_id=$2 AND active)"
        };
        let valid: bool = db
            .query_one(sql(query, vec![id.into(), workspace.into()]))
            .await?
            .ok_or_else(ApiError::missing)?
            .try_get_by_index(0)?;
        if !valid {
            return Err(ApiError::bad("Choose an active workspace option"));
        }
        return Ok(None);
    }
    if operation["field"] != "profile_field" {
        lists::validate_operation(operation)?;
        return Ok(None);
    }
    let field = Uuid::parse_str(operation["field_id"].as_str().unwrap_or(""))
        .map_err(|_| ApiError::bad("Choose a profile field"))?;
    let definition = db.query_one(sql("SELECT to_jsonb(f) FROM profile_field_definitions f WHERE id=$1 AND workspace_id=$2 AND active", vec![field.into(), workspace.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index::<Value>(0)?;
    let key = definition["key"].as_str().unwrap_or("");
    let schema = json!([{"key":key,"label":definition["label"],"type":definition["type"],"options":definition["choices_json"],"required":false,"max_length":definition["validation_json"]["max_length"].as_u64().unwrap_or(4000)}]);
    let mut answers = json!({});
    answers[key] = operation["value"].clone();
    validation::validate_answers(&schema, &answers)?;
    Ok(Some(definition))
}
use crate::{
    auth::WorkspacePrincipal,
    error::{ApiError, Result},
    validation, AppState,
};

fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

async fn targets(
    db: &DatabaseConnection,
    actor: &WorkspacePrincipal,
    filter: &Value,
    permission: &str,
) -> Result<Vec<Value>> {
    lists::validate_filter(filter, 0)?;
    let rows=db.query_all(sql("SELECT to_jsonb(d)||jsonb_build_object('membership_snapshot',to_jsonb(m),'identity_updated_at',u.updated_at) FROM workspace_people_directory d JOIN workspace_memberships m ON m.workspace_id=d.workspace_id AND m.user_id=d.id JOIN users u ON u.id=d.id WHERE d.workspace_id=$1 AND visible_workspace_person($2,$1,d.id,$3) ORDER BY d.display_name,d.id LIMIT 1001",vec![actor.workspace_id.into(),actor.id.into(),permission.to_owned().into()])).await?;
    if rows.len() > 1000 {
        return Err(ApiError::bad(
            "Narrow the list to at most 1,000 scoped people",
        ));
    }
    let mut results = Vec::new();
    for row in rows {
        let value: Value = row.try_get_by_index(0)?;
        if lists::matches(filter, &value) {
            results.push(value);
        }
    }
    Ok(results)
}

pub async fn list(State(state): State<AppState>, actor: WorkspacePrincipal) -> Result<Json<Value>> {
    actor.require(&state, "people.read", None).await?;
    let rows=state.db.query_all(sql("SELECT to_jsonb(l) FROM saved_lists l WHERE workspace_id=$1 AND (owner_user_id=$2 OR (shared_scope='hr' AND has_workspace_permission($2,$1,'workspace.roles.manage',NULL))) ORDER BY name,id",vec![actor.workspace_id.into(),actor.id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn create(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Saved>,
) -> Result<Json<Value>> {
    actor.require(&state, "people.read", None).await?;
    validation::text(&body.name, 120)?;
    lists::validate_filter(&body.filter_ast_json, 0)?;
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("INSERT INTO saved_lists(workspace_id,name,owner_user_id,filter_ast_json) VALUES($1,$2,$3,$4) RETURNING id",vec![actor.workspace_id.into(),body.name.into(),actor.id.into(),body.filter_ast_json.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "list.created",
        "saved_list",
        id,
        json!({"private":true}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn get(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    actor.require(&state, "people.read", None).await?;
    let row=state.db.query_one(sql("SELECT to_jsonb(l) FROM saved_lists l WHERE workspace_id=$1 AND id=$2 AND (owner_user_id=$3 OR (shared_scope='hr' AND has_workspace_permission($3,$1,'workspace.roles.manage',NULL)))",vec![actor.workspace_id.into(),id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    Ok(Json(row.try_get_by_index(0)?))
}

pub async fn update(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<SavedPatch>,
) -> Result<Json<Value>> {
    actor.require(&state, "people.read", None).await?;
    validation::text(&body.name, 120)?;
    lists::validate_filter(&body.filter_ast_json, 0)?;
    if !["private", "hr"].contains(&body.shared_scope.as_str()) {
        return Err(ApiError::bad("Choose private or HR sharing"));
    }
    if body.shared_scope == "hr" {
        actor
            .require(&state, "workspace.roles.manage", None)
            .await?;
    }
    let tx = state.db.begin().await?;
    let result=tx.execute(sql("UPDATE saved_lists SET name=$4,filter_ast_json=$5,shared_scope=$6,updated_at=now() WHERE workspace_id=$1 AND id=$2 AND owner_user_id=$3",vec![actor.workspace_id.into(),id.into(),actor.id.into(),body.name.into(),body.filter_ast_json.into(),body.shared_scope.clone().into()])).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::missing());
    }
    super::audit_workspace(
        &tx,
        &actor,
        "list.updated",
        "saved_list",
        id,
        json!({"shared_scope":body.shared_scope}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn delete(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    actor.require(&state, "people.read", None).await?;
    let tx = state.db.begin().await?;
    let result = tx
        .execute(sql(
            "DELETE FROM saved_lists WHERE workspace_id=$1 AND id=$2 AND owner_user_id=$3",
            vec![actor.workspace_id.into(), id.into(), actor.id.into()],
        ))
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::missing());
    }
    super::audit_workspace(&tx, &actor, "list.deleted", "saved_list", id, json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn run(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let Json(list) = get(State(state.clone()), actor.clone(), Path(id)).await?;
    let mut rows = targets(&state.db, &actor, &list["filter_ast_json"], "people.read").await?;
    for row in &mut rows {
        if let Some(value) = row.as_object_mut() {
            value.remove("membership_snapshot");
            value.remove("identity_updated_at");
        }
    }
    Ok(Json(json!({"total":rows.len(),"items":rows})))
}

pub async fn preview(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Preview>,
) -> Result<Json<Value>> {
    actor.require(&state, "people.bulk_update", None).await?;
    let definition = validate_operation(&state.db, actor.workspace_id, &body.operation).await?;
    if body.operation["field"] == "personnel_level_id" {
        let level = Uuid::parse_str(body.operation["value"].as_str().unwrap_or(""))
            .map_err(|_| ApiError::bad("Invalid personnel level"))?;
        crate::auth::require_assignable_level(&state.db, actor.id, actor.workspace_id, level)
            .await?;
    }
    if body.operation["field"] == "primary_department_id"
        || body.operation["field"] == "personnel_level_id"
    {
        actor.require(&state, "people.edit", None).await?;
    }
    let (filter, rows) = match (body.filter, body.user_ids) {
        (Some(filter), None) => {
            let rows = targets(&state.db, &actor, &filter, "people.edit").await?;
            (filter, rows)
        }
        (None, Some(ids)) if !ids.is_empty() && ids.len() <= 250 => {
            let unique: std::collections::HashSet<_> = ids.iter().copied().collect();
            if unique.len() != ids.len() {
                return Err(ApiError::bad("Select each person only once"));
            }
            let mut rows = Vec::new();
            for id in &ids {
                let row = state.db.query_one(sql("SELECT to_jsonb(d)||jsonb_build_object('membership_snapshot',to_jsonb(m),'identity_updated_at',u.updated_at) FROM workspace_people_directory d JOIN workspace_memberships m ON m.workspace_id=d.workspace_id AND m.user_id=d.id JOIN users u ON u.id=d.id WHERE d.workspace_id=$1 AND d.id=$2 AND visible_workspace_person($3,$1,d.id,'people.edit')", vec![actor.workspace_id.into(), (*id).into(), actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
                rows.push(row.try_get_by_index::<Value>(0)?);
            }
            (json!({"op":"selected","ids":ids}), rows)
        }
        _ => return Err(ApiError::bad("Choose a list or 1 to 250 people")),
    };
    if rows.len() > 250 {
        return Err(ApiError::bad("Narrow this update to at most 250 people"));
    }
    let field = body.operation["field"].as_str().unwrap_or("");
    let mut snapshots = Vec::new();
    for row in &rows {
        let person = Uuid::parse_str(row["id"].as_str().unwrap_or(""))
            .map_err(|_| ApiError::bad("Invalid person"))?;
        let before = if let Some(definition) = &definition {
            if definition["visibility"] == "sensitive" || definition["visibility"] == "self" {
                actor
                    .person(&state, person, "people.read_sensitive")
                    .await?;
            }
            let field_id = Uuid::parse_str(definition["id"].as_str().unwrap_or(""))
                .map_err(|_| ApiError::bad("Invalid field"))?;
            match state.db.query_one(sql("SELECT value_json FROM profile_field_values WHERE definition_id=$1 AND user_id=$2", vec![field_id.into(), person.into()])).await? { Some(value) => value.try_get_by_index::<Value>(0)?, None => Value::Null }
        } else {
            row[field].clone()
        };
        snapshots.push(json!({"id":row["id"],"updated_at":row["identity_updated_at"],"membership_snapshot":row["membership_snapshot"],"before":before,"display_name":row["display_name"]}));
    }
    let row=state.db.query_one(sql("INSERT INTO bulk_change_jobs(workspace_id,creator_user_id,requested_filter_snapshot_json,target_user_ids_json,operation_json,preview_count) VALUES($1,$2,$3,$4,$5,$6) RETURNING id",vec![actor.workspace_id.into(),actor.id.into(),filter.into(),json!(snapshots).into(),body.operation.clone().into(),(rows.len() as i32).into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    Ok(Json(
        json!({"id":id,"count":rows.len(),"targets":snapshots,"operation":body.operation,"expires_in_minutes":30}),
    ))
}

pub async fn execute(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Execute>,
) -> Result<Json<Value>> {
    actor.require(&state, "people.bulk_update", None).await?;
    if !body.confirmed {
        return Err(ApiError::bad("Explicit confirmation is required"));
    }
    let tx = state.db.begin().await?;
    let job=tx.query_one(sql("SELECT target_user_ids_json,operation_json,requested_filter_snapshot_json,status,created_at FROM bulk_change_jobs WHERE workspace_id=$1 AND id=$2 AND creator_user_id=$3 FOR UPDATE",vec![actor.workspace_id.into(),body.preview_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    if job.try_get::<String>("", "status")? != "previewed" {
        return Err(ApiError::conflict("This preview has already been applied"));
    }
    if job.try_get::<chrono::DateTime<chrono::Utc>>("", "created_at")?
        < chrono::Utc::now() - chrono::Duration::minutes(30)
    {
        return Err(ApiError::conflict(
            "Preview expired. Review a fresh preview.",
        ));
    }
    let operation: Value = job.try_get("", "operation_json")?;
    if operation["field"] == "profile_field" {
        let field = Uuid::parse_str(operation["field_id"].as_str().unwrap_or(""))
            .map_err(|_| ApiError::bad("Choose a profile field"))?;
        tx.query_one(sql("SELECT id FROM profile_field_definitions WHERE id=$1 AND workspace_id=$2 AND active FOR SHARE", vec![field.into(), actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    }
    let definition = validate_operation(&tx, actor.workspace_id, &operation).await?;
    if operation["field"] == "personnel_level_id" {
        let level = Uuid::parse_str(operation["value"].as_str().unwrap_or(""))
            .map_err(|_| ApiError::bad("Invalid personnel level"))?;
        crate::auth::require_assignable_level(&tx, actor.id, actor.workspace_id, level).await?;
    }
    if operation["field"] == "primary_department_id" || operation["field"] == "personnel_level_id" {
        actor.require(&state, "people.edit", None).await?;
    }
    let filter: Value = job.try_get("", "requested_filter_snapshot_json")?;
    let selected = filter["op"] == "selected";
    if !selected {
        lists::validate_filter(&filter, 0)?;
    }
    let snapshots: Value = job.try_get("", "target_user_ids_json")?;
    let mut results = Vec::new();
    for snapshot in snapshots
        .as_array()
        .ok_or_else(|| ApiError::bad("Invalid stored snapshot"))?
    {
        let person = Uuid::parse_str(snapshot["id"].as_str().unwrap_or(""))
            .map_err(|_| ApiError::bad("Invalid snapshot"))?;
        let current=tx.query_one(sql("SELECT to_jsonb(m) AS membership,to_jsonb(u)->'updated_at' AS updated_at,u.status AS identity_status,visible_workspace_person($3,$1,$2,'people.edit') AS allowed FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE m.workspace_id=$1 AND m.user_id=$2 FOR UPDATE OF m,u",vec![actor.workspace_id.into(),person.into(),actor.id.into()])).await?;
        let Some(current) = current else {
            results.push(json!({"id":person,"status":"conflict"}));
            continue;
        };
        let membership: Value = current.try_get("", "membership")?;
        let updated: Value = current.try_get("", "updated_at")?;
        let allowed: bool = current.try_get("", "allowed")?;
        let directory=tx.query_one(sql("SELECT to_jsonb(d) FROM workspace_people_directory d WHERE d.workspace_id=$1 AND d.id=$2",vec![actor.workspace_id.into(),person.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index::<Value>(0)?;
        let incompatible = (operation["field"] == "status"
            && operation["value"] == "active"
            && current.try_get::<String>("", "identity_status")? != "active")
            || (operation["field"] == "volunteer_eligible"
                && operation["value"] == true
                && !membership["personnel_level_id"].is_null());
        if operation["field"] == "status"
            && operation["value"] == "active"
            && membership["status"] != "active"
        {
            if let Some(level) = membership["personnel_level_id"]
                .as_str()
                .and_then(|value| Uuid::parse_str(value).ok())
            {
                match crate::auth::require_assignable_level(
                    &tx,
                    actor.id,
                    actor.workspace_id,
                    level,
                )
                .await
                {
                    Ok(()) => {}
                    Err(error) if error.0 == axum::http::StatusCode::FORBIDDEN => {
                        results.push(json!({"id":person,"status":"conflict"}));
                        continue;
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        if !allowed
            || membership != snapshot["membership_snapshot"]
            || updated != snapshot["updated_at"]
            || (!selected && !lists::matches(&filter, &directory))
            || incompatible
        {
            results.push(json!({"id":person,"status":"conflict"}));
            continue;
        }
        if let Some(definition) = &definition {
            if definition["visibility"] == "sensitive" || definition["visibility"] == "self" {
                let permitted: bool = tx
                    .query_one(sql(
                        "SELECT visible_workspace_person($1,$2,$3,'people.read_sensitive')",
                        vec![actor.id.into(), actor.workspace_id.into(), person.into()],
                    ))
                    .await?
                    .ok_or_else(ApiError::forbidden)?
                    .try_get_by_index(0)?;
                if !permitted {
                    results.push(json!({"id":person,"status":"conflict"}));
                    continue;
                }
            }
            let field_id = Uuid::parse_str(definition["id"].as_str().unwrap_or(""))
                .map_err(|_| ApiError::bad("Invalid field"))?;
            crate::repositories::configuration::update_profile_insert_profile_field_values(
                &tx,
                person,
                field_id,
                operation["value"].clone(),
                actor.id,
            )
            .await?;
            crate::repositories::configuration::update_profile_update_users(&tx, person).await?;
        } else if operation["field"] == "primary_department_id" {
            let department = Uuid::parse_str(operation["value"].as_str().unwrap_or(""))
                .map_err(|_| ApiError::bad("Invalid department"))?;
            let can_add: bool = tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM user_departments WHERE workspace_id=$1 AND user_id=$2 AND department_id=$3 AND ended_at IS NULL) OR (SELECT count(*) FROM user_departments WHERE workspace_id=$1 AND user_id=$2 AND ended_at IS NULL)<20",vec![actor.workspace_id.into(),person.into(),department.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
            if !can_add {
                results.push(json!({"id":person,"status":"conflict"}));
                continue;
            }
            tx.execute(sql("UPDATE user_departments SET is_primary=false WHERE workspace_id=$1 AND user_id=$2 AND ended_at IS NULL AND is_primary",vec![actor.workspace_id.into(),person.into()])).await?;
            tx.execute(sql("INSERT INTO user_departments(workspace_id,user_id,department_id,is_primary) VALUES($1,$2,$3,true) ON CONFLICT(user_id,department_id) WHERE ended_at IS NULL DO UPDATE SET is_primary=true",vec![actor.workspace_id.into(),person.into(),department.into()])).await?;
            tx.execute(sql("UPDATE workspace_memberships SET primary_department_id=$3 WHERE workspace_id=$1 AND user_id=$2",vec![actor.workspace_id.into(),person.into(),department.into()])).await?;
        } else if operation["field"] == "personnel_level_id" {
            let level = Uuid::parse_str(operation["value"].as_str().unwrap_or(""))
                .map_err(|_| ApiError::bad("Invalid personnel level"))?;
            tx.execute(sql("UPDATE workspace_memberships SET personnel_level_id=$3,volunteer_eligible=false WHERE workspace_id=$1 AND user_id=$2",vec![actor.workspace_id.into(),person.into(),level.into()])).await?;
        } else if operation["field"] == "status" {
            tx.execute(sql(
                "UPDATE workspace_memberships SET status=$3 WHERE workspace_id=$1 AND user_id=$2",
                vec![
                    actor.workspace_id.into(),
                    person.into(),
                    operation["value"].as_str().unwrap_or("").to_owned().into(),
                ],
            ))
            .await?;
        } else {
            tx.execute(sql("UPDATE workspace_memberships SET volunteer_eligible=$3 WHERE workspace_id=$1 AND user_id=$2",vec![actor.workspace_id.into(),person.into(),operation["value"].as_bool().unwrap_or(false).into()])).await?;
        }
        if actor.workspace_id == Uuid::from_u128(0x00000000_0000_4000_8000_000000000001)
            && definition.is_none()
        {
            tx.execute(sql("UPDATE users u SET personnel_level_id=m.personnel_level_id,primary_department_id=m.primary_department_id,volunteer_eligible=m.volunteer_eligible,updated_at=now() FROM workspace_memberships m WHERE m.workspace_id=$1 AND m.user_id=$2 AND u.id=m.user_id",vec![actor.workspace_id.into(),person.into()])).await?;
        }
        super::audit_workspace(&tx,&actor,"people.bulk_updated","user",person,json!({"field":operation["field"],"before":snapshot["before"],"value":operation["value"]})).await?;
        results.push(json!({"id":person,"status":"updated"}));
    }
    let status = if results.iter().any(|result| result["status"] == "conflict") {
        "partially_failed"
    } else {
        "completed"
    };
    tx.execute(sql(
        "UPDATE bulk_change_jobs SET status=$2,result_json=$3,completed_at=now() WHERE id=$1",
        vec![body.preview_id.into(), status.into(), json!(results).into()],
    ))
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"status":status,"results":results})))
}

#[derive(Deserialize)]
pub struct JobQuery {page:Option<i64>,page_size:Option<i64>,sort:Option<String>,order:Option<String>}
pub async fn jobs(State(state): State<AppState>, actor: WorkspacePrincipal,axum::extract::Query(query):axum::extract::Query<JobQuery>) -> Result<Json<Value>> {
    actor.require(&state, "people.bulk_update", None).await?;
    let column=match query.sort.as_deref().unwrap_or("created_at") {"created_at"=>"j.created_at","operation"=>"j.operation_json->>'field'","preview_count"=>"j.preview_count","status"=>"j.status",_=>return Err(ApiError::bad("Invalid bulk history sort column"))};
    let direction=match query.order.as_deref().unwrap_or("desc") {"asc"=>"ASC","desc"=>"DESC",_=>return Err(ApiError::bad("Invalid sort order"))};
    let page=super::Page{page:query.page,page_size:query.page_size};
    let statement=format!("SELECT to_jsonb(j) FROM bulk_change_jobs j WHERE workspace_id=$1 AND creator_user_id=$2 ORDER BY {column} {direction} NULLS LAST,j.id ASC LIMIT $3 OFFSET $4");
    let rows=state.db.query_all(sql(&statement,vec![actor.workspace_id.into(),actor.id.into(),page.limit().into(),page.offset().into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn job(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    actor.require(&state, "people.bulk_update", None).await?;
    let row=state.db.query_one(sql("SELECT to_jsonb(j) FROM bulk_change_jobs j WHERE workspace_id=$1 AND id=$2 AND creator_user_id=$3",vec![actor.workspace_id.into(),id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    Ok(Json(row.try_get_by_index(0)?))
}
