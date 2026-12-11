use axum::{
    extract::{Path, Query, State},
    Json,
};
use sea_orm::{
    ConnectionTrait, DatabaseTransaction, DbBackend, Statement, TransactionTrait, Value as DbValue,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    auth::{hash, WorkspacePrincipal},
    error::{ApiError, Result},
    validation, AppState,
};

fn statement(sql: &str, values: Vec<DbValue>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}

async fn audit(
    tx: &DatabaseTransaction,
    actor: &WorkspacePrincipal,
    action: &str,
    kind: &str,
    id: Uuid,
    detail: Value,
) -> Result<()> {
    tx.execute(statement(
        "INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,after_json) VALUES($1,$2,$3,$4,$5,$6)",
        vec![actor.workspace_id.into(), actor.id.into(), action.to_owned().into(), kind.to_owned().into(), id.into(), detail.into()],
    )).await?;
    Ok(())
}

pub async fn applicable(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
) -> Result<Json<Value>> {
    let rows = state.db.query_all(statement(
        r#"SELECT jsonb_build_object('id',t.id,'title',t.title,'audience',t.audience,
           'version_id',v.id,'version_number',v.version_number,'body_markdown',v.body_markdown,
           'body_sha256',v.body_sha256,'fields',v.form_schema_json,'published_at',v.published_at,
           'signed_at',sig.consented_at,'signature_id',sig.id,'typed_name',sig.typed_name,'answers',sig.answers_json,'signature_svg',sig.signature_svg)
           FROM terms t JOIN term_versions v ON v.term_id=t.id AND v.published_at IS NOT NULL AND v.superseded_at IS NULL
           LEFT JOIN term_signatures sig ON sig.term_version_id=v.id AND sig.user_id=$1
           WHERE t.workspace_id=$2 AND applicable_workspace_term(t.id,$1,$2) ORDER BY t.title,t.id"#,
        vec![actor.id.into(), actor.workspace_id.into()],
    )).await?;
    let records: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(records)))
}

/// Signature evidence is stricter than the compliance-status permission.
/// The explicit HR role and system administrators are included even if their
/// workspace has no usable HR rank, while ordinary ranks must meet HR's rank.
pub async fn can_view_signature_evidence(db: &impl ConnectionTrait, actor: &WorkspacePrincipal) -> Result<bool> {
    let row = db.query_one(statement(r#"SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1)
      OR EXISTS(SELECT 1 FROM workspace_memberships m
        LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id AND l.workspace_id=m.workspace_id AND l.active
        WHERE m.workspace_id=$2 AND m.user_id=$1 AND m.status='active'
          AND (m.role='hr' OR l.rank >= COALESCE(
            (SELECT min(rank) FROM personnel_levels WHERE workspace_id=$2 AND active AND lower(trim(label))='hr'),
            (SELECT min(hl.rank) FROM workspace_memberships hm JOIN personnel_levels hl ON hl.id=hm.personnel_level_id AND hl.workspace_id=hm.workspace_id AND hl.active WHERE hm.workspace_id=$2 AND hm.role='hr' AND hm.status='active'))))"#,
        vec![actor.id.into(),actor.workspace_id.into()])).await?.ok_or_else(ApiError::forbidden)?;
    Ok(row.try_get_by_index(0)?)
}

pub async fn evidence_access(State(state):State<AppState>,actor:WorkspacePrincipal)->Result<Json<Value>> {
    Ok(Json(json!({"can_view_others":can_view_signature_evidence(&state.db,&actor).await?})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRequest { signature_ids: Vec<Uuid> }

pub async fn evidence(State(state):State<AppState>,actor:WorkspacePrincipal,Json(body):Json<EvidenceRequest>)->Result<Json<Value>> {
    if body.signature_ids.is_empty() || body.signature_ids.len()>100 {
        return Err(ApiError::bad("Select between 1 and 100 signed documents"));
    }
    let unique:std::collections::HashSet<_>=body.signature_ids.iter().copied().collect();
    if unique.len()!=body.signature_ids.len() {return Err(ApiError::bad("Select each signed document only once"));}
    let tx=state.db.begin().await?;
    let can_view_others=can_view_signature_evidence(&tx,&actor).await?;
    let rows=tx.query_all(statement(r#"SELECT jsonb_build_object(
      'id',sig.id,'user_id',sig.user_id,'display_name',u.display_name,'legal_name',u.legal_name,
      'typed_name',sig.typed_name,'signed_at',sig.consented_at,'server_received_at',sig.server_received_at,
      'signature_svg',sig.signature_svg,'document_sha256',sig.document_sha256,
      'answers',sig.answers_json,'fields',v.form_schema_json,'title',t.title,
      'version_id',v.id,'version_number',v.version_number,'body_markdown',v.body_markdown)
      FROM term_signatures sig JOIN term_versions v ON v.id=sig.term_version_id
      JOIN terms t ON t.id=v.term_id JOIN users u ON u.id=sig.user_id
      JOIN workspace_memberships m ON m.user_id=sig.user_id AND m.workspace_id=t.workspace_id
      WHERE t.workspace_id=$1 AND sig.id=ANY($2::uuid[]) AND ($3 OR sig.user_id=$4)
      ORDER BY u.display_name,t.title,v.version_number,sig.id"#,
      vec![actor.workspace_id.into(),body.signature_ids.clone().into(),can_view_others.into(),actor.id.into()])).await?;
    if rows.len()!=body.signature_ids.len() { return Err(ApiError::forbidden()); }
    let records:Vec<Value>=rows.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
    audit(&tx,&actor,"term.signature_evidence_viewed","workspace",actor.workspace_id,json!({"signature_ids":body.signature_ids})).await?;
    tx.commit().await?;
    Ok(Json(json!(records)))
}

pub async fn list(State(state): State<AppState>, actor: WorkspacePrincipal) -> Result<Json<Value>> {
    actor.require(&state, "terms.manage", None).await?;
    let rows = state.db.query_all(statement(
        r#"SELECT to_jsonb(t)||jsonb_build_object('versions',COALESCE(
             (SELECT jsonb_agg(to_jsonb(v) ORDER BY version_number DESC) FROM term_versions v WHERE v.term_id=t.id),'[]'))
           FROM terms t WHERE t.workspace_id=$1 ORDER BY t.title,t.id"#,
        vec![actor.workspace_id.into()],
    )).await?;
    let records: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(records)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    pub title: String,
    pub audience: String,
    pub body_markdown: String,
    pub minimum_personnel_rank: Option<i32>,
    pub requires_volunteer: Option<bool>,
    pub fields: Option<Value>,
}

