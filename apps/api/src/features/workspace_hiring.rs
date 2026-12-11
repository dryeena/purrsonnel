//! Interview review and hiring decisions are scoped to the selected workspace.
use super::{
    configuration::{Template, TemplateVersion},
    hiring::{Answers, Apply, Note, PositionPatch, Question, Recommendation, Schedule},
    lifecycle::{InterviewPatch, Owner, PanelMember},
    Page,
};
use crate::{
    auth::WorkspacePrincipal,
    error::{ApiError, Result},
    validation, AppState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

const ORIGINAL: Uuid = Uuid::from_u128(0x00000000_0000_4000_8000_000000000001);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspacePosition {
    title: String,
    department_id: Uuid,
    personnel_level_id: Option<Uuid>,
    position_level_id: Option<Uuid>,
    is_leadership: bool,
    description_markdown: String,
    hiring_owner_user_id: Uuid,
    status: String,
    questions: Option<Value>,
    form_template_version_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceDecision {
    decision: String,
    reason: String,
    idempotency_key: Uuid,
    personnel_level_id: Option<Uuid>,
}
fn sql(query: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, query, values)
}

async fn require_application_access(
    state: &AppState,
    actor: &WorkspacePrincipal,
    department: Uuid,
) -> Result<()> {
    let volunteer: bool = state.db.query_one(sql("SELECT EXISTS(SELECT 1 FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE m.workspace_id=$1 AND m.user_id=$2 AND m.status='active' AND m.volunteer_eligible AND m.personnel_level_id IS NULL AND u.status='active' AND u.myfwa_id IS NOT NULL)",vec![actor.workspace_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::forbidden)?.try_get_by_index(0)?;
    if volunteer {
        Ok(())
    } else {
        actor
            .require(state, "applications.submit", Some(department))
            .await
    }
}

pub async fn templates(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    let rows=state.db.query_all(sql("SELECT to_jsonb(t)||jsonb_build_object('versions',COALESCE((SELECT jsonb_agg(to_jsonb(v) ORDER BY version_number DESC) FROM form_template_versions v WHERE v.template_id=t.id),'[]')) FROM form_templates t WHERE t.workspace_id=$1 AND has_workspace_permission($2,$1,'positions.manage',t.department_id) ORDER BY t.name,t.id",vec![actor.workspace_id.into(),actor.id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn create_template(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Template>,
) -> Result<Json<Value>> {
    actor
        .require(&state, "positions.manage", body.department_id)
        .await?;
    validation::text(&body.name, 160)?;
    let tx = state.db.begin().await?;
    let mut fields:Vec<Value>=tx.query_all(sql("SELECT jsonb_build_object('key',key,'label',label,'type',type,'required',required,'sensitive',sensitive,'max_length',max_length) FROM organization_default_questions WHERE workspace_id=$1 ORDER BY sort_order,id",vec![actor.workspace_id.into()])).await?.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
    fields.extend(
        body.schema
            .as_array()
            .ok_or_else(|| ApiError::bad("Schema must be a question array"))?
            .clone(),
    );
    let schema = json!(fields);
    validation::validate_schema(&schema)?;
    let row=tx.query_one(sql("INSERT INTO form_templates(workspace_id,name,department_id,created_by) VALUES($1,$2,$3,$4) RETURNING id",vec![actor.workspace_id.into(),body.name.into(),body.department_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    tx.execute(sql("INSERT INTO form_template_versions(template_id,version_number,schema_json) VALUES($1,1,$2)",vec![id.into(),schema.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "form_template.created",
        "form_template",
        id,
        json!({"version":1}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn template_version(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<TemplateVersion>,
) -> Result<Json<Value>> {
    validation::validate_schema(&body.schema)?;
    let tx = state.db.begin().await?;
    let row = tx
        .query_one(sql(
            "SELECT department_id FROM form_templates WHERE id=$1 AND workspace_id=$2 FOR UPDATE",
            vec![id.into(), actor.workspace_id.into()],
        ))
        .await?
        .ok_or_else(ApiError::missing)?;
    actor
        .require(&state, "positions.manage", row.try_get_by_index(0)?)
        .await?;
    let row=tx.query_one(sql("INSERT INTO form_template_versions(template_id,version_number,schema_json) SELECT $1,COALESCE(max(version_number),0)+1,$2 FROM form_template_versions WHERE template_id=$1 RETURNING id",vec![id.into(),body.schema.into()])).await?.ok_or_else(ApiError::missing)?;
    let version: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "form_template.versioned",
        "form_template",
        id,
        json!({"version_id":version}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":version})))
}

pub async fn positions(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Query(page): Query<Page>,
) -> Result<Json<Value>> {
    let rows=state.db.query_all(sql("SELECT to_jsonb(pos)||jsonb_build_object('department',d.name,'level',COALESCE(pl.label,l.label),'questions',f.schema_json,'owner_name',u.display_name,'application_count',CASE WHEN has_workspace_permission($1,$2,'applications.review',pos.department_id) THEN (SELECT count(*) FROM applications a WHERE a.position_posting_id=pos.id) ELSE NULL END) FROM position_postings pos JOIN departments d ON d.id=pos.department_id LEFT JOIN position_levels l ON l.id=pos.position_level_id LEFT JOIN personnel_levels pl ON pl.id=pos.personnel_level_id JOIN form_template_versions f ON f.id=pos.form_template_version_id JOIN users u ON u.id=pos.hiring_owner_user_id WHERE pos.workspace_id=$2 AND (pos.status='open' OR has_workspace_permission($1,$2,'positions.manage',pos.department_id)) ORDER BY pos.created_at DESC LIMIT $3 OFFSET $4",vec![actor.id.into(),actor.workspace_id.into(),page.limit().into(),page.offset().into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn questions(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    if actor.require(&state, "positions.manage", None).await.is_err() {
        actor.require(&state, "settings.manage", None).await?;
    }
    let rows=state.db.query_all(sql("SELECT to_jsonb(q) FROM organization_default_questions q WHERE workspace_id=$1 ORDER BY sort_order,id",vec![actor.workspace_id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn create_question(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Question>,
) -> Result<Json<Value>> {
    actor.require(&state, "settings.manage", None).await?;
    validation::validate_schema(&json!([{"key":body.key,"label":body.label,"type":body.r#type}]))?;
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("INSERT INTO organization_default_questions(workspace_id,key,label,type,required,sensitive) VALUES($1,$2,$3,$4,$5,$6) RETURNING id",vec![actor.workspace_id.into(),body.key.clone().into(),body.label.into(),body.r#type.into(),body.required.into(),body.sensitive.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "default_question.created",
        "question",
        id,
        json!({"key":body.key}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn update_question(
    State(state): State<AppState>, actor: WorkspacePrincipal, Path(id): Path<Uuid>, Json(body): Json<Question>,
) -> Result<Json<Value>> {
    actor.require(&state,"settings.manage",None).await?;
    validation::validate_schema(&json!([{"key":body.key,"label":body.label,"type":body.r#type}]))?;
    let tx=state.db.begin().await?;
    let result=tx.execute(sql("UPDATE organization_default_questions SET key=$3,label=$4,type=$5,required=$6,sensitive=$7 WHERE id=$1 AND workspace_id=$2",vec![id.into(),actor.workspace_id.into(),body.key.clone().into(),body.label.into(),body.r#type.into(),body.required.into(),body.sensitive.into()])).await?;
    if result.rows_affected()==0 { return Err(ApiError::missing()); }
    super::audit_workspace(&tx,&actor,"default_question.updated","question",id,json!({"key":body.key})).await?;
    tx.commit().await?; Ok(Json(json!({"ok":true})))
}

pub async fn create_position(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<WorkspacePosition>,
) -> Result<Json<Value>> {
    actor
        .require(&state, "positions.manage", Some(body.department_id))
        .await?;
    validation::text(&body.title, 160)?;
    validation::text(&body.description_markdown, 20000)?;
    if !["draft", "open"].contains(&body.status.as_str()) {
        return Err(ApiError::bad("Start as a draft or open posting"));
    }
    let tx = state.db.begin().await?;
    let owner_ok: bool = tx
        .query_one(sql(
            "SELECT has_workspace_permission($1,$2,'interviews.finalize',$3)",
            vec![
                body.hiring_owner_user_id.into(),
                actor.workspace_id.into(),
                body.department_id.into(),
            ],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    if !owner_ok {
        return Err(ApiError::bad(
            "Hiring owner needs finalization permission in this department",
        ));
    }
    if body.position_level_id.is_some() == body.personnel_level_id.is_some() {
        return Err(ApiError::bad("Choose a personnel level"));
    }
    let level: Option<Uuid> = if let Some(id) = body.personnel_level_id {
        crate::auth::require_assignable_level(&tx, actor.id, actor.workspace_id, id).await?;
        let row = tx
            .query_one(sql(
                "SELECT id FROM personnel_levels WHERE id=$1 AND workspace_id=$2 AND active",
                vec![id.into(), actor.workspace_id.into()],
            ))
            .await?
            .ok_or_else(|| ApiError::bad("Choose an active personnel level in this workspace"))?;
        Some(row.try_get_by_index(0)?)
    } else {
        let row=tx.query_one(sql("SELECT personnel_level_id FROM position_levels WHERE id=$1 AND workspace_id=$2 AND active",vec![body.position_level_id.into(),actor.workspace_id.into()])).await?.ok_or_else(||ApiError::bad("Choose a personnel level in this workspace"))?;
        row.try_get_by_index(0)?
    };
    let mut questions: Vec<Value> = if let Some(version) = body.form_template_version_id {
        let row=tx.query_one(sql("SELECT v.schema_json FROM form_template_versions v JOIN form_templates t ON t.id=v.template_id WHERE v.id=$1 AND t.workspace_id=$2 AND t.active AND (t.department_id IS NULL OR t.department_id=$3)",vec![version.into(),actor.workspace_id.into(),body.department_id.into()])).await?.ok_or_else(||ApiError::bad("Choose an available form template in this workspace"))?;
        let schema: Value = row.try_get_by_index(0)?;
        schema
            .as_array()
            .ok_or_else(|| ApiError::bad("Invalid template version"))?
            .clone()
    } else {
        tx.query_all(sql("SELECT jsonb_build_object('key',key,'label',label,'type',type,'required',required,'sensitive',sensitive,'max_length',max_length) FROM organization_default_questions WHERE workspace_id=$1 ORDER BY sort_order,id",vec![actor.workspace_id.into()])).await?.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<Vec<Value>,_>>()?
    };
    if let Some(custom) = body.questions {
        questions.extend(
            custom
                .as_array()
                .ok_or_else(|| ApiError::bad("Questions must be an array"))?
                .clone(),
        );
    }
    let schema = json!(questions);
    validation::validate_schema(&schema)?;
    let row=tx.query_one(sql("INSERT INTO form_templates(workspace_id,name,department_id,created_by) VALUES($1,$2,$3,$4) RETURNING id",vec![actor.workspace_id.into(),body.title.clone().into(),body.department_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    let template: Uuid = row.try_get_by_index(0)?;
    let row=tx.query_one(sql("INSERT INTO form_template_versions(template_id,version_number,schema_json) VALUES($1,1,$2) RETURNING id",vec![template.into(),schema.into()])).await?.ok_or_else(ApiError::missing)?;
    let version: Uuid = row.try_get_by_index(0)?;
    let row=tx.query_one(sql("INSERT INTO position_postings(workspace_id,title,department_id,position_level_id,is_leadership,description_markdown,hiring_owner_user_id,status,created_by_user_id,form_template_version_id,opened_at,personnel_level_id) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,CASE WHEN $8='open' THEN now() ELSE NULL END,$11) RETURNING id",vec![actor.workspace_id.into(),body.title.clone().into(),body.department_id.into(),body.position_level_id.into(),body.is_leadership.into(),body.description_markdown.into(),body.hiring_owner_user_id.into(),body.status.into(),actor.id.into(),version.into(),level.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "position.created",
        "position",
        id,
        json!({"title":body.title}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn update_position(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<PositionPatch>,
) -> Result<Json<Value>> {
    if !["open", "closed", "archived", "draft"].contains(&body.status.as_str()) {
        return Err(ApiError::bad("Invalid posting status"));
    }
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT department_id FROM position_postings WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    actor
        .require(&state, "positions.manage", Some(row.try_get_by_index(0)?))
        .await?;
    tx.execute(sql(
        "UPDATE position_postings SET status=$3,updated_at=now() WHERE id=$1 AND workspace_id=$2",
        vec![
            id.into(),
            actor.workspace_id.into(),
            body.status.clone().into(),
        ],
    ))
    .await?;
    super::audit_workspace(
        &tx,
        &actor,
        "position.status_changed",
        "position",
        id,
        json!({"status":body.status}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn owner(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Owner>,
) -> Result<Json<Value>> {
    validation::text(&body.reason, 1000)?;
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT department_id,hiring_owner_user_id FROM position_postings WHERE id=$1 AND workspace_id=$2 FOR UPDATE",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let department: Uuid = row.try_get("", "department_id")?;
    actor
        .require(&state, "positions.manage", Some(department))
        .await?;
    let permitted: bool = tx
        .query_one(sql(
            "SELECT has_workspace_permission($1,$2,'interviews.finalize',$3)",
            vec![
                body.hiring_owner_user_id.into(),
                actor.workspace_id.into(),
                department.into(),
            ],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    if !permitted {
        return Err(ApiError::bad(
            "New owner needs finalization permission in this workspace",
        ));
    }
    tx.execute(sql("UPDATE position_postings SET hiring_owner_user_id=$3,updated_at=now() WHERE id=$1 AND workspace_id=$2",vec![id.into(),actor.workspace_id.into(),body.hiring_owner_user_id.into()])).await?;
    super::audit_workspace(&tx,&actor,"position.owner_reassigned","position",id,json!({"previous_owner":row.try_get::<Uuid>("","hiring_owner_user_id")?,"hiring_owner_user_id":body.hiring_owner_user_id,"reason":body.reason})).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn update_interview(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<InterviewPatch>,
) -> Result<Json<Value>> {
    validation::text(&body.location_label, 200)?;
    if !["scheduled", "completed", "cancelled"].contains(&body.status.as_str())
        || body.scheduled_end_at <= body.scheduled_start_at
        || (body.scheduled_end_at - body.scheduled_start_at).num_seconds() > 8 * 3600
        || body
            .location_url
            .as_ref()
            .is_some_and(|url| !url.starts_with("https://") || url.len() > 2000)
    {
        return Err(ApiError::bad("Invalid interview details"));
    }
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT p.department_id FROM interviews i JOIN applications a ON a.id=i.application_id JOIN position_postings p ON p.id=a.position_posting_id WHERE i.id=$1 AND p.workspace_id=$2 FOR UPDATE OF i",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    actor
        .require(&state, "interviews.manage", Some(row.try_get_by_index(0)?))
        .await?;
    let timezone: bool = tx
        .query_one(sql(
            "SELECT EXISTS(SELECT 1 FROM pg_timezone_names WHERE name=$1)",
            vec![body.timezone.clone().into()],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    if !timezone {
        return Err(ApiError::bad("Invalid timezone"));
    }
    tx.execute(sql("UPDATE interviews SET scheduled_start_at=$2,scheduled_end_at=$3,timezone=$4,location_label=$5,location_url=$6,status=$7,updated_at=now() WHERE id=$1",vec![id.into(),body.scheduled_start_at.into(),body.scheduled_end_at.into(),body.timezone.into(),body.location_label.into(),body.location_url.into(),body.status.clone().into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "interview.updated",
        "interview",
        id,
        json!({"status":body.status}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn add_interviewer(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<PanelMember>,
) -> Result<Json<Value>> {
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT p.department_id FROM interviews i JOIN applications a ON a.id=i.application_id JOIN position_postings p ON p.id=a.position_posting_id WHERE i.id=$1 AND p.workspace_id=$2 FOR UPDATE OF i",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let department: Uuid = row.try_get_by_index(0)?;
    actor
        .require(&state, "interviews.manage", Some(department))
        .await?;
    let allowed: bool = tx
        .query_one(sql(
            "SELECT has_workspace_permission($1,$2,'interviews.decide',$3)",
            vec![
                body.interviewer_user_id.into(),
                actor.workspace_id.into(),
                department.into(),
            ],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    if !allowed {
        return Err(ApiError::bad(
            "Interviewer needs decision permission in this workspace",
        ));
    }
    let row=tx.query_one(sql("SELECT count(*) AS total,EXISTS(SELECT 1 FROM interview_participants WHERE interview_id=$1 AND interviewer_user_id=$2) AS existing FROM interview_participants WHERE interview_id=$1",vec![id.into(),body.interviewer_user_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if row.try_get::<i64>("", "total")? >= 12 && !row.try_get::<bool>("", "existing")? {
        return Err(ApiError::bad(
            "An interview can have at most 12 panel members",
        ));
    }
    tx.execute(sql("INSERT INTO interview_participants(interview_id,interviewer_user_id,assigned_by_user_id) VALUES($1,$2,$3) ON CONFLICT DO NOTHING",vec![id.into(),body.interviewer_user_id.into(),actor.id.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "interview.panel_assigned",
        "interview",
        id,
        json!({"interviewer_user_id":body.interviewer_user_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn position(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let row=state.db.query_one(sql("SELECT p.department_id,p.status,to_jsonb(p)||jsonb_build_object('department',d.name,'level',COALESCE(pl.label,l.label),'questions',f.schema_json) AS data FROM position_postings p JOIN departments d ON d.id=p.department_id LEFT JOIN position_levels l ON l.id=p.position_level_id LEFT JOIN personnel_levels pl ON pl.id=p.personnel_level_id JOIN form_template_versions f ON f.id=p.form_template_version_id WHERE p.id=$1 AND p.workspace_id=$2",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if row.try_get::<String>("", "status")? != "open" {
        actor
            .require(
                &state,
                "positions.manage",
                Some(row.try_get("", "department_id")?),
            )
            .await?;
    }
    Ok(Json(row.try_get("", "data")?))
}

pub async fn apply(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Apply>,
) -> Result<Json<Value>> {
    if !body.answers_json.is_object() || body.answers_json.to_string().len() > 100000 {
        return Err(ApiError::bad("Invalid draft answers"));
    }
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT department_id FROM position_postings WHERE id=$1 AND workspace_id=$2 AND status='open' AND (closes_at IS NULL OR closes_at>now()) FOR SHARE",vec![body.position_posting_id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let department: Uuid = row.try_get_by_index(0)?;
    require_application_access(&state, &actor, department).await?;
    let row=tx.query_one(sql("INSERT INTO applications(position_posting_id,applicant_user_id,answers_json) VALUES($1,$2,$3) RETURNING id",vec![body.position_posting_id.into(),actor.id.into(),body.answers_json.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "application.drafted",
        "application",
        id,
        json!({"position_id":body.position_posting_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

pub async fn edit_application(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Answers>,
) -> Result<Json<Value>> {
    if !body.answers_json.is_object() || body.answers_json.to_string().len() > 100000 {
        return Err(ApiError::bad("Invalid draft answers"));
    }
    let result=state.db.execute(sql("UPDATE applications a SET answers_json=$4,updated_at=now() FROM position_postings p WHERE a.id=$1 AND a.position_posting_id=p.id AND p.workspace_id=$2 AND a.applicant_user_id=$3 AND a.status='draft'",vec![id.into(),actor.workspace_id.into(),actor.id.into(),body.answers_json.into()])).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::conflict(
            "Only your own draft in this workspace can be edited",
        ));
    }
    Ok(Json(json!({"ok":true})))
}

pub async fn submit_application(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT a.applicant_user_id,a.status,a.answers_json,f.schema_json,p.status AS posting_status,p.closes_at,p.department_id FROM applications a JOIN position_postings p ON p.id=a.position_posting_id JOIN form_template_versions f ON f.id=p.form_template_version_id WHERE a.id=$1 AND p.workspace_id=$2 FOR UPDATE OF a FOR SHARE OF p",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    if row.try_get::<Uuid>("", "applicant_user_id")? != actor.id {
        return Err(ApiError::forbidden());
    }
    require_application_access(&state, &actor, row.try_get("", "department_id")?).await?;
    if row.try_get::<String>("", "status")? != "draft"
        || row.try_get::<String>("", "posting_status")? != "open"
        || row
            .try_get::<Option<chrono::DateTime<chrono::Utc>>>("", "closes_at")?
            .is_some_and(|date| date < chrono::Utc::now())
    {
        return Err(ApiError::conflict(
            "Application must be a draft for an open posting",
        ));
    }
    validation::validate_answers(
        &row.try_get("", "schema_json")?,
        &row.try_get("", "answers_json")?,
    )?;
    tx.execute(sql("UPDATE applications SET status='submitted',submitted_at=now(),updated_at=now(),submitted_myfwa_id=(SELECT myfwa_id FROM users WHERE id=$2) WHERE id=$1",vec![id.into(),actor.id.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "application.submitted",
        "application",
        id,
        json!({"status":"submitted"}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn schedule(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Schedule>,
) -> Result<Json<Value>> {
    validation::text(&body.location_label, 200)?;
    if body.scheduled_end_at <= body.scheduled_start_at
        || (body.scheduled_end_at - body.scheduled_start_at).num_seconds() > 8 * 3600
    {
        return Err(ApiError::bad("Invalid interview duration"));
    }
    if body
        .location_url
        .as_ref()
        .is_some_and(|url| !url.starts_with("https://") || url.len() > 2000)
    {
        return Err(ApiError::bad("Meeting URLs must use HTTPS"));
    }
    let unique: std::collections::HashSet<_> = body.panel.iter().copied().collect();
    if body.panel.is_empty() || body.panel.len() > 12 || unique.len() != body.panel.len() {
        return Err(ApiError::bad("Choose 1–12 distinct interviewers"));
    }
    let tx = state.db.begin().await?;
    let timezone: bool = tx
        .query_one(sql(
            "SELECT EXISTS(SELECT 1 FROM pg_timezone_names WHERE name=$1)",
            vec![body.timezone.clone().into()],
        ))
        .await?
        .ok_or_else(ApiError::missing)?
        .try_get_by_index(0)?;
    if !timezone {
        return Err(ApiError::bad("Use an IANA timezone"));
    }
    let row=tx.query_one(sql("SELECT a.status,p.department_id FROM applications a JOIN position_postings p ON p.id=a.position_posting_id WHERE a.id=$1 AND p.workspace_id=$2 FOR UPDATE OF a FOR SHARE OF p",vec![body.application_id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let department: Uuid = row.try_get("", "department_id")?;
    actor
        .require(&state, "interviews.manage", Some(department))
        .await?;
    super::hiring_approvals::require_advance_approval(&tx, &actor, true).await?;
    if !["submitted", "screening", "interviewing"]
        .contains(&row.try_get::<String>("", "status")?.as_str())
    {
        return Err(ApiError::conflict(
            "Application is no longer available to schedule",
        ));
    }
    for member in &body.panel {
        let allowed: bool = tx
            .query_one(sql(
                "SELECT has_workspace_permission($1,$2,'interviews.decide',$3)",
                vec![
                    (*member).into(),
                    actor.workspace_id.into(),
                    department.into(),
                ],
            ))
            .await?
            .ok_or_else(ApiError::missing)?
            .try_get_by_index(0)?;
        if !allowed {
            return Err(ApiError::bad(
                "Each panel member needs interview decision permission in this workspace",
            ));
        }
    }
    let row=tx.query_one(sql("INSERT INTO interviews(application_id,scheduled_start_at,scheduled_end_at,timezone,location_label,location_url,created_by) VALUES($1,$2,$3,$4,$5,$6,$7) RETURNING id",vec![body.application_id.into(),body.scheduled_start_at.into(),body.scheduled_end_at.into(),body.timezone.into(),body.location_label.into(),body.location_url.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    let id: Uuid = row.try_get_by_index(0)?;
    for member in body.panel {
        tx.execute(sql("INSERT INTO interview_participants(interview_id,interviewer_user_id,assigned_by_user_id) VALUES($1,$2,$3)",vec![id.into(),member.into(),actor.id.into()])).await?;
    }
    tx.execute(sql(
        "UPDATE applications SET status='interviewing',updated_at=now() WHERE id=$1",
        vec![body.application_id.into()],
    ))
    .await?;
    super::audit_workspace(
        &tx,
        &actor,
        "interview.scheduled",
        "interview",
        id,
        json!({"application_id":body.application_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id})))
}

#[derive(Deserialize)]
pub struct ApplicationQuery {page:Option<i64>,page_size:Option<i64>,sort:Option<String>,order:Option<String>,status:Option<String>,in_progress:Option<bool>}
pub async fn applications(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Query(query): Query<ApplicationQuery>,
) -> Result<Json<Value>> {
    let column=match query.sort.as_deref().unwrap_or("created_at") {"created_at"=>"a.created_at","applicant_name"=>"u.display_name","position"=>"p.title","department"=>"d.name","status"=>"a.status","submitted_at"=>"a.submitted_at",_=>return Err(ApiError::bad("Invalid application sort column"))};
    let direction=match query.order.as_deref().unwrap_or("desc") {"asc"=>"ASC","desc"=>"DESC",_=>return Err(ApiError::bad("Invalid sort order"))};
    if query.status.as_deref().is_some_and(|s|!["draft","submitted","screening","interviewing","offered","approved","rejected","withdrawn"].contains(&s)){return Err(ApiError::bad("Invalid application status"));}
    let page=Page{page:query.page,page_size:query.page_size};
    let statement=format!("SELECT (to_jsonb(a)-'answers_json')||jsonb_build_object('applicant_name',u.display_name,'position',p.title,'department',d.name,'department_id',d.id,'hiring_owner_user_id',p.hiring_owner_user_id,'applicant_level',CASE WHEN m.volunteer_eligible AND m.personnel_level_id IS NULL THEN 'Volunteer' ELSE pl.label END,'applicant_role',CASE WHEN m.role='hr' THEN 'HR' WHEN EXISTS(SELECT 1 FROM divisions dv WHERE dv.workspace_id=p.workspace_id AND dv.lead_user_id=u.id AND dv.active) THEN 'Division head' WHEN EXISTS(SELECT 1 FROM departments ld WHERE ld.workspace_id=p.workspace_id AND ld.lead_user_id=u.id AND ld.active) THEN 'Department lead' ELSE NULL END,'applicant_department',current_department.name) FROM applications a JOIN users u ON u.id=a.applicant_user_id JOIN position_postings p ON p.id=a.position_posting_id JOIN departments d ON d.id=p.department_id LEFT JOIN workspace_memberships m ON m.workspace_id=p.workspace_id AND m.user_id=u.id LEFT JOIN personnel_levels pl ON pl.id=m.personnel_level_id AND pl.workspace_id=p.workspace_id LEFT JOIN departments current_department ON current_department.id=m.primary_department_id AND current_department.workspace_id=p.workspace_id WHERE p.workspace_id=$2 AND (a.applicant_user_id=$1 OR (p.hiring_owner_user_id=$1 AND has_workspace_permission($1,$2,'interviews.finalize',p.department_id)) OR has_workspace_permission($1,$2,'applications.review',p.department_id)) AND ($5::text IS NULL OR a.status=$5) AND (NOT $6 OR a.status IN ('submitted','screening','interviewing')) ORDER BY {column} {direction} NULLS LAST,a.id ASC LIMIT $3 OFFSET $4");
    let rows=state.db.query_all(sql(&statement,vec![actor.id.into(),actor.workspace_id.into(),page.limit().into(),page.offset().into(),query.status.into(),query.in_progress.unwrap_or(false).into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

#[derive(Deserialize)]
pub struct InterviewFilter {
    page: Option<i64>,
    page_size: Option<i64>,
    application_id: Option<Uuid>,
}

pub async fn interviews(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Query(filter): Query<InterviewFilter>,
) -> Result<Json<Value>> {
    let page = Page {
        page: filter.page,
        page_size: filter.page_size,
    };
    let rows=state.db.query_all(sql("SELECT to_jsonb(i)||jsonb_build_object('applicant_name',u.display_name,'applicant_user_id',a.applicant_user_id,'position',p.title,'department_id',p.department_id,'hiring_owner_user_id',p.hiring_owner_user_id,'application_status',a.status,'panel',COALESCE((SELECT jsonb_agg(jsonb_build_object('user_id',ip.interviewer_user_id,'display_name',pu.display_name,'response',ip.response)) FROM interview_participants ip JOIN users pu ON pu.id=ip.interviewer_user_id WHERE ip.interview_id=i.id),'[]')) FROM interviews i JOIN applications a ON a.id=i.application_id JOIN users u ON u.id=a.applicant_user_id JOIN position_postings p ON p.id=a.position_posting_id WHERE p.workspace_id=$2 AND ($5::uuid IS NULL OR i.application_id=$5) AND (a.applicant_user_id=$1 OR (p.hiring_owner_user_id=$1 AND has_workspace_permission($1,$2,'interviews.finalize',p.department_id)) OR has_workspace_permission($1,$2,'interviews.manage',p.department_id) OR EXISTS(SELECT 1 FROM interview_participants ip WHERE ip.interview_id=i.id AND ip.interviewer_user_id=$1)) ORDER BY i.scheduled_start_at LIMIT $3 OFFSET $4",vec![actor.id.into(),actor.workspace_id.into(),page.limit().into(),page.offset().into(),filter.application_id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn recommend(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Recommendation>,
) -> Result<Json<Value>> {
    validation::decision(&body.decision, &body.note)?;
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT p.department_id FROM interviews i JOIN applications a ON a.id=i.application_id JOIN position_postings p ON p.id=a.position_posting_id WHERE i.id=$1 AND p.workspace_id=$2",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let department: Uuid = row.try_get_by_index(0)?;
    actor
        .require(&state, "interviews.decide", Some(department))
        .await?;
    let result=tx.execute(sql("UPDATE interview_participants ip SET response=$3,response_at=now(),recommendation_notes=$4 FROM interviews i,applications a,position_postings p WHERE ip.interview_id=$1 AND ip.interviewer_user_id=$2 AND i.id=ip.interview_id AND a.id=i.application_id AND p.id=a.position_posting_id AND p.workspace_id=$5 AND a.status='interviewing' AND i.status IN ('scheduled','completed')",vec![id.into(),actor.id.into(),body.decision.clone().into(),body.note.into(),actor.workspace_id.into()])).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::forbidden());
    }
    super::audit_workspace(
        &tx,
        &actor,
        "interview.recommended",
        "interview",
        id,
        json!({"decision":body.decision}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn application(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let row=state.db.query_one(sql("SELECT a.applicant_user_id,p.department_id,p.hiring_owner_user_id,f.schema_json,to_jsonb(a)||jsonb_build_object('position',p.title,'questions',f.schema_json) AS data,has_workspace_permission($3,$2,'applications.review',p.department_id) AS reviewer,has_workspace_permission($3,$2,'interviews.finalize',p.department_id) AS finalizer,has_workspace_permission($3,$2,'people.read_sensitive',p.department_id) AS sensitive FROM applications a JOIN position_postings p ON p.id=a.position_posting_id JOIN form_template_versions f ON f.id=p.form_template_version_id WHERE a.id=$1 AND p.workspace_id=$2",vec![id.into(),actor.workspace_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    let own = row.try_get::<Uuid>("", "applicant_user_id")? == actor.id;
    let owner = row.try_get::<Uuid>("", "hiring_owner_user_id")? == actor.id
        && row.try_get::<bool>("", "finalizer")?;
    if !own && !owner && !row.try_get::<bool>("", "reviewer")? {
        return Err(ApiError::forbidden());
    }
    let mut data: Value = row.try_get("", "data")?;
    if !own && !row.try_get::<bool>("", "sensitive")? {
        let schema: Value = row.try_get("", "schema_json")?;
        for field in schema.as_array().into_iter().flatten() {
            if field["sensitive"] == true {
                if let Some(answers) = data["answers_json"].as_object_mut() {
                    answers.remove(field["key"].as_str().unwrap_or(""));
                }
            }
        }
    }
    Ok(Json(data))
}

pub async fn interview(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let row=state.db.query_one(sql("SELECT a.applicant_user_id,p.department_id,p.hiring_owner_user_id,EXISTS(SELECT 1 FROM interview_participants ip WHERE ip.interview_id=i.id AND ip.interviewer_user_id=$3) AS panel_member,to_jsonb(i)||jsonb_build_object('applicant_name',u.display_name,'position',p.title,'panel',COALESCE((SELECT jsonb_agg(jsonb_build_object('user_id',ip.interviewer_user_id,'response',ip.response)) FROM interview_participants ip WHERE ip.interview_id=i.id),'[]')) AS data FROM interviews i JOIN applications a ON a.id=i.application_id JOIN users u ON u.id=a.applicant_user_id JOIN position_postings p ON p.id=a.position_posting_id WHERE i.id=$1 AND p.workspace_id=$2",vec![id.into(),actor.workspace_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    let owner = row.try_get::<Uuid>("", "hiring_owner_user_id")? == actor.id;
    if row.try_get::<Uuid>("", "applicant_user_id")? != actor.id
        && !row.try_get::<bool>("", "panel_member")?
    {
        if owner {
            actor
                .require(
                    &state,
                    "interviews.finalize",
                    Some(row.try_get("", "department_id")?),
                )
                .await?;
        } else {
            actor
                .require(
                    &state,
                    "interviews.manage",
                    Some(row.try_get("", "department_id")?),
                )
                .await?;
        }
    }
    Ok(Json(row.try_get("", "data")?))
}

pub async fn notes(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    // Confirm the interview is visible before filtering note-level visibility.
    let _ = interview(State(state.clone()), actor.clone(), Path(id)).await?;
    let rows=state.db.query_all(sql("SELECT to_jsonb(n)||jsonb_build_object('author_name',u.display_name) FROM interview_notes n JOIN users u ON u.id=n.author_user_id JOIN interviews i ON i.id=n.interview_id JOIN applications a ON a.id=i.application_id JOIN position_postings p ON p.id=a.position_posting_id WHERE n.interview_id=$1 AND p.workspace_id=$2 AND (n.author_user_id=$3 OR (n.visibility='interview_panel' AND EXISTS(SELECT 1 FROM interview_participants ip WHERE ip.interview_id=i.id AND ip.interviewer_user_id=$3)) OR (n.visibility='hr' AND has_workspace_permission($3,$2,'people.read_sensitive',p.department_id))) ORDER BY n.created_at",vec![id.into(),actor.workspace_id.into(),actor.id.into()])).await?;
    let values: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(values)))
}

pub async fn add_note(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Note>,
) -> Result<Json<Value>> {
    validation::text(&body.body, 10000)?;
    if !["author_only", "interview_panel", "hr"].contains(&body.visibility.as_str()) {
        return Err(ApiError::bad("Invalid note visibility"));
    }
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT p.department_id,EXISTS(SELECT 1 FROM interview_participants ip WHERE ip.interview_id=i.id AND ip.interviewer_user_id=$3) AS panel FROM interviews i JOIN applications a ON a.id=i.application_id JOIN position_postings p ON p.id=a.position_posting_id WHERE i.id=$1 AND p.workspace_id=$2",vec![id.into(),actor.workspace_id.into(),actor.id.into()])).await?.ok_or_else(ApiError::missing)?;
    if !row.try_get::<bool>("", "panel")? {
        actor
            .require(
                &state,
                "interviews.manage",
                Some(row.try_get("", "department_id")?),
            )
            .await?;
    }
    let row=tx.query_one(sql("INSERT INTO interview_notes(interview_id,author_user_id,body,visibility) VALUES($1,$2,$3,$4) RETURNING id",vec![id.into(),actor.id.into(),body.body.into(),body.visibility.clone().into()])).await?.ok_or_else(ApiError::missing)?;
    let note: Uuid = row.try_get_by_index(0)?;
    super::audit_workspace(
        &tx,
        &actor,
        "interview.note_added",
        "interview",
        id,
        json!({"note_id":note,"visibility":body.visibility}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":note})))
}

pub async fn finalize(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<WorkspaceDecision>,
) -> Result<Json<Value>> {
    validation::decision(&body.decision, &body.reason)?;
    validation::text(&body.reason, 2000)?;
    let tx = state.db.begin().await?;
    let row=tx.query_one(sql("SELECT a.status,a.applicant_user_id,p.department_id,p.hiring_owner_user_id,COALESCE(p.personnel_level_id,l.personnel_level_id) AS personnel_level_id FROM applications a JOIN position_postings p ON p.id=a.position_posting_id LEFT JOIN position_levels l ON l.id=p.position_level_id WHERE a.id=$1 AND p.workspace_id=$2 FOR UPDATE OF a FOR SHARE OF p",vec![id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?;
    let department: Uuid = row.try_get("", "department_id")?;
    actor
        .require(&state, "interviews.finalize", Some(department))
        .await?;
    if row.try_get::<Uuid>("", "hiring_owner_user_id")? != actor.id {
        actor
            .require(&state, "workspace.roles.manage", None)
            .await?;
    }
    if let Some(previous)=tx.query_one(sql("SELECT application_id,decided_by_user_id,decision,reason FROM application_final_decisions WHERE idempotency_key=$1",vec![body.idempotency_key.into()])).await? {
        if previous.try_get::<Uuid>("","application_id")?==id && previous.try_get::<Uuid>("","decided_by_user_id")?==actor.id && previous.try_get::<String>("","decision")?==body.decision && previous.try_get::<String>("","reason")?==body.reason {
            return Ok(Json(json!({"ok":true,"status":if body.decision=="approve"{"approved"}else{"rejected"},"replayed":true})));
        }
        return Err(ApiError::conflict("Idempotency key was already used"));
    }
    if !["submitted", "screening", "interviewing", "offered"]
        .contains(&row.try_get::<String>("", "status")?.as_str())
    {
        return Err(ApiError::conflict("This application cannot be finalized"));
    }
    let person: Uuid = row.try_get("", "applicant_user_id")?;
    let membership=tx.query_one(sql("SELECT user_id FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2 FOR UPDATE",vec![actor.workspace_id.into(),person.into()])).await?;
    if membership.is_none() {
        return Err(ApiError::bad("The applicant must belong to this workspace"));
    }
    if body.decision == "approve" {
        super::hiring_approvals::require_advance_approval(&tx, &actor, false).await?;
        let level: Uuid = body
            .personnel_level_id
            .or(row.try_get::<Option<Uuid>>("", "personnel_level_id")?)
            .ok_or_else(|| {
                ApiError::bad("Choose a personnel level before approving this application")
            })?;
        let valid: bool = tx.query_one(sql("SELECT EXISTS(SELECT 1 FROM personnel_levels WHERE id=$1 AND workspace_id=$2 AND active)",vec![level.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
        crate::auth::require_assignable_level(&tx, actor.id, actor.workspace_id, level).await?;
        if !valid {
            return Err(ApiError::bad(
                "Choose an active personnel level in this workspace",
            ));
        }
        tx.execute(sql("UPDATE workspace_memberships m SET personnel_level_id=CASE WHEN COALESCE((SELECT rank FROM personnel_levels WHERE id=m.personnel_level_id),0)>(SELECT rank FROM personnel_levels WHERE id=$3 AND workspace_id=$1) THEN m.personnel_level_id ELSE $3 END,volunteer_eligible=false WHERE m.workspace_id=$1 AND m.user_id=$2",vec![actor.workspace_id.into(),person.into(),level.into()])).await?;
        if actor.workspace_id == ORIGINAL {
            // Legacy FWA screens still read these employment columns from users.
            // Keep them in sync without changing the shared identity's status.
            tx.execute(sql("UPDATE users u SET personnel_level_id=m.personnel_level_id,volunteer_eligible=false,updated_at=now() FROM workspace_memberships m WHERE m.workspace_id=$1 AND m.user_id=$2 AND u.id=m.user_id",vec![actor.workspace_id.into(),person.into()])).await?;
        }
        tx.execute(sql("INSERT INTO user_departments(workspace_id,user_id,department_id) VALUES($1,$2,$3) ON CONFLICT(user_id,department_id) WHERE ended_at IS NULL DO NOTHING",vec![actor.workspace_id.into(),person.into(),department.into()])).await?;
    }
    tx.execute(sql("INSERT INTO application_final_decisions(application_id,decision,decided_by_user_id,reason,idempotency_key) VALUES($1,$2,$3,$4,$5)",vec![id.into(),body.decision.clone().into(),actor.id.into(),body.reason.into(),body.idempotency_key.into()])).await?;
    let status = if body.decision == "approve" {
        "approved"
    } else {
        "rejected"
    };
    tx.execute(sql("UPDATE applications SET status=$2,decision_actor_id=$3,decided_at=now(),updated_at=now() WHERE id=$1",vec![id.into(),status.into(),actor.id.into()])).await?;
    super::audit_workspace(
        &tx,
        &actor,
        "application.finalized",
        "application",
        id,
        json!({"decision":body.decision,"applicant_user_id":person,"department_id":department}),
    )
    .await?;
    tx.execute(sql("INSERT INTO notifications(workspace_id,recipient_user_id,type,payload_json) VALUES($1,$2,'application_decision',$3)",vec![actor.workspace_id.into(),person.into(),json!({"application_id":id,"status":status}).into()])).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true,"status":status,"user_id":person})))
}
