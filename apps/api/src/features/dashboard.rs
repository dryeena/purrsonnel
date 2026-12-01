use axum::{extract::{State,Query},Json};
use serde_json::{json,Value};
use crate::{AppState,auth::WorkspacePrincipal,error::{ApiError,Result}};
use sea_orm::{ConnectionTrait,DbBackend,Statement};
use super::Page;
use serde::Deserialize;
#[derive(Deserialize)]
pub struct AuditQuery {page:Option<i64>,page_size:Option<i64>,sort:Option<String>,order:Option<String>}
pub async fn dashboard(State(s):State<AppState>,p:WorkspacePrincipal)->Result<Json<Value>>{
 let stmt=|sql:&str|Statement::from_sql_and_values(DbBackend::Postgres,sql,vec![p.id.into(),p.workspace_id.into()]);
 let counts:Value=s.db.query_one(stmt(r#"SELECT jsonb_build_object(
  'incoming_requests',(SELECT count(*) FROM service_requests sr JOIN request_recipients rr ON rr.request_id=sr.id WHERE rr.user_id=$1 AND sr.workspace_id=$2 AND sr.status IN ('open','accepted')),
  'people',CASE WHEN has_workspace_permission($1,$2,'people.read',NULL) THEN (SELECT count(*) FROM workspace_memberships m WHERE m.workspace_id=$2 AND visible_workspace_person($1,$2,m.user_id,'people.read')) ELSE 0 END,
  'staff',CASE WHEN has_workspace_permission($1,$2,'people.read',NULL) THEN (SELECT count(*) FROM workspace_memberships m JOIN users u ON u.id=m.user_id AND u.status='active' WHERE m.workspace_id=$2 AND m.status='active' AND m.personnel_level_id IS NOT NULL AND visible_workspace_person($1,$2,m.user_id,'people.read')) ELSE 0 END,
  'pending_approvals',(SELECT count(*) FROM volunteer_entries e WHERE e.workspace_id=$2 AND e.status='submitted' AND has_workspace_permission($1,$2,'volunteer.time.approve',e.department_id)),
  'applications',(SELECT count(*) FROM applications a JOIN position_postings pos ON pos.id=a.position_posting_id WHERE pos.workspace_id=$2 AND a.status IN ('submitted','screening','interviewing') AND (a.applicant_user_id=$1 OR has_workspace_permission($1,$2,'applications.review',pos.department_id))),
  'volunteer_minutes',(SELECT COALESCE(sum(minutes_worked),0) FROM volunteer_entries WHERE workspace_id=$2 AND volunteer_user_id=$1 AND status='approved'),
  'pending_terms',(SELECT count(*) FROM term_versions v WHERE v.published_at IS NOT NULL AND v.superseded_at IS NULL AND applicable_workspace_term(v.term_id,$1,$2) AND NOT EXISTS(SELECT 1 FROM term_signatures sig WHERE sig.term_version_id=v.id AND sig.user_id=$1)))"#)).await?.ok_or_else(ApiError::missing)?.try_get_by_index(0)?;
 let departments:Vec<Value>=s.db.query_all(stmt("SELECT jsonb_build_object('name',d.name,'count',count(m.id)) FROM departments d LEFT JOIN user_departments m ON m.department_id=d.id AND m.workspace_id=$2 AND m.ended_at IS NULL WHERE d.workspace_id=$2 AND has_workspace_permission($1,$2,'people.read',d.id) GROUP BY d.id ORDER BY count(m.id) DESC,d.name")).await?.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
 let activity:Vec<Value>=s.db.query_all(stmt("SELECT jsonb_build_object('id',id,'type',type,'payload',payload_json,'created_at',created_at) FROM notifications WHERE recipient_user_id=$1 AND workspace_id=$2 ORDER BY created_at DESC LIMIT 5")).await?.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;
 Ok(Json(json!({"counts":counts,"departments":departments,"notifications":activity})))
}
pub async fn audit(State(s):State<AppState>,p:WorkspacePrincipal,Query(query):Query<AuditQuery>)->Result<Json<Value>>{
 p.require(&s,"audit.read",None).await?;
 let column=match query.sort.as_deref().unwrap_or("created_at") {"created_at"=>"e.created_at","actor_name"=>"u.display_name","action"=>"e.action","resource_type"=>"e.resource_type","after_json"=>"e.after_json::text",_=>return Err(ApiError::bad("Invalid audit sort column"))};
 let direction=match query.order.as_deref().unwrap_or("desc") {"asc"=>"ASC","desc"=>"DESC",_=>return Err(ApiError::bad("Invalid sort order"))};
 let page=Page{page:query.page,page_size:query.page_size};
 let sql=format!("SELECT to_jsonb(e)||jsonb_build_object('actor_name',u.display_name) FROM audit_events e LEFT JOIN users u ON u.id=e.actor_user_id WHERE e.workspace_id=$1 ORDER BY {column} {direction} NULLS LAST,e.id ASC LIMIT $2 OFFSET $3");
 let rows=s.db.query_all(Statement::from_sql_and_values(DbBackend::Postgres,sql,vec![p.workspace_id.into(),page.limit().into(),page.offset().into()])).await?;
 let items:Vec<Value>=rows.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;Ok(Json(json!(items)))
}
