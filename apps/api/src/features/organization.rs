use super::audit;
use crate::{
    auth::{Principal, WorkspacePrincipal},
    error::{ApiError, Result},
    validation, AppState,
};
use axum::{extract::State, Json};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;
async fn workspace_audit(
    tx: &sea_orm::DatabaseTransaction,
    p: &WorkspacePrincipal,
    action: &str,
    kind: &str,
    id: Uuid,
    data: Value,
) -> Result<()> {
    tx.execute(Statement::from_sql_and_values(DbBackend::Postgres,"INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,after_json) VALUES($1,$2,$3,$4,$5,$6)",vec![p.workspace_id.into(),p.id.into(),action.to_owned().into(),kind.to_owned().into(),id.into(),data.into()])).await?;
    Ok(())
}
pub async fn tree(State(s): State<AppState>, p: WorkspacePrincipal) -> Result<Json<Value>> {
    // The catalog is workspace-local. Department counts require scoped people access.
    let row=s.db.query_one(Statement::from_sql_and_values(DbBackend::Postgres,r#"
   SELECT jsonb_build_object(
     'departments',COALESCE((SELECT jsonb_agg(to_jsonb(d)||jsonb_build_object('lead_name',u.display_name)||
       CASE WHEN has_workspace_permission($1,$2,'people.read',d.id)
       THEN jsonb_build_object('member_count',(SELECT count(*) FROM user_departments m WHERE m.department_id=d.id AND m.workspace_id=$2 AND m.ended_at IS NULL))
       ELSE '{}'::jsonb END ORDER BY d.name,d.id)
       FROM departments d LEFT JOIN users u ON u.id=d.lead_user_id WHERE d.workspace_id=$2 AND d.active),'[]'::jsonb),
     'divisions',COALESCE((SELECT jsonb_agg(to_jsonb(d)||jsonb_build_object('lead_name',u.display_name) ORDER BY d.name,d.id) FROM divisions d LEFT JOIN users u ON u.id=d.lead_user_id WHERE d.workspace_id=$2 AND d.active),'[]'::jsonb),
     'levels',COALESCE((SELECT jsonb_agg(to_jsonb(l) ORDER BY l.rank,l.id) FROM personnel_levels l WHERE l.workspace_id=$2 AND l.active),'[]'::jsonb),
     'position_levels',COALESCE((SELECT jsonb_agg(to_jsonb(l) ORDER BY l.sort_order,l.id) FROM position_levels l WHERE l.workspace_id=$2 AND l.active),'[]'::jsonb),
     'events',COALESCE((SELECT jsonb_agg(to_jsonb(e) ORDER BY e.year DESC,e.id) FROM event_editions e WHERE e.workspace_id=$2 AND e.active),'[]'::jsonb))
 "#,vec![p.id.into(),p.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let mut tree: Value = row.try_get_by_index(0)?;
    tree["volunteer_max_minutes"] = json!(s.config.max_volunteer_minutes);
    Ok(Json(tree))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Department {
    pub name: String,
    pub slug: String,
    pub division_id: Option<Uuid>,
    pub description: Option<String>,
    pub lead_user_id: Option<Uuid>,
}
pub async fn create_department(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Department>,
) -> Result<Json<Value>> {
    p.require(&s, "organization.manage", None).await?;
    validation::text(&b.name, 100)?;
    validation::text(&b.slug, 100)?;
    let tx = s.db.begin().await?;
    if let Some(lead) = b.lead_user_id {
        let eligible:bool=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT EXISTS(SELECT 1 FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE m.workspace_id=$1 AND m.user_id=$2 AND m.status='active' AND m.personnel_level_id IS NOT NULL AND u.status='active')",vec![p.workspace_id.into(),lead.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !eligible {
            return Err(ApiError::bad(
                "Department lead must be active staff in this workspace",
            ));
        }
    }
    let id:Uuid=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"INSERT INTO departments(workspace_id,name,slug,division_id,description,lead_user_id) VALUES($1,$2,$3,$4,$5,$6) RETURNING id",vec![p.workspace_id.into(),b.name.clone().into(),b.slug.into(),b.division_id.into(),b.description.unwrap_or_default().into(),b.lead_user_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if let Some(lead) = b.lead_user_id {
        tx.execute(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO user_departments(workspace_id,user_id,department_id) VALUES($1,$2,$3)",
            vec![p.workspace_id.into(), lead.into(), id.into()],
        ))
        .await?;
    }
    workspace_audit(
        &tx,
        &p,
        "department.created",
        "department",
        id,
        json!({"name":b.name}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}
#[derive(Deserialize)]
pub struct Division {
    pub name: String,
    pub description: Option<String>,
}
pub async fn create_division(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Division>,
) -> Result<Json<Value>> {
    p.require(&s, "organization.manage", None).await?;
    validation::text(&b.name, 100)?;
    let tx = s.db.begin().await?;
    let id: Uuid = tx
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO divisions(workspace_id,name,description) VALUES($1,$2,$3) RETURNING id",
            vec![
                p.workspace_id.into(),
                b.name.clone().into(),
                b.description.unwrap_or_default().into(),
            ],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    workspace_audit(
        &tx,
        &p,
        "division.created",
        "division",
        id,
        json!({"name":b.name}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}
pub async fn events(State(s): State<AppState>, p: WorkspacePrincipal) -> Result<Json<Value>> {
    p.require(&s, "settings.manage", None).await?;
    let rows=s.db.query_all(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT to_jsonb(e) FROM event_editions e WHERE e.workspace_id=$1 ORDER BY e.active DESC,e.year DESC,e.name",vec![p.workspace_id.into()])).await?;
    let items: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(items)))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub name: String,
    pub year: i32,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub active: Option<bool>,
}
pub async fn create_event(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Event>,
) -> Result<Json<Value>> {
    p.require(&s, "settings.manage", None).await?;
    validation::text(&b.name, 120)?;
    if !(2000..=2100).contains(&b.year)
        || b.ends_at
            .zip(b.starts_at)
            .is_some_and(|(end, start)| end < start)
    {
        return Err(ApiError::bad("Provide a valid event year and date range"));
    }
    let tx = s.db.begin().await?;
    let id:Uuid=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"INSERT INTO event_editions(workspace_id,name,year,starts_at,ends_at,active) VALUES($1,$2,$3,$4,$5,$6) RETURNING id",vec![p.workspace_id.into(),b.name.into(),b.year.into(),b.starts_at.into(),b.ends_at.into(),b.active.unwrap_or(true).into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    workspace_audit(
        &tx,
        &p,
        "event.created",
        "event",
        id,
        json!({"year":b.year}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventUpdate {
    pub active: Option<bool>,
    pub name: Option<String>,
    pub year: Option<i32>,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
}
pub async fn update_event(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>> {
    p.require(&s, "settings.manage", None).await?;
    let b: EventUpdate = serde_json::from_value(body.clone()).map_err(|_|ApiError::bad("Invalid event settings"))?;
    let tx = s.db.begin().await?;
    let current=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT name,year,starts_at,ends_at,active FROM event_editions WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),p.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let name=b.name.unwrap_or(current.try_get("", "name")?);
    let year=b.year.unwrap_or(current.try_get("", "year")?);
    let starts=if body.get("starts_at").is_some() {b.starts_at} else {current.try_get("", "starts_at")?};
    let ends=if body.get("ends_at").is_some() {b.ends_at} else {current.try_get("", "ends_at")?};
    let active=b.active.unwrap_or(current.try_get("", "active")?);
    validation::text(&name,120)?;
    if !(2000..=2100).contains(&year) || ends.zip(starts).is_some_and(|(end,start)| end<start) { return Err(ApiError::bad("Provide a valid event year and date range")); }
    if tx
        .execute(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE event_editions SET active=$3,name=$4,year=$5,starts_at=$6,ends_at=$7 WHERE id=$1 AND workspace_id=$2",
            vec![id.into(), p.workspace_id.into(), active.into(),name.into(),year.into(),starts.into(),ends.into()],
        ))
        .await?
        .rows_affected()
        == 0
    {
        return Err(ApiError::missing());
    }
    workspace_audit(
        &tx,
        &p,
        "event.updated",
        "event",
        id,
        json!({"active":active,"year":year}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn fields(State(s): State<AppState>, p: Principal) -> Result<Json<Value>> {
    p.require(&s, "settings.manage", None).await?;
    Ok(Json(json!(
        crate::repositories::organization::fields_select_profile_field_definitions::<_, Value>(
            &s.db
        )
        .await?
    )))
}
pub async fn people_page_fields(State(s): State<AppState>, p: Principal) -> Result<Json<Value>> {
    p.require(&s, "people.read", None).await?;
    Ok(Json(json!(
        crate::repositories::organization::people_page_fields_select_profile_field_definitions::<
            _,
            Value,
        >(&s.db)
        .await?
    )))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub r#type: String,
    pub choices: Option<Value>,
    pub visibility: Option<String>,
    pub editable_by: Option<String>,
    pub max_length: Option<u32>,
    pub show_on_people_page: Option<bool>,
}
pub async fn create_field(
    State(s): State<AppState>,
    p: Principal,
    Json(b): Json<Field>,
) -> Result<Json<Value>> {
    p.require(&s, "settings.manage", None).await?;
    validation::text(&b.key, 60)?;
    validation::text(&b.label, 120)?;
    if ![
        "text",
        "number",
        "date",
        "boolean",
        "single_select",
        "multi_select",
        "url",
    ]
    .contains(&b.r#type.as_str())
    {
        return Err(ApiError::bad("Unsupported profile field type"));
    }
    let choices = b.choices.unwrap_or(json!([]));
    validation::validate_schema(
        &json!([{"key":b.key,"label":b.label,"type":b.r#type,"options":choices}]),
    )?;
    let visibility = b.visibility.unwrap_or_else(|| "self".into());
    let editable = b.editable_by.unwrap_or_else(|| "hr".into());
    let show = b.show_on_people_page.unwrap_or(false);
    if !["self", "personnel", "sensitive"].contains(&visibility.as_str())
        || !["self", "hr"].contains(&editable.as_str())
        || b.max_length.is_some_and(|m| m == 0 || m > 10000)
        || show && visibility != "personnel"
    {
        return Err(ApiError::bad(
            "People-page fields must use personnel visibility",
        ));
    }
    let mut tx = s.db.begin().await?;
    let id: Uuid =
        crate::repositories::organization::create_field_insert_profile_field_definitions(
            &tx,
            (&b.key).to_owned(),
            (b.label).to_owned(),
            (b.r#type).to_owned(),
            (choices).to_owned(),
            (visibility).to_owned(),
            (editable).to_owned(),
            (json!({"max_length":b.max_length.unwrap_or(4000)})).to_owned(),
            show,
        )
        .await?;
    audit(
        &mut tx,
        p.id,
        "profile_field.created",
        "profile_field",
        id,
        Value::Null,
        json!({"key":b.key,"show_on_people_page":show}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}
