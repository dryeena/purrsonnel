use super::audit;
pub use crate::repositories::directory::Filter;
use crate::{
    auth::{Principal, WorkspacePrincipal},
    error::{ApiError, Result},
    validation, AppState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use sea_orm::TransactionTrait;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;
pub async fn list(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Query(f): Query<Filter>,
) -> Result<Json<Value>> {
    let (rows, total) =
        crate::repositories::directory::list(&s.db, p.id, p.workspace_id, &f).await?;
    Ok(Json(
        json!({"items":rows,"total":total,"page":f.page.unwrap_or(1).clamp(1,100000),"page_size":f.page_size.unwrap_or(25).clamp(1,100)}),
    ))
}
pub async fn get(
    State(s): State<AppState>,
    p: Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    if id != p.id {
        p.person(&s, id, "people.read").await?;
    }
    let mut user: Value =
        crate::repositories::people::get_select_people_directory(&s.db, (id).to_owned()).await?;
    user["managers"] = json!(
        crate::repositories::people::get_select_manager_relationships::<_, Value>(
            &s.db,
            (id).to_owned()
        )
        .await?
    );
    let sensitive: bool =
        crate::repositories::people::get_select_policy(&s.db, (p.id).to_owned(), (id).to_owned())
            .await?;
    if id == p.id || sensitive {
        user["sensitive"] =
            crate::repositories::people::get_select_users(&s.db, (id).to_owned()).await?;
    }
    Ok(Json(user))
}

pub async fn get_scoped(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    let statement = |sql: &str, values: Vec<sea_orm::Value>| {
        Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
    };
    if id != p.id {
        let allowed: bool =
            s.db.query_one(statement(
                "SELECT visible_workspace_person($1,$2,$3,'people.read')",
                vec![p.id.into(), p.workspace_id.into(), id.into()],
            ))
            .await?
            .ok_or_else(ApiError::forbidden)?
            .try_get_by_index(0)?;
        if !allowed {
            return Err(ApiError::forbidden());
        }
    }
    let mut user: Value = if id == p.id {
        crate::repositories::auth::me_select_people_directory(&s.db, id, p.workspace_id).await?
    } else {
        s.db.query_one(statement("SELECT to_jsonb(d) FROM workspace_people_directory d WHERE d.id=$1 AND d.workspace_id=$2",vec![id.into(),p.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?
    };
    let managers=s.db.query_all(statement("SELECT jsonb_build_object('id',u.id,'display_name',u.display_name,'department_id',r.department_id) FROM manager_relationships r JOIN users u ON u.id=r.manager_user_id WHERE r.direct_user_id=$1 AND r.workspace_id=$2 AND r.ended_at IS NULL",vec![id.into(),p.workspace_id.into()])).await?;
    user["managers"] = json!(managers
        .into_iter()
        .map(|row| row.try_get_by_index::<Value>(0))
        .collect::<std::result::Result<Vec<_>, _>>()?);
    let sensitive: bool =
        s.db.query_one(statement(
            "SELECT visible_workspace_person($1,$2,$3,'people.read_sensitive')",
            vec![p.id.into(), p.workspace_id.into(), id.into()],
        ))
        .await?
        .ok_or_else(ApiError::forbidden)?
        .try_get_by_index(0)?;
    if id == p.id || sensitive {
        user["sensitive"] = crate::repositories::people::get_select_users(&s.db, id).await?;
    }
    Ok(Json(user))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub display_name: Option<String>,
    pub status: Option<String>,
    pub volunteer_eligible: Option<bool>,
    pub personnel_level_id: Option<Uuid>,
    pub department_ids: Option<Vec<Uuid>>,
    pub primary_department_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
    pub clear_manager: Option<bool>,
}
pub async fn update(
    State(s): State<AppState>,
    p: Principal,
    Path(id): Path<Uuid>,
    Json(b): Json<Update>,
) -> Result<Json<Value>> {
    p.person(&s, id, "people.edit").await?;
    if let Some(name) = &b.display_name {
        validation::text(name, 120)?;
    }
    if b.status
        .as_deref()
        .is_some_and(|v| !["active", "inactive", "former"].contains(&v))
    {
        return Err(ApiError::bad("Invalid status"));
    }
    // Cross-department membership and rank changes are global HR operations.
    if b.department_ids.is_some()
        || b.personnel_level_id.is_some()
        || b.manager_id.is_some()
        || b.primary_department_id.is_some()
        || b.clear_manager == Some(true)
    {
        p.require(&s, "people.edit", None).await?;
    }
    let mut tx = s.db.begin().await?;
    crate::repositories::people::update_select_policy(&tx).await?; // serialize graph writes
    crate::repositories::people::update_select_users(&tx, (id).to_owned()).await?;
    let before: Value =
        crate::repositories::people::update_select_people_directory(&tx, (id).to_owned()).await?;
    // The legacy editor writes identity status globally. A shared person's status
    // must be changed through workspace membership until this editor is converted.
    if b.status.as_deref().is_some_and(|status| status != "active") {
        use sea_orm::{ConnectionTrait, DbBackend, Statement};
        let shared:bool=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT EXISTS(SELECT 1 FROM workspace_memberships WHERE user_id=$1 AND workspace_id<>'00000000-0000-4000-8000-000000000001' AND status='active')",vec![id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if shared {
            return Err(ApiError::bad(
                "Use Workspace Members to change this person's status in one workspace",
            ));
        }
    }
    if let Some(deps) = &b.department_ids {
        use sea_orm::{ConnectionTrait, DbBackend, Statement};
        let unique: std::collections::HashSet<_> = deps.iter().copied().collect();
        if deps.len() > 20
            || unique.len() != deps.len()
            || b.primary_department_id
                .is_some_and(|d| !unique.contains(&d))
        {
            return Err(ApiError::bad(
                "Choose up to 20 distinct departments and a primary department from that list",
            ));
        }
        let valid:i64=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT count(*) FROM departments WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND active AND id=ANY($1::uuid[])",vec![deps.clone().into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if valid != deps.len() as i64 {
            return Err(ApiError::bad("Choose active departments in this workspace"));
        }
        let leads_removed:bool=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT EXISTS(SELECT 1 FROM departments WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND lead_user_id=$1 AND NOT (id=ANY($2::uuid[])))",vec![id.into(),deps.clone().into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if leads_removed {
            return Err(ApiError::conflict(
                "Choose another department lead before removing this membership",
            ));
        }
    }
    if let Some(manager) = b.manager_id {
        use sea_orm::{ConnectionTrait, DbBackend, Statement};
        let valid:bool=tx.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT EXISTS(SELECT 1 FROM workspace_memberships WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1 AND status='active')",vec![manager.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !valid {
            return Err(ApiError::bad("Choose an active manager in this workspace"));
        }
    }
    if b.volunteer_eligible == Some(true) && !before["personnel_level_id"].is_null() {
        return Err(ApiError::bad("Staff and volunteer roles are separate; convert the person instead of enabling volunteer status"));
    }
    if b.status.as_deref() == Some("active")
        && before["status"] == "pending_identity"
        && before["myfwa_id"].is_null()
    {
        return Err(ApiError::bad(
            "Verify and link the external identity before activating this profile",
        ));
    }
    let volunteer_eligible = if b.personnel_level_id.is_some() {
        Some(false)
    } else {
        b.volunteer_eligible
    };
    crate::repositories::people::update_update_users(
        &tx,
        (id).to_owned(),
        (b.display_name).to_owned(),
        (b.status).to_owned(),
        volunteer_eligible,
        (b.personnel_level_id).to_owned(),
    )
    .await?;
    if let Some(deps) = b.department_ids {
        if deps.len() > 20 || b.primary_department_id.is_some_and(|d| !deps.contains(&d)) {
            return Err(ApiError::bad(
                "Primary department must be an active membership",
            ));
        }
        crate::repositories::people::update_update_user_departments(&tx, (id).to_owned()).await?;
        for dep in deps {
            crate::repositories::people::update_insert_user_departments(
                &tx,
                (id).to_owned(),
                (dep).to_owned(),
                (Some(dep) == b.primary_department_id).to_owned(),
            )
            .await?;
        }
        crate::repositories::people::update_update_users_2(
            &tx,
            (id).to_owned(),
            (b.primary_department_id).to_owned(),
        )
        .await?;
    } else if b.primary_department_id.is_some() {
        return Err(ApiError::bad(
            "Include department_ids when setting a primary department",
        ));
    }
    if b.clear_manager == Some(true) {
        crate::repositories::people::update_update_manager_relationships(&tx, (id).to_owned())
            .await?;
    }
    if let Some(manager) = b.manager_id {
        let cycle: bool = crate::repositories::people::update_with_manager_relationships(
            &tx,
            (id).to_owned(),
            (manager).to_owned(),
        )
        .await?;
        if cycle {
            return Err(ApiError::bad(
                "A manager relationship cannot create a cycle",
            ));
        }
        crate::repositories::people::update_update_manager_relationships_2(&tx, (id).to_owned())
            .await?;
        crate::repositories::people::update_insert_manager_relationships(
            &tx,
            (manager).to_owned(),
            (id).to_owned(),
        )
        .await?;
    }
    crate::repositories::workspaces::sync_legacy_membership(&tx, id).await?;
    audit(
        &mut tx,
        p.id,
        "people.updated",
        "user",
        id,
        before,
        json!({"changed":true}),
    )
    .await?;
    tx.commit().await?;
    get(State(s), p, Path(id)).await
}
pub async fn directs(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    if id != p.id {
        p.person(&s, id, "people.read").await?;
    }
    let rows=s.db.query_all(Statement::from_sql_and_values(DbBackend::Postgres,
  "SELECT to_jsonb(d) FROM workspace_people_directory d JOIN manager_relationships r ON r.direct_user_id=d.id AND r.workspace_id=d.workspace_id WHERE r.manager_user_id=$1 AND r.workspace_id=$2 AND r.ended_at IS NULL AND ($1=$3 OR d.id=$3 OR visible_workspace_person($3,$2,d.id,'people.read')) ORDER BY d.display_name,d.id",
  vec![id.into(),p.workspace_id.into(),p.id.into()],
 )).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}
