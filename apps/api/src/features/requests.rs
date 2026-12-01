//! Requests are delivered to a fixed recipient snapshot. A team member claims a
//! request before completion; concurrent claimers cannot both take ownership.
use super::Page;
use crate::{
    auth::{hash, WorkspacePrincipal},
    error::{ApiError, Result},
    validation, AppState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

fn statement(sql: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}
async fn request_audit(
    tx: &sea_orm::DatabaseTransaction,
    p: &WorkspacePrincipal,
    action: &str,
    id: Uuid,
    before: Value,
    after: Value,
) -> Result<()> {
    tx.execute(statement("INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,before_json,after_json) VALUES($1,$2,$3,'service_request',$4,$5,$6)",vec![p.workspace_id.into(),p.id.into(),action.to_owned().into(),id.into(),before.into(),after.into()])).await?;
    Ok(())
}

pub async fn recipients(State(s): State<AppState>, p: WorkspacePrincipal) -> Result<Json<Value>> {
    let departments:Vec<Value>=s.db.query_all(statement("SELECT jsonb_build_object('id',d.id,'name',d.name,'recipient_count',(SELECT count(*) FROM user_departments m JOIN workspace_memberships wm ON wm.user_id=m.user_id AND wm.workspace_id=m.workspace_id JOIN users u ON u.id=m.user_id WHERE m.department_id=d.id AND m.workspace_id=$2 AND m.ended_at IS NULL AND m.membership_status='active' AND wm.status='active' AND u.status='active' AND u.id<>$1)) FROM departments d WHERE d.workspace_id=$2 AND d.active AND has_workspace_permission($1,$2,'requests.send',d.id) ORDER BY d.name",vec![p.id.into(),p.workspace_id.into()])).await?.into_iter().map(|r|r.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
    let people:Vec<Value>=s.db.query_all(statement("SELECT jsonb_build_object('id',d.id,'display_name',d.display_name,'department',d.department) FROM workspace_people_directory d JOIN users u ON u.id=d.id WHERE d.workspace_id=$2 AND d.status='active' AND u.status='active' AND d.id<>$1 AND visible_workspace_person($1,$2,d.id,'requests.send') ORDER BY d.display_name LIMIT 500",vec![p.id.into(),p.workspace_id.into()])).await?.into_iter().map(|r|r.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
    Ok(Json(json!({"departments":departments,"people":people})))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    pub recipient_user_id: Option<Uuid>,
    pub recipient_department_id: Option<Uuid>,
    pub title: String,
    pub body: String,
    pub urgency: String,
    pub due_at: Option<DateTime<Utc>>,
    pub idempotency_key: Uuid,
}
pub fn validate_create(b: &Create) -> Result<()> {
    validation::text(&b.title, 160)?;
    validation::text(&b.body, 4000)?;
    if b.recipient_user_id.is_some() == b.recipient_department_id.is_some() {
        return Err(ApiError::bad("Choose exactly one team or person"));
    }
    if !["normal", "urgent"].contains(&b.urgency.as_str()) {
        return Err(ApiError::bad("Choose normal or urgent priority"));
    }
    Ok(())
}
#[derive(Deserialize)]
pub struct RequestPage {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub view: Option<String>,
    pub status: Option<String>,
    pub q: Option<String>,
}
impl RequestPage {
    fn pagination(&self) -> Result<Page> {
        let parse = |value: &Option<String>, name: &str| {
            value
                .as_deref()
                .map(|raw| {
                    raw.parse::<i64>()
                        .map_err(|_| ApiError::bad(format!("{name} must be a whole number")))
                })
                .transpose()
        };
        Ok(Page {
            page: parse(&self.page, "page")?,
            page_size: parse(&self.page_size, "page_size")?,
        })
    }
}
pub async fn create(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Create>,
) -> Result<Json<Value>> {
    validate_create(&b)?;
    if let Some(dept) = b.recipient_department_id {
        p.require(&s, "requests.send", Some(dept)).await?;
    }
    if let Some(person) = b.recipient_user_id {
        if person == p.id {
            return Err(ApiError::bad("Choose another person"));
        }
        p.person(&s, person, "requests.send").await?;
    }
    let digest = hash(&serde_json::to_string(&b).map_err(|_| ApiError::bad("Invalid request"))?);
    let mut tx = s.db.begin().await?;
    // Lock the audience against membership/person changes until the snapshot commits.
    let recipients: Vec<Uuid> = if let Some(dept) = b.recipient_department_id {
        tx.query_one(statement(
            "SELECT id FROM departments WHERE id=$1 AND workspace_id=$2 AND active FOR SHARE",
            vec![dept.into(), p.workspace_id.into()],
        ))
        .await?
        .ok_or_else(ApiError::missing)?;
        tx.query_all(statement("SELECT u.id FROM users u JOIN user_departments m ON m.user_id=u.id JOIN workspace_memberships wm ON wm.user_id=u.id AND wm.workspace_id=m.workspace_id WHERE m.department_id=$1 AND m.workspace_id=$2 AND m.ended_at IS NULL AND m.membership_status='active' AND wm.status='active' AND u.status='active' AND u.id<>$3 ORDER BY u.id FOR SHARE OF u,m,wm",vec![dept.into(),p.workspace_id.into(),p.id.into()])).await?.into_iter().map(|r|r.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?
    } else {
        let row=tx.query_one(statement("SELECT u.id FROM users u JOIN workspace_memberships m ON m.user_id=u.id WHERE u.id=$1 AND m.workspace_id=$2 AND u.status='active' AND m.status='active' FOR SHARE OF u,m",vec![b.recipient_user_id.into(),p.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
        vec![row.try_get_by_index(0)?]
    };
    if recipients.is_empty() || recipients.len() > 250 {
        return Err(ApiError::bad(
            "Choose a recipient or a team with 1–250 other active members",
        ));
    }
    let new_id:Option<Uuid>=tx.query_one(statement("INSERT INTO service_requests(workspace_id,sender_user_id,recipient_user_id,recipient_department_id,title,body,urgency,due_at,idempotency_key,payload_sha256) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT(workspace_id,sender_user_id,idempotency_key) DO NOTHING RETURNING id",vec![p.workspace_id.into(),p.id.into(),b.recipient_user_id.into(),b.recipient_department_id.into(),b.title.clone().into(),b.body.clone().into(),b.urgency.clone().into(),b.due_at.into(),b.idempotency_key.into(),digest.clone().into()])).await?.map(|row|row.try_get_by_index(0)).transpose()?;
    let Some(id) = new_id else {
        let prior=tx.query_one(statement("SELECT id,payload_sha256 FROM service_requests WHERE workspace_id=$1 AND sender_user_id=$2 AND idempotency_key=$3",vec![p.workspace_id.into(),p.id.into(),b.idempotency_key.into()])).await?.ok_or_else(ApiError::missing)?;
        if prior.try_get::<String>("", "payload_sha256")? != digest {
            return Err(ApiError::conflict(
                "This submission key belongs to a different request",
            ));
        }
        return Ok(Json(
            json!({"id":prior.try_get::<Uuid>("", "id")?,"replayed":true}),
        ));
    };
    let mut queued = 0u64;
    let mut suppressed = 0u64;
    for user in &recipients {
        crate::repositories::requests::create_insert_request_recipients(
            &tx,
            (id).to_owned(),
            (user).to_owned(),
        )
        .await?;
        let (pending, skipped) = super::request_follow_up::notify(
            &mut tx,
            s.push_enabled(),
            *user,
            id,
            "service_request",
            &b.urgency,
        )
        .await?;
        queued += pending;
        suppressed += skipped;
    }
    request_audit(&tx,&p,"request.sent",id,Value::Null,json!({"recipient_count":recipients.len(),"recipient_department_id":b.recipient_department_id,"recipient_user_id":b.recipient_user_id,"push_queued":queued})).await?;
    super::request_follow_up::activity(
        &mut tx,
        id,
        Some(p.id),
        "sent",
        json!({"recipient_count":recipients.len()}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"id":id,"recipient_count":recipients.len(),"push_queued":queued,"push_suppressed":suppressed,"push_enabled":s.push_enabled()}),
    ))
}

pub async fn list(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Query(query): Query<RequestPage>,
) -> Result<Json<Value>> {
    let view = query.view.as_deref().unwrap_or("all");
    if !["all", "inbox", "sent"].contains(&view) {
        return Err(ApiError::bad("Unknown inbox view"));
    }
    let page = query.pagination()?;
    let status = query.status.as_deref().unwrap_or("all");
    if ![
        "all",
        "active",
        "open",
        "accepted",
        "completed",
        "cancelled",
    ]
    .contains(&status)
    {
        return Err(ApiError::bad("Unknown request status"));
    }
    let search = query.q.as_deref().unwrap_or("").trim();
    if search.chars().count() > 160 {
        return Err(ApiError::bad("Search must be 160 characters or fewer"));
    }
    let search_pattern = format!(
        "%{}%",
        search
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let rows: Vec<Value> = crate::repositories::requests::list_select_request_recipients(
        &s.db,
        (p.id).to_owned(),
        (page.limit()).to_owned(),
        (page.offset()).to_owned(),
        (view).to_owned(),
        (status).to_owned(),
        (search_pattern).to_owned(),
        p.workspace_id,
    )
    .await?;
    Ok(Json(json!(rows)))
}
pub async fn get(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let data: Value = crate::repositories::requests::get_select_request_recipients(
        &s.db,
        (id).to_owned(),
        (p.id).to_owned(),
        p.workspace_id,
    )
    .await?;
    Ok(Json(data))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Respond {
    pub action: String,
}
pub async fn respond(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(b): Json<Respond>,
) -> Result<Json<Value>> {
    if !["accept", "complete", "cancel"].contains(&b.action.as_str()) {
        return Err(ApiError::bad("Choose accept, complete, or cancel"));
    }
    let mut tx = s.db.begin().await?;
    let row = crate::repositories::requests::respond_select_service_requests(
        &tx,
        (id).to_owned(),
        p.workspace_id,
    )
    .await?;
    let recipient: bool = crate::repositories::requests::respond_select_request_recipients(
        &tx,
        (id).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    let sender: Uuid = row.try_get("", "sender_user_id")?;
    let status: String = row.try_get("", "status")?;
    let assigned: Option<Uuid> = row.try_get("", "assigned_to_user_id")?;
    let next = match b.action.as_str() {
        "accept" if recipient && status == "open" => "accepted",
        "complete" if (assigned == Some(p.id) || sender == p.id) && status == "accepted" => {
            "completed"
        }
        "cancel" if sender == p.id && ["open", "accepted"].contains(&status.as_str()) => {
            "cancelled"
        }
        _ => {
            return Err(if !recipient && sender != p.id {
                ApiError::forbidden()
            } else {
                ApiError::conflict("This request has changed, or another teammate has accepted it. Refresh to see its current status.")
            })
        }
    };
    crate::repositories::requests::respond_update_service_requests(
        &tx,
        (id).to_owned(),
        (next).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    crate::repositories::requests::respond_update_request_recipients(
        &tx,
        (id).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    let observers: Vec<Uuid> = crate::repositories::requests::respond_select_request_recipients_2(
        &tx,
        (id).to_owned(),
        (p.id).to_owned(),
        (sender).to_owned(),
    )
    .await?;
    for user in observers {
        super::request_follow_up::notify(
            &mut tx,
            s.push_enabled(),
            user,
            id,
            "request_update",
            &row.try_get::<String>("", "urgency")?,
        )
        .await?;
    }
    super::request_follow_up::activity(&mut tx, id, Some(p.id), next, json!({})).await?;
    request_audit(
        &tx,
        &p,
        "request.responded",
        id,
        json!({"status":status}),
        json!({"status":next}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true,"status":next})))
}
