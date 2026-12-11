use crate::{
    auth::WorkspacePrincipal,
    error::{ApiError, Result},
    validation, AppState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait, Value};
use serde::Deserialize;
use serde_json::{json, Value as JsonValue};
use uuid::Uuid;
async fn audit_shift(
    tx: &sea_orm::DatabaseTransaction,
    actor: &WorkspacePrincipal,
    action: &str,
    id: Uuid,
    data: JsonValue,
) -> Result<()> {
    tx.execute(stmt(
        "INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,after_json) VALUES($1,$2,$3,'event_shift',$4,$5)",
        vec![actor.workspace_id.into(), actor.id.into(), action.to_owned().into(), id.into(), data.into()],
    )).await?;
    Ok(())
}

fn stmt(sql: &str, values: Vec<Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}
#[derive(Deserialize)]
pub struct Filter {
    event_id: Option<Uuid>,
}
#[derive(Deserialize)]
pub struct StaffFilter {
    department_id: Uuid,
}
pub async fn staff(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Query(f): Query<StaffFilter>,
) -> Result<Json<JsonValue>> {
    p.require(&s, "people.edit", Some(f.department_id)).await?;
    let rows: Vec<JsonValue> =
        s.db.query_all(stmt(
            r#"SELECT jsonb_build_object('id',u.id,'display_name',u.display_name)
           FROM users u JOIN workspace_memberships m ON m.user_id=u.id
           WHERE m.workspace_id=$1 AND m.status='active' AND u.status='active'
             AND m.personnel_level_id IS NOT NULL
           ORDER BY u.display_name,u.id LIMIT 5000"#,
            vec![p.workspace_id.into()],
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(rows)))
}
pub async fn list(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Query(f): Query<Filter>,
) -> Result<Json<JsonValue>> {
    let q = r#"SELECT jsonb_build_object(
      'id',x.id,'event_edition_id',x.event_edition_id,'event',e.name,
      'department_id',x.department_id,'department',d.name,'title',x.title,
      'starts_at',x.starts_at,'ends_at',x.ends_at,'location_label',x.location_label,'slots',x.slots,
      'assigned',COALESCE((SELECT jsonb_agg(jsonb_build_object('id',u.id,'display_name',u.display_name))
        FROM event_shift_assignments a JOIN users u ON u.id=a.user_id WHERE a.shift_id=x.id),'[]'),
      'assigned_count',(SELECT count(*) FROM event_shift_assignments a WHERE a.shift_id=x.id),
      'can_manage',has_workspace_permission($1,$2,'people.edit',x.department_id),
      'claimed_by_me',EXISTS(SELECT 1 FROM event_shift_assignments a WHERE a.shift_id=x.id AND a.user_id=$1))
      FROM event_shifts x JOIN event_editions e ON e.id=x.event_edition_id
      JOIN departments d ON d.id=x.department_id
      WHERE x.workspace_id=$2 AND ($3::uuid IS NULL OR x.event_edition_id=$3)
        AND (has_workspace_permission($1,$2,'people.read',x.department_id)
          OR EXISTS(SELECT 1 FROM event_shift_assignments a WHERE a.shift_id=x.id AND a.user_id=$1)
          OR (e.active AND (SELECT count(*) FROM event_shift_assignments a WHERE a.shift_id=x.id)<x.slots
              AND EXISTS(SELECT 1 FROM workspace_memberships m WHERE m.user_id=$1 AND m.workspace_id=$2
                  AND m.status='active' AND m.personnel_level_id IS NOT NULL))
          OR (e.active AND EXISTS(SELECT 1 FROM workspace_memberships m WHERE m.user_id=$1
              AND m.workspace_id=$2 AND m.status='active' AND m.volunteer_eligible AND m.personnel_level_id IS NULL)))
      ORDER BY x.starts_at,d.name,x.id"#;
    let rows: Vec<JsonValue> =
        s.db.query_all(stmt(
            q,
            vec![p.id.into(), p.workspace_id.into(), f.event_id.into()],
        ))
        .await?
        .into_iter()
        .map(|r| r.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(rows)))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shift {
    event_edition_id: Uuid,
    department_id: Uuid,
    title: String,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    location_label: Option<String>,
    slots: i32,
}
pub async fn create(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Shift>,
) -> Result<Json<JsonValue>> {
    p.require(&s, "people.edit", Some(b.department_id)).await?;
    validation::text(&b.title, 160)?;
    if b.ends_at <= b.starts_at || b.slots < 1 || b.slots > 200 {
        return Err(ApiError::bad(
            "Provide a valid shift time and number of openings",
        ));
    }
    let tx = s.db.begin().await?;
    let id:Uuid=tx.query_one(stmt("INSERT INTO event_shifts(workspace_id,event_edition_id,department_id,title,starts_at,ends_at,location_label,slots,created_by_user_id) SELECT $1,$2,$3,$4,$5,$6,$7,$8,$9 WHERE EXISTS(SELECT 1 FROM event_editions WHERE id=$2 AND workspace_id=$1 AND active) RETURNING id",vec![p.workspace_id.into(),b.event_edition_id.into(),b.department_id.into(),b.title.into(),b.starts_at.into(),b.ends_at.into(),b.location_label.unwrap_or_default().into(),b.slots.into(),p.id.into()])).await?.ok_or_else(||ApiError::bad("Choose an active event in this workspace"))?.try_get_by_index(0)?;
    audit_shift(
        &tx,
        &p,
        "schedule.shift_created",
        id,
        json!({"department_id":b.department_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}
pub async fn claim(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<JsonValue>> {
    let tx = s.db.begin().await?;
    // Lock the shift before checking capacity to prevent concurrent overbooking.
    tx.query_one(stmt(
        "SELECT id FROM event_shifts WHERE id=$1 AND workspace_id=$2 FOR UPDATE",
        vec![id.into(), p.workspace_id.into()],
    ))
    .await?
    .ok_or_else(ApiError::missing)?;
    let n=tx.execute(stmt("INSERT INTO event_shift_assignments(shift_id,user_id) SELECT x.id,$2 FROM event_shifts x JOIN event_editions e ON e.id=x.event_edition_id JOIN workspace_memberships m ON m.user_id=$2 AND m.workspace_id=x.workspace_id JOIN users u ON u.id=m.user_id WHERE x.id=$1 AND x.workspace_id=$3 AND e.active AND u.status='active' AND m.status='active' AND m.volunteer_eligible AND m.personnel_level_id IS NULL AND (SELECT count(*) FROM event_shift_assignments WHERE shift_id=x.id)<x.slots ON CONFLICT DO NOTHING",vec![id.into(),p.id.into(),p.workspace_id.into()])).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::conflict("This opening is no longer available"));
    }
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    user_id: Uuid,
}
pub async fn assign(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(b): Json<Assignment>,
) -> Result<Json<JsonValue>> {
    let tx = s.db.begin().await?;
    let department: Uuid = tx
        .query_one(stmt(
            "SELECT department_id FROM event_shifts WHERE id=$1 AND workspace_id=$2 FOR UPDATE",
            vec![id.into(), p.workspace_id.into()],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    p.require(&s, "people.edit", Some(department)).await?;
    let n=tx.execute(stmt("INSERT INTO event_shift_assignments(shift_id,user_id,assigned_by_user_id) SELECT x.id,u.id,$3 FROM event_shifts x JOIN workspace_memberships m ON m.workspace_id=x.workspace_id AND m.user_id=$2 JOIN users u ON u.id=m.user_id WHERE x.id=$1 AND x.workspace_id=$4 AND u.status='active' AND m.status='active' AND m.personnel_level_id IS NOT NULL AND (SELECT count(*) FROM event_shift_assignments WHERE shift_id=x.id)<x.slots ON CONFLICT DO NOTHING",vec![id.into(),b.user_id.into(),p.id.into(),p.workspace_id.into()])).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::conflict(
            "Shift is full or staff member is unavailable",
        ));
    }
    audit_shift(
        &tx,
        &p,
        "schedule.assigned",
        id,
        json!({"user_id":b.user_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
