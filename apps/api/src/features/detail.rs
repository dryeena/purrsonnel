use axum::{extract::{State,Path},Json};
use serde_json::{json,Value};
use sea_orm::{TransactionTrait,ConnectionTrait,DbBackend,Statement};
use uuid::Uuid;
use crate::{AppState,auth::{Principal,WorkspacePrincipal},error::{ApiError,Result}};
pub async fn departments(State(s):State<AppState>,p:WorkspacePrincipal)->Result<Json<Value>>{let Json(tree)=super::organization::tree(State(s),p).await?;Ok(Json(tree["departments"].clone()))}
pub async fn divisions(State(s):State<AppState>,p:WorkspacePrincipal)->Result<Json<Value>>{let Json(tree)=super::organization::tree(State(s),p).await?;Ok(Json(tree["divisions"].clone()))}
pub async fn levels(State(s):State<AppState>,p:WorkspacePrincipal)->Result<Json<Value>>{let Json(tree)=super::organization::tree(State(s),p).await?;Ok(Json(tree["levels"].clone()))}
pub async fn department(State(s):State<AppState>,p:WorkspacePrincipal,Path(id):Path<Uuid>)->Result<Json<Value>>{let Json(tree)=super::organization::tree(State(s),p).await?;let found=tree["departments"].as_array().and_then(|rows|rows.iter().find(|d|d["id"]==id.to_string())).cloned().ok_or_else(ApiError::missing)?;Ok(Json(found))}
pub async fn entry(State(s):State<AppState>,p:Principal,Path(id):Path<Uuid>)->Result<Json<Value>>{let row=crate::repositories::detail::entry_select_volunteer_entries(&s.db, (id).to_owned()).await?;let department:Uuid=row.try_get("", "department_id")?;if row.try_get::<Uuid>("", "volunteer_user_id")?!=p.id&&!p.can(&s,"volunteer.time.approve",Some(department)).await?&&!p.can(&s,"volunteer.time.admin",Some(department)).await?{return Err(ApiError::forbidden());}Ok(Json(row.try_get("", "data")?))}
pub async fn position(State(s):State<AppState>,p:Principal,Path(id):Path<Uuid>)->Result<Json<Value>>{let row=crate::repositories::detail::position_select_position_postings(&s.db, (id).to_owned()).await?;if row.try_get::<String>("", "status")?!="open"{p.require(&s,"positions.manage",Some(row.try_get("", "department_id")?)).await?;}Ok(Json(row.try_get("", "data")?))}
pub async fn interview(State(s):State<AppState>,p:Principal,Path(id):Path<Uuid>)->Result<Json<Value>>{let row=crate::repositories::detail::interview_select_interview_participants(&s.db, (id).to_owned(), (p.id).to_owned()).await?;if row.try_get::<Uuid>("", "applicant_user_id")?!=p.id&&!row.try_get::<bool>("", "panel_member")?{p.require(&s,"interviews.manage",Some(row.try_get("", "department_id")?)).await?;}Ok(Json(row.try_get("", "data")?))}
pub async fn saved_list(State(s):State<AppState>,p:Principal,Path(id):Path<Uuid>)->Result<Json<Value>>{let data:Value=crate::repositories::detail::saved_list_select_saved_lists(&s.db, (id).to_owned(), (p.id).to_owned()).await?;Ok(Json(data))}
pub async fn export_person(State(s):State<AppState>,p:WorkspacePrincipal,Path(id):Path<Uuid>)->Result<Json<Value>>{
 p.require(&s,"people.read_sensitive",None).await?;p.person(&s,id,"people.read").await?;
 // Shared identity details are deliberately separated from workspace-specific records.
 let statement=Statement::from_sql_and_values(DbBackend::Postgres,r#"SELECT jsonb_build_object(
 'person',to_jsonb(u)-'dev_identity'-'primary_department_id'-'personnel_level_id'-'volunteer_eligible'-'status',
 'directory',to_jsonb(d),
 'service_years',COALESCE((SELECT jsonb_agg(to_jsonb(y) ORDER BY y.year) FROM user_service_years y WHERE y.user_id=$1 AND y.workspace_id=$2),'[]'::jsonb),
 'custom_fields',COALESCE((SELECT jsonb_agg(jsonb_build_object('key',f.key,'label',f.label,'value',v.value_json,'updated_at',v.updated_at)) FROM profile_field_values v JOIN profile_field_definitions f ON f.id=v.definition_id WHERE v.user_id=$1 AND f.workspace_id=$2),'[]'::jsonb),
 'terms_evidence',COALESCE((SELECT jsonb_agg(to_jsonb(sig)||jsonb_build_object('title',t.title,'body_markdown',v.body_markdown,'version_number',v.version_number)) FROM term_signatures sig JOIN term_versions v ON v.id=sig.term_version_id JOIN terms t ON t.id=v.term_id WHERE sig.user_id=$1 AND t.workspace_id=$2),'[]'::jsonb),
 'volunteer_entries',COALESCE((SELECT jsonb_agg(to_jsonb(e)) FROM volunteer_entries e WHERE e.volunteer_user_id=$1 AND e.workspace_id=$2),'[]'::jsonb),
 'applications',COALESCE((SELECT jsonb_agg(to_jsonb(a)) FROM applications a JOIN position_postings pp ON pp.id=a.position_posting_id WHERE a.applicant_user_id=$1 AND pp.workspace_id=$2),'[]'::jsonb))
 FROM users u JOIN workspace_people_directory d ON d.id=u.id AND d.workspace_id=$2 WHERE u.id=$1"#,vec![id.into(),p.workspace_id.into()]);
 let data:Value=s.db.query_one(statement).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
 let tx=s.db.begin().await?;super::audit_workspace(&tx,&p,"person.subject_exported","user",id,json!({"sensitive_export":true})).await?;tx.commit().await?;
 Ok(Json(data))
}