pub async fn years(
    State(s): State<AppState>,
    p: Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    if id != p.id {
        p.person(&s, id, "people.read").await?;
    }
    Ok(Json(json!(
        crate::repositories::people::years_select_user_service_years::<_, Value>(
            &s.db,
            (id).to_owned()
        )
        .await?
    )))
}
#[derive(Deserialize)]
pub struct YearBody {
    pub verification_status: String,
}
pub async fn set_year(
    State(s): State<AppState>,
    p: Principal,
    Path((id, year)): Path<(Uuid, i32)>,
    Json(b): Json<YearBody>,
) -> Result<Json<Value>> {
    p.person(&s, id, "people.edit").await?;
    validation::years(year)?;
    if !["verified", "self_reported"].contains(&b.verification_status.as_str()) {
        return Err(ApiError::bad("Invalid verification status"));
    }
    if b.verification_status == "verified"
        && !crate::repositories::people::set_year_select_user_departments::<_, bool>(
            &s.db,
            (id).to_owned(),
        )
        .await?
    {
        return Err(ApiError::bad(
            "A person needs an active team membership before HR can credit a verified year",
        ));
    }
    let mut tx = s.db.begin().await?;
    crate::repositories::people::set_year_insert_user_service_years(
        &tx,
        (id).to_owned(),
        (year).to_owned(),
        (&b.verification_status).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    crate::repositories::people::set_year_update_users(&tx, (id).to_owned()).await?;
    audit(
        &mut tx,
        p.id,
        "service_year.recorded",
        "user",
        id,
        Value::Null,
        json!({"year":year,"verification_status":b.verification_status}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn delete_year(
    State(s): State<AppState>,
    p: Principal,
    Path((id, year)): Path<(Uuid, i32)>,
) -> Result<Json<Value>> {
    p.person(&s, id, "people.edit").await?;
    let mut tx = s.db.begin().await?;
    crate::repositories::people::delete_year_delete_user_service_years(
        &tx,
        (id).to_owned(),
        (year).to_owned(),
    )
    .await?;
    crate::repositories::people::delete_year_update_users(&tx, (id).to_owned()).await?;
    audit(
        &mut tx,
        p.id,
        "service_year.removed",
        "user",
        id,
        json!({"year":year}),
        Value::Null,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn skills(State(s): State<AppState>, _: Principal) -> Result<Json<Value>> {
    Ok(Json(json!(
        crate::repositories::people::skills_select_skills::<_, Value>(&s.db).await?
    )))
}
#[derive(Deserialize)]
pub struct Name {
    pub name: String,
}
pub async fn create_skill(
    State(s): State<AppState>,
    p: Principal,
    Json(b): Json<Name>,
) -> Result<Json<Value>> {
    p.require(&s, "people.edit", None).await?;
    validation::text(&b.name, 80)?;
    let mut tx = s.db.begin().await?;
    let id: Uuid =
        crate::repositories::people::create_skill_insert_skills(&tx, (b.name.trim()).to_owned())
            .await?;
    audit(
        &mut tx,
        p.id,
        "skill.created",
        "skill",
        id,
        Value::Null,
        json!({"name":b.name}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}
pub async fn set_skill(
    State(s): State<AppState>,
    p: Principal,
    Path((id, skill)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>> {
    change_skill(s, p, id, skill, true).await
}
pub async fn remove_skill(
    State(s): State<AppState>,
    p: Principal,
    Path((id, skill)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>> {
    change_skill(s, p, id, skill, false).await
}
async fn change_skill(
    s: AppState,
    p: Principal,
    id: Uuid,
    skill: Uuid,
    add: bool,
) -> Result<Json<Value>> {
    p.person(&s, id, "people.edit").await?;
    let mut tx = s.db.begin().await?;
    if add {
        crate::repositories::people::change_skill_insert_user_skills(
            &tx,
            (id).to_owned(),
            (skill).to_owned(),
        )
        .await?;
    } else {
        crate::repositories::people::change_skill_delete_user_skills(
            &tx,
            (id).to_owned(),
            (skill).to_owned(),
        )
        .await?;
    }
    crate::repositories::people::change_skill_update_users(&tx, (id).to_owned()).await?;
    audit(
        &mut tx,
        p.id,
        "skill.assignment_changed",
        "user",
        id,
        Value::Null,
        json!({"skill_id":skill,"added":add}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
