//! Volunteer hours, approvals, and reports are owned by a workspace.
use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement, TransactionTrait};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    lifecycle::Reopen,
    volunteers::{self, Decision, Entry, ManualDecision, TokenQuery},
    Page,
};
use crate::{
    auth::{hash, token, WorkspacePrincipal},
    error::{ApiError, Result},
    validation, AppState,
};

const ORIGINAL: Uuid = Uuid::from_u128(0x00000000_0000_4000_8000_000000000001);
fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

async fn eligible(tx: &DatabaseTransaction, actor: &WorkspacePrincipal) -> Result<bool> {
    let row=tx.query_one(sql("SELECT m.volunteer_eligible AND m.personnel_level_id IS NULL AND m.status='active' AND u.status='active' AND u.myfwa_id IS NOT NULL FROM users u JOIN workspace_memberships m ON m.user_id=u.id WHERE u.id=$1 AND m.workspace_id=$2 FOR UPDATE OF u,m",vec![actor.id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::forbidden)?;
    Ok(row.try_get_by_index(0)?)
}

fn validate_entry(state: &AppState, body: &Entry) -> Result<i32> {
    validation::text(&body.work_description, 2000)?;
    let minutes = volunteers::duration(body)?;
    if minutes > state.config.max_volunteer_minutes {
        return Err(ApiError::bad(format!(
            "Maximum duration is {} minutes",
            state.config.max_volunteer_minutes
        )));
    }
    if body.work_date > Utc::now().date_naive() || body.ended_at.is_some_and(|end| end > Utc::now())
    {
        return Err(ApiError::bad("Hours cannot be recorded in the future"));
    }
    Ok(minutes)
}

#[derive(Deserialize)]
pub struct EntryQuery {page:Option<i64>,page_size:Option<i64>,sort:Option<String>,order:Option<String>,event_id:Option<Uuid>,mine:Option<bool>}
pub async fn list(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Query(query): Query<EntryQuery>,
) -> Result<Json<Value>> {
    let column=match query.sort.as_deref().unwrap_or("created_at") {"created_at"=>"e.created_at","volunteer_name"=>"u.display_name","work_date"=>"e.work_date","department"=>"d.name","minutes_worked"=>"e.minutes_worked","status"=>"e.status",_=>return Err(ApiError::bad("Invalid volunteer sort column"))};
    let direction=match query.order.as_deref().unwrap_or("desc") {"asc"=>"ASC","desc"=>"DESC",_=>return Err(ApiError::bad("Invalid sort order"))};
    let page=Page{page:query.page,page_size:query.page_size};
    let statement=format!("SELECT to_jsonb(e)||jsonb_build_object('volunteer_name',u.display_name,'department',d.name,'event',ev.name,'decided_by_name',a.display_name) FROM volunteer_entries e JOIN users u ON u.id=e.volunteer_user_id JOIN departments d ON d.id=e.department_id LEFT JOIN event_editions ev ON ev.id=e.event_edition_id LEFT JOIN users a ON a.id=e.decided_by_user_id WHERE e.workspace_id=$1 AND (e.volunteer_user_id=$2 OR has_workspace_permission($2,$1,'volunteer.time.approve',e.department_id) OR has_workspace_permission($2,$1,'volunteer.time.admin',e.department_id)) AND ($5::uuid IS NULL OR e.event_edition_id=$5) AND (NOT $6 OR e.volunteer_user_id=$2) ORDER BY {column} {direction} NULLS LAST,e.id ASC LIMIT $3 OFFSET $4");
    let rows=state.db.query_all(sql(&statement,vec![actor.workspace_id.into(),actor.id.into(),page.limit().into(),page.offset().into(),query.event_id.into(),query.mine.unwrap_or(false).into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn get(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let row=state.db.query_one(sql("SELECT volunteer_user_id,department_id,to_jsonb(e) AS data FROM volunteer_entries e WHERE id=$1 AND workspace_id=$2",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if row.try_get::<Uuid>("", "volunteer_user_id")? != actor.id {
        let dept: Uuid = row.try_get("", "department_id")?;
        let allowed:bool=state.db.query_one(sql("SELECT has_workspace_permission($1,$2,'volunteer.time.approve',$3) OR has_workspace_permission($1,$2,'volunteer.time.admin',$3)",vec![actor.id.into(),actor.workspace_id.into(),dept.into()])).await?.ok_or_else(ApiError::forbidden)?.try_get_by_index(0)?;
        if !allowed {
            return Err(ApiError::forbidden());
        }
    }
    Ok(Json(row.try_get("", "data")?))
}

pub async fn create(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Entry>,
) -> Result<Json<Value>> {
    let minutes = validate_entry(&state, &body)?;
    let tx = state.db.begin().await?;
    if !eligible(&tx, &actor).await? {
        return Err(ApiError::bad(
            "A linked, volunteer-eligible identity is required",
        ));
    }
    let overlap:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM volunteer_entries WHERE workspace_id=$1 AND volunteer_user_id=$2 AND status IN ('draft','submitted','approved') AND started_at<$4 AND ended_at>$3)",vec![actor.workspace_id.into(),actor.id.into(),body.started_at.into(),body.ended_at.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if overlap {
        return Err(ApiError::conflict("These times overlap an existing entry"));
    }
    let row=tx.query_one(sql("INSERT INTO volunteer_entries(workspace_id,volunteer_user_id,event_edition_id,department_id,work_date,minutes_worked,started_at,ended_at,work_description) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING id",vec![actor.workspace_id.into(),actor.id.into(),body.event_edition_id.into(),body.department_id.into(),body.work_date.into(),minutes.into(),body.started_at.into(),body.ended_at.into(),body.work_description.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "volunteer.drafted",
        "volunteer_entry",
        id,
        json!({"minutes":minutes}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn edit(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Entry>,
) -> Result<Json<Value>> {
    let minutes = validate_entry(&state, &body)?;
    let tx = state.db.begin().await?;
    // Check ownership before eligibility so another person's draft is never editable.
    // The row is checked again under lock after locking the person's membership.
    let existing=tx.query_one(sql("SELECT volunteer_user_id,status FROM volunteer_entries WHERE id=$1 AND workspace_id=$2",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if existing.try_get::<Uuid>("", "volunteer_user_id")? != actor.id
        || existing.try_get::<String>("", "status")? != "draft"
    {
        return Err(ApiError::conflict("Only your own draft can be edited"));
    }
    if !eligible(&tx, &actor).await? {
        return Err(ApiError::bad(
            "A linked, volunteer-eligible identity is required",
        ));
    }
    let row=tx.query_one(sql("SELECT volunteer_user_id,status FROM volunteer_entries WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if row.try_get::<Uuid>("", "volunteer_user_id")? != actor.id
        || row.try_get::<String>("", "status")? != "draft"
    {
        return Err(ApiError::conflict("Only your own draft can be edited"));
    }
    let overlap:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM volunteer_entries WHERE workspace_id=$1 AND volunteer_user_id=$2 AND id<>$3 AND status IN ('draft','submitted','approved') AND started_at<$5 AND ended_at>$4)",vec![actor.workspace_id.into(),actor.id.into(),id.into(),body.started_at.into(),body.ended_at.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    if overlap {
        return Err(ApiError::conflict("These times overlap another entry"));
    }
    tx.execute(sql("UPDATE volunteer_entries SET department_id=$2,event_edition_id=$3,work_date=$4,minutes_worked=$5,started_at=$6,ended_at=$7,work_description=$8,updated_at=now(),version=version+1 WHERE id=$1",vec![id.into(),body.department_id.into(),body.event_edition_id.into(),body.work_date.into(),minutes.into(),body.started_at.into(),body.ended_at.into(),body.work_description.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "volunteer.draft_edited",
        "volunteer_entry",
        id,
        json!({"minutes":minutes}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn submit(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    transition(state, actor, id, "submitted").await
}
pub async fn withdraw(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    transition(state, actor, id, "withdrawn").await
}

async fn transition(
    state: AppState,
    actor: WorkspacePrincipal,
    id: Uuid,
    status: &str,
) -> Result<Json<Value>> {
    let tx = state.db.begin().await?;
    if status == "submitted" && !eligible(&tx, &actor).await? {
        return Err(ApiError::bad(
            "A linked, eligible volunteer identity is required before submission",
        ));
    }
    let row=tx.query_one(sql("SELECT volunteer_user_id,department_id,status FROM volunteer_entries WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if row.try_get::<Uuid>("", "volunteer_user_id")? != actor.id {
        return Err(ApiError::forbidden());
    }
    let current: String = row.try_get("", "status")?;
    if (status == "submitted" && current != "draft")
        || (status == "withdrawn" && !["draft", "submitted"].contains(&current.as_str()))
    {
        return Err(ApiError::conflict("This entry cannot make that transition"));
    }
    tx.execute(sql("UPDATE volunteer_entries SET status=$2,submitted_at=CASE WHEN $2='submitted' THEN now() ELSE submitted_at END,version=version+1,updated_at=now() WHERE id=$1",vec![id.into(),status.to_owned().into()])).await?;
    tx.execute(sql("UPDATE volunteer_approval_tokens SET revoked_at=now() WHERE entry_id=$1 AND revoked_at IS NULL AND redeemed_at IS NULL",vec![id.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        &format!("volunteer.{status}"),
        "volunteer_entry",
        id,
        json!({"previous_status":current,"status":status}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn qr(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT volunteer_user_id,status FROM volunteer_entries WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if row.try_get::<Uuid>("", "volunteer_user_id")? != actor.id {
        return Err(ApiError::forbidden());
    }
    if row.try_get::<String>("", "status")? != "submitted" {
        return Err(ApiError::conflict(
            "Only submitted entries can have an approval code",
        ));
    }
    tx.execute(sql("UPDATE volunteer_approval_tokens SET revoked_at=now() WHERE entry_id=$1 AND revoked_at IS NULL AND redeemed_at IS NULL",vec![id.into()])).await?;
    let raw = token();
    let row=tx.query_one(sql("INSERT INTO volunteer_approval_tokens(entry_id,token_hash,expires_at) VALUES($1,$2,now()+interval '10 minutes') RETURNING expires_at",vec![id.into(),hash(&raw).into()])).await?.ok_or_else(ApiError::missing)?;
    let expires_at: DateTime<Utc> = row.try_get_by_index(0)?;
    tx.commit().await?;
    let workspace = if actor.workspace_id == ORIGINAL {
        String::new()
    } else {
        format!("&workspace={}", actor.workspace_id)
    };
    Ok(Json(
        json!({"url":format!("{}/volunteer/approve?t={raw}{workspace}",state.config.origin),"expires_at":expires_at}),
    ))
}

async fn staff_approver<C: ConnectionTrait>(db: &C, actor: &WorkspacePrincipal) -> Result<()> {
    let row=db.query_one(sql("SELECT u.id FROM users u JOIN workspace_memberships m ON m.user_id=u.id WHERE u.id=$1 AND u.status='active' AND m.workspace_id=$2 AND m.status='active' AND m.personnel_level_id IS NOT NULL AND has_workspace_permission(u.id,m.workspace_id,'volunteer.time.approve',NULL) FOR SHARE OF u,m",vec![actor.id.into(),actor.workspace_id.into()])).await?;
    if row.is_some() {
        Ok(())
    } else {
        Err(ApiError::forbidden())
    }
}

pub async fn preview(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Query(query): Query<TokenQuery>,
) -> Result<Json<Value>> {
    let row=state.db.query_one(sql("SELECT e.volunteer_user_id,to_jsonb(e)||jsonb_build_object('volunteer_name',u.display_name,'department',d.name) AS data FROM volunteer_approval_tokens t JOIN volunteer_entries e ON e.id=t.entry_id JOIN users u ON u.id=e.volunteer_user_id JOIN departments d ON d.id=e.department_id WHERE e.workspace_id=$2 AND t.token_hash=$1 AND t.expires_at>now() AND t.revoked_at IS NULL AND t.redeemed_at IS NULL AND e.status='submitted'",vec![hash(&query.token).into(),actor.workspace_id.into()])).await?.ok_or_else(||ApiError::conflict("Code expired, used, or revoked. Ask for a new code."))?;
    staff_approver(&state.db, &actor).await?;
    if row.try_get::<Uuid>("", "volunteer_user_id")? == actor.id {
        return Err(ApiError::forbidden());
    }
    Ok(Json(row.try_get("", "data")?))
}

pub async fn decide(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Decision>,
) -> Result<Json<Value>> {
    validation::decision(&body.decision, &body.note)?;
    let tx = state.db.begin().await?;
    let token_hash = hash(&body.token);
    let row=tx.query_one(sql("SELECT t.entry_id FROM volunteer_approval_tokens t JOIN volunteer_entries e ON e.id=t.entry_id WHERE t.token_hash=$1 AND e.workspace_id=$2",vec![token_hash.clone().into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    let result = apply_decision(
        &tx,
        &actor,
        id,
        &body.decision,
        &body.note,
        body.idempotency_key,
        Some(token_hash),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(result))
}

pub async fn decide_manual(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<ManualDecision>,
) -> Result<Json<Value>> {
    validation::decision(&body.decision, &body.note)?;
    let tx = state.db.begin().await?;
    let result = apply_decision(
        &tx,
        &actor,
        body.entry_id,
        &body.decision,
        &body.note,
        body.idempotency_key,
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(result))
}

async fn apply_decision(
    tx: &DatabaseTransaction,
    actor: &WorkspacePrincipal,
    id: Uuid,
    decision: &str,
    note: &str,
    key: Uuid,
    token_hash: Option<String>,
) -> Result<Value> {
    // Entry first, then token: QR rotation, withdrawal, and competing approvals
    // all acquire their locks in the same order.
    let entry=tx.query_one(sql("SELECT volunteer_user_id,status FROM volunteer_entries WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    staff_approver(tx, actor).await?;
    if entry.try_get::<Uuid>("", "volunteer_user_id")? == actor.id {
        return Err(ApiError::forbidden());
    }
    let status = if decision == "approve" {
        "approved"
    } else {
        "rejected"
    };
    if let Some(previous)=tx.query_one(sql("SELECT entry_id,actor_user_id,decision,note,token_hash FROM volunteer_decision_events WHERE idempotency_key=$1",vec![key.into()])).await? {
        if previous.try_get::<Uuid>("","entry_id")?==id && previous.try_get::<Uuid>("","actor_user_id")?==actor.id && previous.try_get::<String>("","decision")?==status && previous.try_get::<String>("","note")?==note && previous.try_get::<Option<String>>("","token_hash")?==token_hash { return Ok(json!({"ok":true,"replayed":true})); }
        return Err(ApiError::conflict("Idempotency key was used for another operation"));
    }
    if entry.try_get::<String>("", "status")? != "submitted" {
        return Err(ApiError::conflict("Only submitted entries can be decided"));
    }
    if let Some(hash) = &token_hash {
        let valid:bool=tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM volunteer_approval_tokens WHERE token_hash=$1 AND entry_id=$2 AND expires_at>now() AND revoked_at IS NULL AND redeemed_at IS NULL)",vec![hash.clone().into(),id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        if !valid {
            return Err(ApiError::conflict("This approval code is no longer usable"));
        }
        tx.execute(sql("UPDATE volunteer_approval_tokens SET redeemed_at=now(),redeemed_by_user_id=$2 WHERE token_hash=$1",vec![hash.clone().into(),actor.id.into()])).await?;
    }
    tx.execute(sql("UPDATE volunteer_entries SET status=$2,decided_at=now(),decided_by_user_id=$3,decision_note=$4,version=version+1,updated_at=now() WHERE id=$1",vec![id.into(),status.into(),actor.id.into(),note.to_owned().into()])).await?;
    tx.execute(sql("UPDATE volunteer_approval_tokens SET revoked_at=now() WHERE entry_id=$1 AND revoked_at IS NULL AND redeemed_at IS NULL",vec![id.into()])).await?;
    tx.execute(sql("INSERT INTO volunteer_decision_events(entry_id,actor_user_id,decision,note,method,idempotency_key,token_hash) VALUES($1,$2,$3,$4,$5,$6,$7)",vec![id.into(),actor.id.into(),status.into(),note.to_owned().into(),if token_hash.is_some(){"qr"}else{"manual"}.into(),key.into(),token_hash.into()])).await?;
    super::audit_workspace(
        tx,
        actor,
        &format!("volunteer.{status}"),
        "volunteer_entry",
        id,
        json!({"status":status}),
    )
    .await?;
    Ok(json!({"ok":true}))
}

pub async fn reopen(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Reopen>,
) -> Result<Json<Value>> {
    validation::text(&body.reason, 2000)?;
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT department_id,status,to_jsonb(e) AS snapshot FROM volunteer_entries e WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    actor
        .require(
            &state,
            "volunteer.time.admin",
            Some(row.try_get("", "department_id")?),
        )
        .await?;
    if !["approved", "rejected"].contains(&row.try_get::<String>("", "status")?.as_str()) {
        return Err(ApiError::conflict("Only decided entries can be reopened"));
    }
    tx.execute(sql("INSERT INTO volunteer_adjustments(entry_id,actor_user_id,reason,previous_json) VALUES($1,$2,$3,$4)",vec![id.into(),actor.id.into(),body.reason.into(),row.try_get::<Value>("","snapshot")?.into()])).await?;
    tx.execute(sql("UPDATE volunteer_entries SET status='draft',submitted_at=NULL,decided_at=NULL,decided_by_user_id=NULL,decision_note=NULL,updated_at=now(),version=version+1 WHERE id=$1",vec![id.into()])).await?;
    tx.execute(sql("UPDATE volunteer_approval_tokens SET revoked_at=now() WHERE entry_id=$1 AND redeemed_at IS NULL AND revoked_at IS NULL",vec![id.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "volunteer.reopened",
        "volunteer_entry",
        id,
        json!({"status":"draft","history_preserved":true}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn report(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    let rows=state.db.query_all(sql("SELECT jsonb_build_object('user_id',u.id,'display_name',u.display_name,'department',d.name,'event_edition_id',ev.id,'event',ev.name,'minutes',sum(e.minutes_worked)) FROM volunteer_entries e JOIN users u ON u.id=e.volunteer_user_id JOIN departments d ON d.id=e.department_id LEFT JOIN event_editions ev ON ev.id=e.event_edition_id WHERE e.workspace_id=$1 AND e.status='approved' AND (e.volunteer_user_id=$2 OR has_workspace_permission($2,$1,'volunteer.time.approve',e.department_id) OR has_workspace_permission($2,$1,'volunteer.time.admin',e.department_id)) GROUP BY u.id,d.id,ev.id ORDER BY d.name,u.display_name",vec![actor.workspace_id.into(),actor.id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}
