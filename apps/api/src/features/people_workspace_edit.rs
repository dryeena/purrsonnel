//! Profile edits use shared identity information and workspace-owned employment data.
use std::collections::HashSet;

use axum::{
    extract::{Path, State},
    Json,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::{json, Value};
use uuid::Uuid;

use super::people::{self, Update};
use crate::{
    auth::WorkspacePrincipal,
    error::{ApiError, Result},
    validation, AppState,
};

fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

pub async fn update(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(person): Path<Uuid>,
    Json(body): Json<Update>,
) -> Result<Json<Value>> {
    let original = Uuid::from_u128(0x00000000_0000_4000_8000_000000000001);
    actor.person(&state, person, "people.edit").await?;
    if let Some(name) = &body.display_name {
        validation::text(name, 120)?;
    }
    if body
        .status
        .as_deref()
        .is_some_and(|status| !["active", "inactive", "former"].contains(&status))
    {
        return Err(ApiError::bad("Invalid status"));
    }
    if body.department_ids.is_some()
        || body.personnel_level_id.is_some()
        || body.manager_id.is_some()
        || body.primary_department_id.is_some()
        || body.clear_manager == Some(true)
    {
        actor.require(&state, "people.edit", None).await?;
    }
    let tx = state.db.begin().await?;
    // Serialize manager graph changes, including changes through the original editor.
    crate::repositories::people::update_select_policy(&tx).await?;
    let row = tx.query_one(sql(
        "SELECT to_jsonb(m),u.status AS identity_status FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE m.workspace_id=$1 AND m.user_id=$2 FOR UPDATE OF m,u",
        vec![actor.workspace_id.into(), person.into()],
    )).await?.ok_or_else(ApiError::missing)?;
    let before: Value = row.try_get_by_index(0)?;
    if body.status.as_deref() == Some("active")
        && row.try_get::<String>("", "identity_status")? != "active"
    {
        return Err(ApiError::bad(
            "Verify and activate the shared identity before activating this membership",
        ));
    }
    let old_level = before["personnel_level_id"]
        .as_str()
        .and_then(|value| Uuid::parse_str(value).ok());
    if body.status.as_deref() == Some("active") && before["status"] != "active" {
        if let Some(level) = body.personnel_level_id.or(old_level) {
            crate::auth::require_assignable_level(&tx, actor.id, actor.workspace_id, level).await?;
        }
    }
    let level = body.personnel_level_id.or(old_level);
    let volunteer = if body.personnel_level_id.is_some() {
        false
    } else {
        body.volunteer_eligible
            .unwrap_or(before["volunteer_eligible"].as_bool().unwrap_or(false))
    };
    if volunteer && level.is_some() {
        return Err(ApiError::bad("Staff and volunteer roles are separate"));
    }
    if let Some(level) = body.personnel_level_id {
        if Some(level) != old_level {
            crate::auth::require_assignable_level(&tx, actor.id, actor.workspace_id, level).await?;
        }
        let valid: bool = tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM personnel_levels WHERE id=$1 AND workspace_id=$2 AND active)", vec![level.into(), actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !valid {
            return Err(ApiError::bad(
                "Choose an active personnel level in this workspace",
            ));
        }
    }
    if let Some(departments) = &body.department_ids {
        let unique: HashSet<_> = departments.iter().copied().collect();
        if departments.len() > 20
            || unique.len() != departments.len()
            || body
                .primary_department_id
                .is_some_and(|id| !unique.contains(&id))
        {
            return Err(ApiError::bad(
                "Choose up to 20 distinct departments and a primary department from that list",
            ));
        }
        let valid: i64 = tx.query_one(sql("SELECT count(*) FROM departments WHERE workspace_id=$1 AND active AND id=ANY($2::uuid[])", vec![actor.workspace_id.into(), departments.clone().into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if valid != departments.len() as i64 {
            return Err(ApiError::bad("Choose active departments in this workspace"));
        }
        let leads_removed: bool = tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM departments WHERE workspace_id=$1 AND lead_user_id=$2 AND NOT (id=ANY($3::uuid[])))", vec![actor.workspace_id.into(), person.into(), departments.clone().into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if leads_removed {
            return Err(ApiError::conflict(
                "Choose another department lead before removing this membership",
            ));
        }
        tx.execute(sql("UPDATE user_departments SET ended_at=now(),is_primary=false WHERE workspace_id=$1 AND user_id=$2 AND ended_at IS NULL AND NOT (department_id=ANY($3::uuid[]))", vec![actor.workspace_id.into(), person.into(), departments.clone().into()])).await?;
        tx.execute(sql("UPDATE user_departments SET is_primary=false WHERE workspace_id=$1 AND user_id=$2 AND ended_at IS NULL AND is_primary", vec![actor.workspace_id.into(), person.into()])).await?;
        for department in departments {
            tx.execute(sql("INSERT INTO user_departments(workspace_id,user_id,department_id,is_primary) VALUES($1,$2,$3,$4) ON CONFLICT(user_id,department_id) WHERE ended_at IS NULL DO UPDATE SET is_primary=EXCLUDED.is_primary", vec![actor.workspace_id.into(), person.into(), (*department).into(), (body.primary_department_id == Some(*department)).into()])).await?;
        }
        tx.execute(sql("UPDATE workspace_memberships SET primary_department_id=$3 WHERE workspace_id=$1 AND user_id=$2", vec![actor.workspace_id.into(), person.into(), body.primary_department_id.into()])).await?;
    } else if body.primary_department_id.is_some() {
        return Err(ApiError::bad(
            "Include department_ids when setting a primary department",
        ));
    }
    if let Some(manager) = body.manager_id {
        let valid: bool = tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2 AND status='active')", vec![actor.workspace_id.into(), manager.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !valid {
            return Err(ApiError::bad("Choose an active manager in this workspace"));
        }
        let cycle: bool = tx.query_one(sql("WITH RECURSIVE chain(id) AS (SELECT $1::uuid UNION SELECT r.direct_user_id FROM manager_relationships r JOIN chain c ON r.manager_user_id=c.id WHERE r.workspace_id=$3 AND r.ended_at IS NULL) SELECT EXISTS(SELECT 1 FROM chain WHERE id=$2)", vec![person.into(), manager.into(), actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if cycle {
            return Err(ApiError::bad(
                "A manager relationship cannot create a cycle",
            ));
        }
    }
    if body.clear_manager == Some(true) || body.manager_id.is_some() {
        tx.execute(sql("UPDATE manager_relationships SET ended_at=now() WHERE workspace_id=$1 AND direct_user_id=$2 AND ended_at IS NULL", vec![actor.workspace_id.into(), person.into()])).await?;
    }
    if let Some(manager) = body.manager_id {
        tx.execute(sql("INSERT INTO manager_relationships(workspace_id,manager_user_id,direct_user_id) VALUES($1,$2,$3)", vec![actor.workspace_id.into(), manager.into(), person.into()])).await?;
    }
    tx.execute(sql("UPDATE workspace_memberships SET status=COALESCE($3,status),personnel_level_id=$4,volunteer_eligible=$5 WHERE workspace_id=$1 AND user_id=$2", vec![actor.workspace_id.into(), person.into(), body.status.into(), level.into(), volunteer.into()])).await?;
    if actor.workspace_id == original {
        // These columns support FWA legacy workflows; identity status remains global.
        tx.execute(sql("UPDATE users u SET display_name=COALESCE($3,u.display_name),personnel_level_id=m.personnel_level_id,primary_department_id=m.primary_department_id,volunteer_eligible=m.volunteer_eligible,updated_at=now() FROM workspace_memberships m WHERE m.workspace_id=$1 AND m.user_id=$2 AND u.id=m.user_id",vec![actor.workspace_id.into(),person.into(),body.display_name.into()])).await?;
    } else if let Some(name) = body.display_name {
        tx.execute(sql(
            "UPDATE users SET display_name=$2,updated_at=now() WHERE id=$1",
            vec![person.into(), name.into()],
        ))
        .await?;
    }
    tx.execute(sql("INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,before_json,after_json) VALUES($1,$2,'people.updated','user',$3,$4,$5)", vec![actor.workspace_id.into(), actor.id.into(), person.into(), before.into(), json!({"changed":true}).into()])).await?;
    tx.commit().await?;
    people::get_scoped(State(state), actor, Path(person)).await
}