pub async fn create(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Json(body): Json<Create>,
) -> Result<Json<Value>> {
    actor.require(&state, "terms.manage", None).await?;
    validation::text(&body.title, 200)?;
    validation::text(&body.body_markdown, 50000)?;
    if !["all", "volunteers", "personnel"].contains(&body.audience.as_str()) {
        return Err(ApiError::bad("Invalid audience"));
    }
    let fields = body.fields.unwrap_or_else(|| json!([]));
    if !fields.as_array().is_some_and(|items| items.is_empty()) {
        validation::validate_schema(&fields)?;
    }
    let tx = state.db.begin().await?;
    let id: Uuid = tx.query_one(statement(
        "INSERT INTO terms(workspace_id,title,audience,minimum_personnel_rank,requires_volunteer,created_by) VALUES($1,$2,$3,$4,$5,$6) RETURNING id",
        vec![actor.workspace_id.into(),body.title.into(),body.audience.into(),body.minimum_personnel_rank.into(),body.requires_volunteer.into(),actor.id.into()],
    )).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    let version: Uuid = crate::repositories::terms::create_insert_term_versions(
        &tx,
        id,
        body.body_markdown.clone(),
        hash(&body.body_markdown),
        fields,
    )
    .await?;
    audit(
        &tx,
        &actor,
        "term.drafted",
        "term",
        id,
        json!({"version_id":version}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id,"version_id":version})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub body_markdown: String,
}

