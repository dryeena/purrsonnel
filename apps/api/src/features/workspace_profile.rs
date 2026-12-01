//! Custom profile fields are owned by a workspace; the person identity is shared.
use axum::{
    extract::{Path, State},
    Json,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{configuration::Profile, organization::Field};
use crate::{
    auth::WorkspacePrincipal,
    error::{ApiError, Result},
    validation, AppState,
};

fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

async fn require_field_management(state: &AppState, actor: &WorkspacePrincipal) -> Result<()> {
    if actor.require(state, "people.bulk_update", None).await.is_err() {
        actor.require(state, "settings.manage", None).await?;
    }
    Ok(())
}

pub async fn fields(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    require_field_management(&state, &actor).await?;
    let rows = state.db.query_all(sql("SELECT to_jsonb(f) FROM profile_field_definitions f WHERE workspace_id=$1 ORDER BY display_order,label,id", vec![actor.workspace_id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn people_page_fields(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    actor.require(&state, "people.read", None).await?;
    let rows = state.db.query_all(sql("SELECT to_jsonb(f) FROM profile_field_definitions f WHERE workspace_id=$1 AND active AND show_on_people_page ORDER BY display_order,label,id", vec![actor.workspace_id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn create_field(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Field>,
) -> Result<Json<Value>> {
    require_field_management(&state, &actor).await?;
    validation::text(&body.key, 60)?;
    validation::text(&body.label, 120)?;
    if ![
        "text",
        "number",
        "date",
        "boolean",
        "single_select",
        "multi_select",
        "url",
    ]
    .contains(&body.r#type.as_str())
    {
        return Err(ApiError::bad("Unsupported profile field type"));
    }
    let choices = body.choices.unwrap_or(json!([]));
    validation::validate_schema(
        &json!([{"key":body.key,"label":body.label,"type":body.r#type,"options":choices}]),
    )?;
    let visibility = body.visibility.unwrap_or_else(|| "self".into());
    let editable = body.editable_by.unwrap_or_else(|| "hr".into());
    let show = body.show_on_people_page.unwrap_or(false);
    if !["self", "personnel", "sensitive"].contains(&visibility.as_str())
        || !["self", "hr"].contains(&editable.as_str())
        || body.max_length.is_some_and(|max| max == 0 || max > 10000)
        || (show && visibility != "personnel")
    {
        return Err(ApiError::bad(
            "People-page fields must use personnel visibility",
        ));
    }
    let tx = state.db.begin().await?;
    let row = tx.query_one(sql("INSERT INTO profile_field_definitions(workspace_id,key,label,type,choices_json,visibility,editable_by,validation_json,show_on_people_page) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING id", vec![actor.workspace_id.into(),body.key.clone().into(),body.label.into(),body.r#type.into(),choices.into(),visibility.into(),editable.into(),json!({"max_length":body.max_length.unwrap_or(4000)}).into(),show.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "profile_field.created",
        "profile_field",
        id,
        json!({"key":body.key,"show_on_people_page":show}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnVisibility {
    show_on_people_page: Option<bool>,
    label: Option<String>,
    key: Option<String>,
    visibility: Option<String>,
    editable_by: Option<String>,
    choices: Option<Value>,
    #[serde(rename = "type")]
    field_type: Option<String>,
    max_length: Option<u32>,
}

/// Edit a definition without changing its identity, type, or existing answers.
pub async fn update_column(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<ColumnVisibility>,
) -> Result<Json<Value>> {
    require_field_management(&state, &actor).await?;
    let tx = state.db.begin().await?;
    let row = tx.query_one(sql("SELECT key,label,type,choices_json,visibility,editable_by,show_on_people_page,validation_json FROM profile_field_definitions WHERE id=$1 AND workspace_id=$2 AND active FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let label = body.label.unwrap_or(row.try_get("", "label")?);
    let visibility = body.visibility.unwrap_or(row.try_get("", "visibility")?);
    let editable = body.editable_by.unwrap_or(row.try_get("", "editable_by")?);
    let show = body.show_on_people_page.unwrap_or(row.try_get("", "show_on_people_page")?);
    let choices = body.choices.unwrap_or(row.try_get("", "choices_json")?);
    let key = body.key.unwrap_or(row.try_get("", "key")?);
    let kind = body.field_type.unwrap_or(row.try_get("", "type")?);
    let mut rules: Value = row.try_get("", "validation_json")?;
    if let Some(max) = body.max_length {
        if !(1..=10000).contains(&max) { return Err(ApiError::bad("Maximum length must be between 1 and 10000")); }
        rules["max_length"] = json!(max);
    }
    if !["text", "number", "date", "boolean", "single_select", "multi_select", "url"].contains(&kind.as_str()) {
        return Err(ApiError::bad("Unsupported profile field type"));
    }
    validation::text(&label, 120)?;
    if !["self", "personnel", "sensitive"].contains(&visibility.as_str()) || !["self", "hr"].contains(&editable.as_str()) {
        return Err(ApiError::bad("Invalid visibility or editing policy"));
    }
    if show && visibility != "personnel" {
        return Err(ApiError::bad(
            "Only fields visible to personnel can appear in the People table",
        ));
    }
    let schema = json!([{"key":key,"label":label,"type":kind,"options":choices,"max_length":rules["max_length"].as_u64().unwrap_or(4000)}]);
    validation::validate_schema(&schema)?;
    let duplicate:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM profile_field_definitions WHERE workspace_id=$1 AND id<>$2 AND key=$3)",vec![actor.workspace_id.into(),id.into(),key.clone().into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if duplicate { return Err(ApiError::bad("That field identifier is already in use")); }
    // Removing a choice must never silently invalidate somebody's saved answer.
    {
        let values = tx.query_all(sql("SELECT value_json FROM profile_field_values WHERE definition_id=$1", vec![id.into()])).await?;
        for value in values {
            let mut answers = json!({});
            answers[&key] = value.try_get_by_index::<Value>(0)?;
            validation::validate_answers(&schema, &answers).map_err(|_| ApiError::bad("Existing answers do not fit these settings; update those answers first"))?;
        }
    }
    tx.execute(sql("UPDATE profile_field_definitions SET label=$3,visibility=$4,editable_by=$5,choices_json=$6,show_on_people_page=$7,type=$8,validation_json=$9,key=$10 WHERE id=$1 AND workspace_id=$2",vec![id.into(),actor.workspace_id.into(),label.into(),visibility.into(),editable.into(),choices.into(),show.into(),kind.into(),rules.into(),key.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "profile_field.updated",
        "profile_field",
        id,
        json!({"show_on_people_page":show}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn profile(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(person): Path<Uuid>,
) -> Result<Json<Value>> {
    if person != actor.id {
        actor.person(&state, person, "people.read").await?;
    }
    let sensitive: bool = state
        .db
        .query_one(sql(
            "SELECT visible_workspace_person($1,$2,$3,'people.read_sensitive')",
            vec![actor.id.into(), actor.workspace_id.into(), person.into()],
        ))
        .await?
        .ok_or_else(ApiError::forbidden)?
        .try_get_by_index(0)?;
    let rows = state.db.query_all(sql("SELECT jsonb_build_object('id',f.id,'key',f.key,'label',f.label,'type',f.type,'choices',f.choices_json,'editable_by',f.editable_by,'max_length',f.validation_json->'max_length','value',v.value_json) FROM profile_field_definitions f LEFT JOIN profile_field_values v ON v.definition_id=f.id AND v.user_id=$1 WHERE f.workspace_id=$2 AND f.active AND (f.visibility<>'sensitive' OR $3 OR $4) AND (f.visibility<>'self' OR $3 OR $4) ORDER BY f.display_order,f.label,f.id",vec![person.into(),actor.workspace_id.into(),sensitive.into(),(person==actor.id).into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn update_profile(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(person): Path<Uuid>,
    Json(body): Json<Profile>,
) -> Result<Json<Value>> {
    if person != actor.id {
        actor.person(&state, person, "people.edit").await?;
    }
    if body.values.len() > 50 {
        return Err(ApiError::bad("Too many fields"));
    }
    let tx = state.db.begin().await?;
    for (field, value) in body.values {
        let row = tx.query_one(sql("SELECT key,label,type,choices_json,visibility,editable_by,validation_json FROM profile_field_definitions WHERE id=$1 AND workspace_id=$2 AND active FOR SHARE",vec![field.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
        if person != actor.id || row.try_get::<String>("", "editable_by")? != "self" {
            actor.person(&state, person, "people.edit").await?;
        }
        if person != actor.id && row.try_get::<String>("", "visibility")? == "sensitive" {
            actor
                .person(&state, person, "people.read_sensitive")
                .await?;
        }
        let key: String = row.try_get("", "key")?;
        let rules: Value = row.try_get("", "validation_json")?;
        let schema = json!([{"key":key,"label":row.try_get::<String>("", "label")?,"type":row.try_get::<String>("", "type")?,"options":row.try_get::<Value>("", "choices_json")?,"required":false,"max_length":rules["max_length"].as_u64().unwrap_or(4000)}]);
        let mut answers = json!({});
        answers[&key] = value.clone();
        validation::validate_answers(&schema, &answers)?;
        crate::repositories::configuration::update_profile_insert_profile_field_values(
            &tx, person, field, value, actor.id,
        )
        .await?;
        super::audit_workspace(
            &tx,
            &actor,
            "profile_field.value_updated",
            "user",
            person,
            json!({"field_id":field}),
        )
        .await?;
    }
    crate::repositories::configuration::update_profile_update_users(&tx, person).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
