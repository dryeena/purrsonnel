//! System administrators configure permissions within the selected workspace.
use axum::{
    extract::{Path, State},
    Json,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::{json, Value};
use uuid::Uuid;

use super::configuration::{self, Grant, Level, Mapping, Threshold, PERMISSIONS};
use crate::{
    auth::{Principal, WorkspacePrincipal},
    error::{ApiError, Result},
    validation, AppState,
};

const ORIGINAL: Uuid = Uuid::from_u128(0x00000000_0000_4000_8000_000000000001);
fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

pub async fn create_level(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Level>,
) -> Result<Json<Value>> {
    actor.require(&state, "settings.manage", None).await?;
    validation::text(&body.label, 80)?;
    validation::text(&body.slug, 80)?;
    if !(1..=1000).contains(&body.rank) {
        return Err(ApiError::bad("Rank must be 1–1000"));
    }
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("INSERT INTO personnel_levels(workspace_id,label,slug,rank) VALUES($1,$2,$3,$4) RETURNING id",vec![actor.workspace_id.into(),body.label.clone().into(),body.slug.into(),body.rank.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "level.created",
        "personnel_level",
        id,
        json!({"label":body.label,"rank":body.rank}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn update_level(
    State(state): State<AppState>, actor: WorkspacePrincipal, Path(id): Path<Uuid>, Json(body): Json<Level>,
) -> Result<Json<Value>> {
    actor.require(&state,"settings.manage",None).await?;
    validation::text(&body.label,80)?; validation::text(&body.slug,80)?;
    if !(1..=1000).contains(&body.rank) { return Err(ApiError::bad("Rank must be 1–1000")); }
    let tx=state.db.begin().await?;
    let row=tx.query_one(sql("SELECT rank FROM personnel_levels WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let old_rank:i32=row.try_get_by_index(0)?;
    if old_rank!=body.rank {
        let admin:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1)",vec![actor.id.into()])).await?.ok_or_else(ApiError::forbidden)?.try_get_by_index(0)?;
        if !admin { return Err(ApiError::forbidden()); }
    }
    let duplicate:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM personnel_levels WHERE workspace_id=$1 AND id<>$2 AND (rank=$3 OR slug=$4))",vec![actor.workspace_id.into(),id.into(),body.rank.into(),body.slug.clone().into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if duplicate { return Err(ApiError::bad("That rank or identifier is already in use")); }
    tx.execute(sql("UPDATE personnel_levels SET label=$3,slug=$4,rank=$5 WHERE id=$1 AND workspace_id=$2",vec![id.into(),actor.workspace_id.into(),body.label.clone().into(),body.slug.into(),body.rank.into()])).await?;
    if old_rank!=body.rank { tx.execute(sql("UPDATE workspace_permission_thresholds SET minimum_rank=$3 WHERE workspace_id=$1 AND minimum_rank=$2",vec![actor.workspace_id.into(),old_rank.into(),body.rank.into()])).await?; }
    super::audit_workspace(&tx,&actor,"level.updated","personnel_level",id,json!({"label":body.label,"old_rank":old_rank,"rank":body.rank})).await?;
    tx.commit().await?; Ok(Json(json!({"ok":true})))
}

pub async fn map_level(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Mapping>,
) -> Result<Json<Value>> {
    if actor.workspace_id == ORIGINAL {
        return configuration::map_level(
            State(state),
            Principal { id: actor.id },
            Path(id),
            Json(body),
        )
        .await;
    }
    actor.require(&state, "settings.manage", None).await?;
    let tx = state.db.begin().await?;
    let valid:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM personnel_levels WHERE id=$1 AND workspace_id=$2 AND active)",vec![body.personnel_level_id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if !valid {
        return Err(ApiError::bad(
            "Choose an active personnel level in this workspace",
        ));
    }
    let row=tx.query_one(sql("UPDATE position_levels SET personnel_level_id=$3 WHERE id=$1 AND workspace_id=$2 RETURNING id",vec![id.into(),actor.workspace_id.into(),body.personnel_level_id.into()])).await?;
    if row.is_none() {
        return Err(ApiError::missing());
    }
    super::audit_workspace(
        &tx,
        &actor,
        "level.mapping_updated",
        "position_level",
        id,
        json!({"personnel_level_id":body.personnel_level_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn thresholds(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    actor.require(&state, "settings.manage", None).await?;
    let rows = state.db.query_all(sql("SELECT jsonb_build_object('permission',permission,'minimum_rank',minimum_rank) FROM workspace_permission_thresholds WHERE workspace_id=$1 ORDER BY permission",vec![actor.workspace_id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn set_threshold(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Threshold>,
) -> Result<Json<Value>> {
    actor.require(&state, "settings.manage", None).await?;
    if body.permission == "settings.manage" {
        let admin: bool = state
            .db
            .query_one(sql(
                "SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1)",
                vec![actor.id.into()],
            ))
            .await?
            .ok_or_else(ApiError::forbidden)?
            .try_get_by_index(0)?;
        if !admin {
            return Err(ApiError::forbidden());
        }
    }
    if actor.workspace_id == ORIGINAL {
        return configuration::set_threshold(State(state), Principal { id: actor.id }, Json(body))
            .await;
    }
    if !PERMISSIONS.contains(&body.permission.as_str())
        || body
            .minimum_rank
            .is_some_and(|rank| !(1..=1000).contains(&rank))
    {
        return Err(ApiError::bad("Invalid permission or minimum level"));
    }
    let tx = state.db.begin().await?;
    if let Some(rank) = body.minimum_rank {
        tx.execute(sql("DELETE FROM workspace_permission_disabled WHERE workspace_id=$1 AND permission=$2",vec![actor.workspace_id.into(),body.permission.clone().into()])).await?;
        tx.execute(sql("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source) VALUES($1,$2,$3,'custom') ON CONFLICT(workspace_id,permission) DO UPDATE SET minimum_rank=EXCLUDED.minimum_rank,source='custom'", vec![actor.workspace_id.into(),body.permission.clone().into(),rank.into()])).await?;
    } else {
        tx.execute(sql("INSERT INTO workspace_permission_disabled(workspace_id,permission) VALUES($1,$2) ON CONFLICT DO NOTHING",vec![actor.workspace_id.into(),body.permission.clone().into()])).await?;
        tx.execute(sql(
            "DELETE FROM workspace_permission_thresholds WHERE workspace_id=$1 AND permission=$2",
            vec![actor.workspace_id.into(), body.permission.clone().into()],
        ))
        .await?;
    }
    super::audit_workspace(
        &tx,
        &actor,
        "permission.threshold_updated",
        "permission_threshold",
        actor.id,
        json!({"permission":body.permission,"minimum_rank":body.minimum_rank}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn grants(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    actor.require(&state, "settings.manage", None).await?;
    let rows=state.db.query_all(sql("SELECT to_jsonb(g)||jsonb_build_object('display_name',u.display_name) FROM permission_grants g JOIN users u ON u.id=g.user_id WHERE g.workspace_id=$1 ORDER BY u.display_name,g.permission",vec![actor.workspace_id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!({"permissions":PERMISSIONS,"items":values})))
}

pub async fn grant(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Grant>,
) -> Result<Json<Value>> {
    actor.require(&state, "settings.manage", None).await?;
    if body.permission != "settings.manage" {
        return Err(ApiError::bad(
            "Ordinary permissions are configured by personnel rank",
        ));
    }
    if actor.workspace_id == ORIGINAL {
        return configuration::grant(State(state), Principal { id: actor.id }, Json(body)).await;
    }
    if !PERMISSIONS.contains(&body.permission.as_str())
        || body.permission == "settings.manage"
        || !["global", "department", "division"].contains(&body.scope_type.as_str())
        || (body.scope_type == "global") != body.scope_id.is_none()
    {
        return Err(ApiError::bad("Invalid workspace permission or scope"));
    }
    let tx = state.db.begin().await?;
    let member: bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2)",vec![actor.workspace_id.into(),body.user_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if !member {
        return Err(ApiError::bad("Choose a person in this workspace"));
    }
    if let Some(scope) = body.scope_id {
        let query = if body.scope_type == "department" {
            "SELECT EXISTS(SELECT 1 FROM departments WHERE id=$1 AND workspace_id=$2 AND active)"
        } else {
            "SELECT EXISTS(SELECT 1 FROM divisions WHERE id=$1 AND workspace_id=$2 AND active)"
        };
        let valid: bool = tx
            .query_one(sql(query, vec![scope.into(), actor.workspace_id.into()]))
            .await?
            .ok_or_else(ApiError::missing)?
            .try_get_by_index(0)?;
        if !valid {
            return Err(ApiError::bad("Choose a scope in this workspace"));
        }
    }
    let row=tx.query_one(sql("INSERT INTO permission_grants(workspace_id,user_id,permission,scope_type,scope_id,granted_by) VALUES($1,$2,$3,$4,$5,$6) RETURNING id",vec![actor.workspace_id.into(),body.user_id.into(),body.permission.clone().into(),body.scope_type.clone().into(),body.scope_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(&tx,&actor,"permission.granted","permission_grant",id,json!({"user_id":body.user_id,"permission":body.permission,"scope_type":body.scope_type,"scope_id":body.scope_id})).await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn revoke(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    if actor.workspace_id == ORIGINAL {
        return configuration::revoke(State(state), Principal { id: actor.id }, Path(id)).await;
    }
    actor.require(&state, "settings.manage", None).await?;
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("DELETE FROM permission_grants WHERE id=$1 AND workspace_id=$2 AND permission<>'settings.manage' RETURNING to_jsonb(permission_grants)",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let old: Value = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "permission.revoked",
        "permission_grant",
        id,
        old,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