pub async fn version(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Version>,
) -> Result<Json<Value>> {
    actor.require(&state, "terms.manage", None).await?;
    validation::text(&body.body_markdown, 50000)?;
    let tx = state.db.begin().await?;
    tx.query_one(statement(
        "SELECT id FROM terms WHERE id=$1 AND workspace_id=$2 FOR UPDATE",
        vec![id.into(), actor.workspace_id.into()],
    ))
    .await?
    .ok_or_else(ApiError::missing)?;
    let version: Uuid = tx.query_one(statement(
        r#"INSERT INTO term_versions(term_id,version_number,body_markdown,body_sha256,form_schema_json)
           SELECT $1,COALESCE(max(version_number),0)+1,$2,$3,
             COALESCE((SELECT form_schema_json FROM term_versions WHERE term_id=$1 ORDER BY version_number DESC LIMIT 1),'[]'::jsonb)
           FROM term_versions WHERE term_id=$1 RETURNING id"#,
        vec![id.into(),body.body_markdown.clone().into(),hash(&body.body_markdown).into()],
    )).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
    audit(
        &tx,
        &actor,
        "term.version_drafted",
        "term",
        id,
        json!({"version_id":version}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":version})))
}

#[derive(Deserialize)]
pub struct Publish {
    pub version_id: Uuid,
}

pub async fn publish(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Publish>,
) -> Result<Json<Value>> {
    actor.require(&state, "terms.manage", None).await?;
    let tx = state.db.begin().await?;
    tx.query_one(statement(
        "SELECT id FROM terms WHERE id=$1 AND workspace_id=$2 FOR UPDATE",
        vec![id.into(), actor.workspace_id.into()],
    ))
    .await?
    .ok_or_else(ApiError::missing)?;
    let draft: bool =
        crate::repositories::terms::publish_select_term_versions(&tx, body.version_id, id).await?;
    if !draft {
        return Err(ApiError::conflict(
            "Only an unpublished draft may be published",
        ));
    }
    crate::repositories::terms::publish_update_term_versions(&tx, id).await?;
    crate::repositories::terms::publish_update_term_versions_2(&tx, body.version_id, actor.id)
        .await?;
    audit(
        &tx,
        &actor,
        "term.published",
        "term",
        id,
        json!({"version_id":body.version_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sign {
    pub typed_name: String,
    pub consent: bool,
    pub signature_svg: String,
    pub answers: Value,
}

pub async fn sign(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Path(id): Path<Uuid>,
    Json(body): Json<Sign>,
) -> Result<Json<Value>> {
    validation::text(&body.typed_name, 200)?;
    validation::signature_svg(&body.signature_svg)?;
    if !body.consent {
        return Err(ApiError::bad("Affirmative consent is required"));
    }
    let tx = state.db.begin().await?;
    // Lock the policy while checking the current version so publication cannot race a signature.
    tx.query_one(statement(
        "SELECT t.id FROM terms t JOIN term_versions v ON v.term_id=t.id WHERE v.id=$1 AND t.workspace_id=$2 FOR SHARE OF t",
        vec![id.into(),actor.workspace_id.into()],
    )).await?.ok_or_else(ApiError::missing)?;
    let row=tx.query_one(statement(
        "SELECT jsonb_build_object('digest',v.body_sha256,'fields',v.form_schema_json) FROM term_versions v WHERE v.id=$1 AND v.published_at IS NOT NULL AND v.superseded_at IS NULL AND applicable_workspace_term(v.term_id,$2,$3)",
        vec![id.into(),actor.id.into(),actor.workspace_id.into()],
    )).await?.ok_or_else(||ApiError::conflict("This version is not currently applicable; reload the document"))?;
    let record: Value = row.try_get_by_index(0)?;
    validation::validate_answers(&record["fields"], &body.answers)?;
    let digest = record["digest"]
        .as_str()
        .ok_or_else(|| ApiError::bad("Invalid policy"))?;
    let receipt: Option<Value> = crate::repositories::terms::sign_insert_term_signatures(
        &tx,
        id,
        actor.id,
        body.typed_name.trim().to_owned(),
        digest.to_owned(),
        body.answers,
        body.signature_svg,
    )
    .await?;
    if receipt.is_some() {
        audit(
            &tx,
            &actor,
            "term.signed",
            "term_version",
            id,
            json!({"method":"drawn_signature"}),
        )
        .await?;
    }
    let receipt = match receipt {
        Some(receipt) => receipt,
        None => crate::repositories::terms::sign_select_term_signatures(&tx, id, actor.id).await?,
    };
    tx.commit().await?;
    Ok(Json(receipt))
}

#[derive(Deserialize)]
pub struct ComplianceQuery {page:Option<i64>,page_size:Option<i64>,sort:Option<String>,order:Option<String>,history:Option<bool>}
pub async fn compliance(
    State(state): State<AppState>,
    actor: WorkspacePrincipal,
    Query(query):Query<ComplianceQuery>,
) -> Result<Json<Value>> {
    let column=match query.sort.as_deref().unwrap_or("display_name") {"display_name"=>"u.display_name","title"=>"t.title","version_number"=>"v.version_number","signed_at"=>"sig.consented_at",_=>return Err(ApiError::bad("Invalid compliance sort column"))};
    let direction=match query.order.as_deref().unwrap_or("asc") {"asc"=>"ASC","desc"=>"DESC",_=>return Err(ApiError::bad("Invalid sort order"))};
    let page=super::Page{page:query.page,page_size:query.page_size};
    let can_view_all=can_view_signature_evidence(&state.db,&actor).await?;
    let history=query.history.unwrap_or(false);
    if history && !can_view_all {return Err(ApiError::forbidden());}
    let sql=format!(r#"SELECT jsonb_build_object('user_id',u.id,'display_name',u.display_name,'term_id',t.id,
           'title',t.title,'version_number',v.version_number,'signed_at',sig.consented_at,'signature_id',sig.id)
           FROM users u JOIN workspace_memberships m ON m.user_id=u.id AND m.workspace_id=$2
           JOIN terms t ON t.workspace_id=m.workspace_id
           JOIN term_versions v ON v.term_id=t.id AND v.published_at IS NOT NULL
           LEFT JOIN term_signatures sig ON sig.term_version_id=v.id AND sig.user_id=u.id
           WHERE ($5 OR visible_workspace_person($1,$2,u.id,'terms.read_compliance'))
             AND (($6 AND sig.id IS NOT NULL) OR (NOT $6 AND u.status='active' AND v.superseded_at IS NULL AND applicable_workspace_term(t.id,u.id,$2)))
           ORDER BY {column} {direction} NULLS LAST,u.id,t.id LIMIT $3 OFFSET $4"#);
    let rows=state.db.query_all(statement(
        &sql,
        vec![actor.id.into(),actor.workspace_id.into(),page.limit().into(),page.offset().into(),can_view_all.into(),history.into()],
    )).await?;
    let records: Vec<Value> = rows
        .into_iter()
        .map(|row| row.try_get_by_index(0))
        .collect::<std::result::Result<_, _>>()?;
    Ok(Json(json!(records)))
}
