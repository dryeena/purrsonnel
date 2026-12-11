//! Each test gets an isolated PostgreSQL database with real migrations and seeded fixtures.
//! DATABASE_URL must be a PostgreSQL role allowed to create test databases. No mocks replace policy SQL.
use axum::{body::Body,http::{Request,StatusCode},Router};
use http_body_util::BodyExt;
use purrsonnel_api::{app,config::Config,AppState};
use serde_json::{json,Value};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;
#[path="cases/follow_through.rs"] mod follow_through;
struct Harness{db:PgPool,router:Router}
#[derive(Clone)]struct Session{cookie:String,csrf:String}
impl Harness{
 async fn new(db:PgPool)->Self{sqlx::query("SELECT seed_development()").execute(&db).await.unwrap();let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());purrsonnel_api::repositories::startup::seed_workspace_memberships(&orm).await.unwrap();sqlx::raw_sql(include_str!("../fixtures/demo_rank_permissions.sql")).execute(&db).await.unwrap();let router=app::router(AppState::new(orm,Config{dev_auth:true,origin:"http://localhost:5173".into(),bind:"127.0.0.1:3000".into(),default_user:"dev.hr@purrsonnel.local".into(),max_volunteer_minutes:960}));Self{db,router}}
 async fn request(&self,method:&str,path:&str,session:Option<&Session>,body:Value)->(StatusCode,Value,Option<String>){let mut req=Request::builder().method(method).uri(format!("/api/v1{path}")).header("host","localhost:5173").header("origin","http://localhost:5173").header("content-type","application/json");if let Some(s)=session{req=req.header("cookie",&s.cookie).header("x-csrf-token",&s.csrf);}let response=self.router.clone().oneshot(req.body(if method=="GET"{Body::empty()}else{Body::from(body.to_string())}).unwrap()).await.unwrap();let status=response.status();let cookie=response.headers().get("set-cookie").map(|v|v.to_str().unwrap().split(';').next().unwrap().to_owned());let bytes=response.into_body().collect().await.unwrap().to_bytes();let value=serde_json::from_slice(&bytes).unwrap_or(Value::Null);(status,value,cookie)}
 async fn request_in_workspace(&self,method:&str,path:&str,session:&Session,workspace:&str,body:Value)->(StatusCode,Value){let req=Request::builder().method(method).uri(format!("/api/v1{path}")).header("host","localhost:5173").header("origin","http://localhost:5173").header("content-type","application/json").header("cookie",&session.cookie).header("x-csrf-token",&session.csrf).header("x-workspace-id",workspace);let response=self.router.clone().oneshot(req.body(if method=="GET"{Body::empty()}else{Body::from(body.to_string())}).unwrap()).await.unwrap();let status=response.status();let bytes=response.into_body().collect().await.unwrap().to_bytes();(status,serde_json::from_slice(&bytes).unwrap_or(Value::Null))}
 async fn login(&self)->Session{let(status,b,c)=self.request("POST","/auth/dev/bootstrap",None,json!({})).await;assert_eq!(status,StatusCode::OK,"{b}");Session{cookie:c.unwrap(),csrf:b["csrf_token"].as_str().unwrap().into()}}
 async fn id(&self,email:&str)->Uuid{sqlx::query_scalar("SELECT id FROM users WHERE email=$1").bind(format!("dev.{email}@purrsonnel.local")).fetch_one(&self.db).await.unwrap()}
 async fn dept(&self,name:&str)->Uuid{sqlx::query_scalar("SELECT id FROM departments WHERE name=$1").bind(name).fetch_one(&self.db).await.unwrap()}
 async fn switch(&self,session:&Session,name:&str)->Session{let id=self.id(name).await;let(status,b,c)=self.request("POST","/auth/dev/switch",Some(session),json!({"user_id":id})).await;assert_eq!(status,StatusCode::OK,"{b}");Session{cookie:c.unwrap(),csrf:b["csrf_token"].as_str().unwrap().into()}}
 async fn submitted(&self,user:Uuid,dept:Uuid)->Uuid{sqlx::query_scalar("INSERT INTO volunteer_entries(volunteer_user_id,department_id,work_date,minutes_worked,work_description,status) VALUES($1,$2,current_date,90,'Test volunteer activity','submitted') RETURNING id").bind(user).bind(dept).fetch_one(&self.db).await.unwrap()}
}

#[sqlx::test(migrations="./migrations")]
async fn hr_controls_lead_hiring_and_interview_authorization_per_workspace(db:PgPool) {
 let h=Harness::new(db).await;
 let hr=h.login().await;
 let lead_login=h.login().await;
 let lead=h.switch(&lead_login,"lead").await;
 let lead_id=h.id("lead").await;
 let app:Uuid=sqlx::query_scalar("SELECT id FROM applications LIMIT 1").fetch_one(&h.db).await.unwrap();
 let flags=json!({"require_interview_approval":true,"require_hiring_approval":true});
 assert_eq!(h.request("PUT","/hiring/approval-settings",Some(&lead),flags.clone()).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("PUT","/hiring/approval-settings",Some(&hr),flags).await.0,StatusCode::OK);
 let schedule=json!({"application_id":app,"scheduled_start_at":"2027-02-01T10:00:00Z","scheduled_end_at":"2027-02-01T10:30:00Z","timezone":"UTC","location_label":"Online","panel":[lead_id]});
 let decision=json!({"decision":"approve","reason":"Qualified candidate","idempotency_key":Uuid::new_v4()});
 assert_eq!(h.request("POST","/interviews",Some(&lead),schedule.clone()).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&lead),decision.clone()).await.0,StatusCode::FORBIDDEN);
 let path=format!("/hiring/authorizations/{lead_id}");
 assert_eq!(h.request("PUT",&path,Some(&hr),json!({"can_schedule_interviews":true,"can_approve_applications":false})).await.0,StatusCode::OK);
 let(status,created,_)=h.request("POST","/interviews",Some(&lead),schedule).await;assert_eq!(status,StatusCode::OK,"{created}");
 assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&lead),decision.clone()).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("PUT",&path,Some(&hr),json!({"can_schedule_interviews":false,"can_approve_applications":true})).await.0,StatusCode::OK);
 let(status,result,_)=h.request("POST",&format!("/applications/{app}/finalize"),Some(&lead),decision).await;assert_eq!(status,StatusCode::OK,"{result}");
 let workspace:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Independent workspace') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr')").bind(workspace).bind(h.id("hr").await).execute(&h.db).await.unwrap();
 let(status,other)=h.request_in_workspace("GET","/hiring/approval-settings",&hr,&workspace.to_string(),Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{other}");assert_eq!(other["require_hiring_approval"],false);assert_eq!(other["authorizations"].as_array().unwrap().len(),0);
}

#[sqlx::test(migrations="./migrations")]
async fn staff_can_browse_open_shifts_without_seeing_filled_unassigned_shifts(db:PgPool) {
 let h=Harness::new(db).await;let login=h.login().await;let staff=h.switch(&login,"staff").await;
 let event:Uuid=sqlx::query_scalar("SELECT id FROM event_editions LIMIT 1").fetch_one(&h.db).await.unwrap();
 let dept=h.dept("Programming").await;let actor=h.id("hr").await;
 let open:Uuid=sqlx::query_scalar("INSERT INTO event_shifts(event_edition_id,department_id,title,starts_at,ends_at,slots,created_by_user_id) VALUES($1,$2,'Open slot',now(),now()+interval '1 hour',1,$3) RETURNING id").bind(event).bind(dept).bind(actor).fetch_one(&h.db).await.unwrap();
 let full:Uuid=sqlx::query_scalar("INSERT INTO event_shifts(event_edition_id,department_id,title,starts_at,ends_at,slots,created_by_user_id) VALUES($1,$2,'Filled slot',now(),now()+interval '1 hour',1,$3) RETURNING id").bind(event).bind(dept).bind(actor).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO event_shift_assignments(shift_id,user_id) VALUES($1,$2)").bind(full).bind(h.id("staff2").await).execute(&h.db).await.unwrap();
 let(status,items,_)=h.request("GET","/schedules",Some(&staff),Value::Null).await;assert_eq!(status,StatusCode::OK,"{items}");
 assert!(items.as_array().unwrap().iter().any(|s|s["id"]==open.to_string()));
 assert!(!items.as_array().unwrap().iter().any(|s|s["id"]==full.to_string()));
}

#[sqlx::test(migrations="./migrations")]
async fn signed_policy_evidence_requires_hr_rank_and_is_workspace_scoped(db:PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let lead_login=h.login().await;let lead=h.switch(&lead_login,"lead").await;
 let staff_id=h.id("staff").await;
 let version:Uuid=sqlx::query_scalar("SELECT v.id FROM term_versions v JOIN terms t ON t.id=v.term_id WHERE t.audience='all' LIMIT 1").fetch_one(&h.db).await.unwrap();
 let signature:Uuid=sqlx::query_scalar("INSERT INTO term_signatures(term_version_id,user_id,typed_name,affirmation_text,document_sha256,signature_svg) SELECT id,$2,'Real Name','Agreed',body_sha256,'<svg><path d=\"M 1 1 L 2 2\"/></svg>' FROM term_versions WHERE id=$1 RETURNING id").bind(version).bind(staff_id).fetch_one(&h.db).await.unwrap();
 let(status,rows,_)=h.request("GET","/terms/compliance?page_size=100",Some(&lead),Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{rows}");assert!(rows.as_array().unwrap().iter().any(|r|r["signature_id"]==signature.to_string() && r["signed_at"].is_string()));
 let request=json!({"signature_ids":[signature]});
 assert_eq!(h.request("POST","/terms/signatures/batch",Some(&lead),request.clone()).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("GET","/terms/compliance?history=true",Some(&lead),Value::Null).await.0,StatusCode::FORBIDDEN);
 let(status,records,_)=h.request("POST","/terms/signatures/batch",Some(&hr),request.clone()).await;
 assert_eq!(status,StatusCode::OK,"{records}");assert_eq!(records[0]["typed_name"],"Real Name");assert!(records[0]["body_markdown"].is_string());assert!(records[0]["signature_svg"].as_str().unwrap().contains("<path"));
 assert_eq!(h.request("POST","/terms/signatures/batch",Some(&hr),json!({"signature_ids":[signature,signature]})).await.0,StatusCode::BAD_REQUEST);
 let term:Uuid=sqlx::query_scalar("SELECT term_id FROM term_versions WHERE id=$1").bind(version).fetch_one(&h.db).await.unwrap();
 let(status,draft,_)=h.request("POST",&format!("/terms/{term}/versions"),Some(&hr),json!({"body_markdown":"Updated policy"})).await;assert_eq!(status,StatusCode::OK,"{draft}");
 assert_eq!(h.request("POST",&format!("/terms/{term}/publish"),Some(&hr),json!({"version_id":draft["id"]})).await.0,StatusCode::OK);
 let(status,history,_)=h.request("GET","/terms/compliance?history=true",Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{history}");assert!(history.as_array().unwrap().iter().any(|r|r["signature_id"]==signature.to_string()));
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source) VALUES('00000000-0000-4000-8000-000000000001','people.read_sensitive',20,'custom') ON CONFLICT(workspace_id,permission) DO UPDATE SET minimum_rank=20").execute(&h.db).await.unwrap();
 let(status,export,_)=h.request("GET",&format!("/users/{staff_id}/export"),Some(&lead),Value::Null).await;assert_eq!(status,StatusCode::OK,"{export}");assert_eq!(export["terms_evidence"],json!([]));
 sqlx::query("UPDATE workspace_memberships SET personnel_level_id=(SELECT id FROM personnel_levels WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND slug='c_level') WHERE user_id=$1 AND workspace_id='00000000-0000-4000-8000-000000000001'").bind(h.id("lead").await).execute(&h.db).await.unwrap();
 assert_eq!(h.request("POST","/terms/signatures/batch",Some(&lead),request.clone()).await.0,StatusCode::OK);
 sqlx::query("UPDATE personnel_levels SET label='People Team' WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND lower(label)='hr'").execute(&h.db).await.unwrap();
 assert_eq!(h.request("POST","/terms/signatures/batch",Some(&lead),request.clone()).await.0,StatusCode::OK);
 let self_login=h.login().await;let staff=h.switch(&self_login,"staff").await;
 assert_eq!(h.request("POST","/terms/signatures/batch",Some(&staff),request).await.0,StatusCode::OK);
 let other:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr')").bind(other).bind(h.id("hr").await).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("POST","/terms/signatures/batch",&hr,&other.to_string(),json!({"signature_ids":[signature]})).await.0,StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_list_is_limited_to_memberships_except_for_system_administrators(db: PgPool) {
 let h = Harness::new(db).await;
 let hr = h.login().await;
 let second: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let inactive: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name,active) VALUES('Inactive',false) RETURNING id").fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request("GET", "/workspaces", None, Value::Null).await.0, StatusCode::UNAUTHORIZED);
 let (status, before, _) = h.request("GET", "/workspaces", Some(&hr), Value::Null).await;
 assert_eq!(status, StatusCode::OK);
 assert_eq!(before.as_array().unwrap().len(), 1);
 assert_eq!(before[0]["name"], "FWA");
 assert_eq!(before[0]["role"], "hr");
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id) VALUES($1,$2)").bind(second).bind(h.id("hr").await).execute(&h.db).await.unwrap();
 let (_, after, _) = h.request("GET", "/workspaces", Some(&hr), Value::Null).await;
 assert_eq!(after.as_array().unwrap().len(), 2);
 assert!(after.as_array().unwrap().iter().any(|w| w["id"] == second.to_string() && w["role"] == "member"));
 let sys = h.switch(&hr, "sys").await;
 let (_, all, _) = h.request("GET", "/workspaces", Some(&sys), Value::Null).await;
 assert_eq!(all.as_array().unwrap().len(), 2);
 assert!(all.as_array().unwrap().iter().all(|w| w["role"] == "system" && w["id"] != inactive.to_string()));
}

#[sqlx::test(migrations="./migrations")]
async fn only_system_administrators_can_create_workspaces(db: PgPool) {
 let h=Harness::new(db).await;
 let hr=h.login().await;
 assert_eq!(h.request("POST","/workspaces",Some(&hr),json!({"name":"NYFF"})).await.0,StatusCode::FORBIDDEN);
 let sys=h.switch(&hr,"sys").await;
 assert_eq!(h.request("POST","/workspaces",Some(&sys),json!({"name":"  "})).await.0,StatusCode::BAD_REQUEST);
 let (status,workspace,_)=h.request("POST","/workspaces",Some(&sys),json!({"name":"  NYFF  "})).await;
 assert_eq!(status,StatusCode::OK,"{workspace}");
 assert_eq!(workspace["name"],"NYFF");
 assert_eq!(h.request("POST","/workspaces",Some(&sys),json!({"name":"nyff"})).await.0,StatusCode::CONFLICT);
 let id:Uuid=workspace["id"].as_str().unwrap().parse().unwrap();
 assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM audit_events WHERE workspace_id=$1 AND action='workspace.created'").bind(id).fetch_one(&h.db).await.unwrap(),1);
}

#[sqlx::test(migrations="./migrations")]
async fn scheduling_uses_active_workspace_for_reads_and_mutations(db: PgPool) {
 let h = Harness::new(db).await;
 let hr = h.login().await;
 let second: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let level: Uuid = sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'staff','Staff',10) RETURNING id").bind(second).fetch_one(&h.db).await.unwrap();
 let department: Uuid = sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'Gaming','gaming') RETURNING id").bind(second).fetch_one(&h.db).await.unwrap();
 let event: Uuid = sqlx::query_scalar("INSERT INTO event_editions(workspace_id,name,year) VALUES($1,'NYFF',2027) RETURNING id").bind(second).fetch_one(&h.db).await.unwrap();
 let hr_id = h.id("hr").await;
 let staff_id = h.id("staff").await;
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id,role) VALUES($1,$2,NULL,'hr'),($1,$3,$4,'member')").bind(second).bind(hr_id).bind(staff_id).bind(level).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,volunteer_eligible) VALUES($1,$2,true)").bind(second).bind(h.id("volunteer").await).execute(&h.db).await.unwrap();
 let workspace = second.to_string();
 let (status, tree)=h.request_in_workspace("GET","/organization/tree",&hr,&workspace,Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{tree}");
 assert_eq!(tree["departments"].as_array().unwrap().len(),1);
 assert_eq!(tree["departments"][0]["id"],department.to_string());
 assert_eq!(tree["events"][0]["id"],event.to_string());
 let (_, fwa_tree, _)=h.request("GET","/organization/tree",Some(&hr),Value::Null).await;
 assert!(!fwa_tree["departments"].as_array().unwrap().iter().any(|item|item["id"]==department.to_string()));
 let create = json!({"event_edition_id":event,"department_id":department,"title":"NYFF gaming","starts_at":"2027-01-01T10:00:00Z","ends_at":"2027-01-01T12:00:00Z","slots":2});
 let (status, shift) = h.request_in_workspace("POST","/schedules",&hr,&workspace,create.clone()).await;
 assert_eq!(status, StatusCode::OK, "{shift}");
 let shift_id = shift["id"].as_str().unwrap();
 let (_, other_shifts) = h.request_in_workspace("GET","/schedules",&hr,&workspace,Value::Null).await;
 assert!(other_shifts.as_array().unwrap().iter().any(|entry| entry["id"] == shift_id));
 let (_, default_shifts, _) = h.request("GET","/schedules",Some(&hr),Value::Null).await;
 assert!(!default_shifts.as_array().unwrap().iter().any(|entry| entry["id"] == shift_id));
 // Position reads are workspace-aware, so FWA positions do not appear here.
 let(status,positions)=h.request_in_workspace("GET","/positions",&hr,&workspace,Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(positions.as_array().unwrap().is_empty());
 assert_eq!(h.request("POST",&format!("/schedules/{shift_id}/assignments"),Some(&hr),json!({"user_id":staff_id})).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("POST",&format!("/schedules/{shift_id}/assignments"),&hr,&workspace,json!({"user_id":h.id("staff2").await})).await.0,StatusCode::CONFLICT);
 assert_eq!(h.request_in_workspace("POST",&format!("/schedules/{shift_id}/assignments"),&hr,&workspace,json!({"user_id":staff_id})).await.0,StatusCode::OK);
 let (_, staff) = h.request_in_workspace("GET",&format!("/schedules/staff?department_id={department}"),&hr,&workspace,Value::Null).await;
 assert!(staff.as_array().unwrap().iter().any(|person| person["id"] == staff_id.to_string()));
 let other_staff = h.id("staff2").await.to_string();
 assert!(!staff.as_array().unwrap().iter().any(|person| person["id"] == other_staff));
 let volunteer_base = h.login().await;
 let volunteer = h.switch(&volunteer_base,"volunteer").await;
 assert_eq!(h.request_in_workspace("POST",&format!("/schedules/{shift_id}/claim"),&volunteer,&workspace,json!({})).await.0,StatusCode::OK);
 sqlx::query("UPDATE workspace_memberships SET status='inactive' WHERE workspace_id=$1 AND user_id=$2").bind(second).bind(h.id("volunteer").await).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("GET","/schedules",&volunteer,&workspace,Value::Null).await.0,StatusCode::FORBIDDEN);
 let first_event: Uuid = sqlx::query_scalar("SELECT id FROM event_editions WHERE workspace_id='00000000-0000-4000-8000-000000000001' LIMIT 1").fetch_one(&h.db).await.unwrap();
 let mut wrong_event = create;
 wrong_event["event_edition_id"] = json!(first_event);
 assert_eq!(h.request_in_workspace("POST","/schedules",&hr,&workspace,wrong_event).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request_in_workspace("GET","/schedules",&hr,"not-a-uuid",Value::Null).await.0,StatusCode::BAD_REQUEST);
 let other = h.switch(&hr,"lead").await;
 assert_eq!(h.request_in_workspace("GET","/schedules",&other,&workspace,Value::Null).await.0,StatusCode::FORBIDDEN);
 let sys = h.switch(&other,"sys").await;
 assert_eq!(h.request_in_workspace("GET","/schedules",&sys,&workspace,Value::Null).await.0,StatusCode::OK);
}

#[sqlx::test(migrations="./migrations")]
async fn legacy_person_updates_keep_the_original_workspace_membership_in_sync(db: PgPool) {
 let h = Harness::new(db).await;
 let hr = h.login().await;
 let staff = h.id("staff").await;
 let (status, _, _) = h.request("PATCH",&format!("/users/{staff}"),Some(&hr),json!({"status":"inactive"})).await;
 assert_eq!(status, StatusCode::OK);
 let membership_status: String = sqlx::query_scalar("SELECT status FROM workspace_memberships WHERE user_id=$1 AND workspace_id='00000000-0000-4000-8000-000000000001'").bind(staff).fetch_one(&h.db).await.unwrap();
 assert_eq!(membership_status,"inactive");
 let (status, person, _) = h.request("POST","/users",Some(&hr),json!({"display_name":"Pending person"})).await;
 assert_eq!(status,StatusCode::OK,"{person}");
 let pending: Uuid = person["id"].as_str().unwrap().parse().unwrap();
 let membership_status: String = sqlx::query_scalar("SELECT status FROM workspace_memberships WHERE user_id=$1 AND workspace_id='00000000-0000-4000-8000-000000000001'").bind(pending).fetch_one(&h.db).await.unwrap();
 assert_eq!(membership_status,"pending_identity");
}

#[sqlx::test(migrations="./migrations")]
async fn profile_status_edit_does_not_disable_a_shared_identity(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let staff=h.id("staff").await;
 let workspace:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,status) VALUES($1,$2,'active')").bind(workspace).bind(staff).execute(&h.db).await.unwrap();
 let (status,_,_)=h.request("PATCH",&format!("/users/{staff}"),Some(&hr),json!({"status":"inactive"})).await;
 assert_eq!(status,StatusCode::OK);
 let identity_status:String=sqlx::query_scalar("SELECT status FROM users WHERE id=$1").bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(identity_status,"active");
 let other_status:String=sqlx::query_scalar("SELECT status FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2").bind(workspace).bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(other_status,"active");
 let fwa_status:String=sqlx::query_scalar("SELECT status FROM workspace_memberships WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1").bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(fwa_status,"inactive");
}

#[sqlx::test(migrations="./migrations")]
async fn profile_edits_are_scoped_to_the_selected_workspace(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let staff=h.id("staff").await;let manager=h.id("staff2").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member'),($1,$4,'member')").bind(ws).bind(actor).bind(staff).bind(manager).execute(&h.db).await.unwrap();
 let dep:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'NYFF programming','nyff-programming') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'staff','Staff',100) RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 let previous:Value=sqlx::query_scalar("SELECT to_jsonb(m) FROM workspace_memberships m WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1").bind(staff).fetch_one(&h.db).await.unwrap();
 let (status,body)=h.request_in_workspace("PATCH",&format!("/users/{staff}"),&hr,&ws.to_string(),json!({"status":"inactive","personnel_level_id":level,"department_ids":[dep],"primary_department_id":dep,"manager_id":manager})).await;
 assert_eq!(status,StatusCode::OK,"{body}");assert_eq!(body["status"],"inactive");assert_eq!(body["primary_department_id"],dep.to_string());
 let (status,directs)=h.request_in_workspace("GET",&format!("/users/{manager}/directs"),&hr,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(directs.as_array().unwrap().iter().any(|person|person["id"]==staff.to_string()));
 let (_,fwa_directs,_)=h.request("GET",&format!("/users/{manager}/directs"),Some(&hr),Value::Null).await;assert!(!fwa_directs.as_array().unwrap().iter().any(|person|person["id"]==staff.to_string()));
 let current:Value=sqlx::query_scalar("SELECT to_jsonb(m) FROM workspace_memberships m WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1").bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(previous,current);
 let status:String=sqlx::query_scalar("SELECT status FROM users WHERE id=$1").bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(status,"active");
 let fwa_dep:Uuid=sqlx::query_scalar("SELECT id FROM departments WHERE workspace_id='00000000-0000-4000-8000-000000000001' LIMIT 1").fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("PATCH",&format!("/users/{staff}"),&hr,&ws.to_string(),json!({"department_ids":[fwa_dep]})).await.0,StatusCode::BAD_REQUEST);
 sqlx::query("UPDATE workspace_memberships SET status='active' WHERE workspace_id=$1 AND user_id=$2").bind(ws).bind(staff).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("PATCH",&format!("/users/{manager}"),&hr,&ws.to_string(),json!({"manager_id":staff})).await.0,StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations="./migrations")]
async fn custom_profile_fields_and_search_stay_with_their_workspace(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let staff=h.id("staff").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(ws).bind(actor).bind(staff).execute(&h.db).await.unwrap();
 let definition=json!({"key":"favorite_area","label":"Favorite area","type":"text","visibility":"personnel","show_on_people_page":true});
 let (status,first,_)=h.request("POST","/profile-fields",Some(&hr),definition.clone()).await;assert_eq!(status,StatusCode::OK,"{first}");
 let (status,second)=h.request_in_workspace("POST","/profile-fields",&hr,&ws.to_string(),definition).await;assert_eq!(status,StatusCode::OK,"{second}");assert_ne!(first["id"],second["id"]);
 let first_id=first["id"].as_str().unwrap();let second_id=second["id"].as_str().unwrap();
 assert_eq!(h.request_in_workspace("PATCH",&format!("/profile-fields/{first_id}"),&hr,&ws.to_string(),json!({"show_on_people_page":false})).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/profile-fields/{second_id}"),&hr,&ws.to_string(),json!({"show_on_people_page":false})).await.0,StatusCode::OK);
 let(_,fields)=h.request_in_workspace("GET","/people-page-fields",&hr,&ws.to_string(),Value::Null).await;assert!(fields.as_array().unwrap().is_empty());
 assert_eq!(h.request_in_workspace("PATCH",&format!("/profile-fields/{second_id}"),&hr,&ws.to_string(),json!({"show_on_people_page":true})).await.0,StatusCode::OK);
 let(status,private)=h.request_in_workspace("POST","/profile-fields",&hr,&ws.to_string(),json!({"key":"private_note","label":"Private note","type":"text","visibility":"sensitive"})).await;assert_eq!(status,StatusCode::OK,"{private}");
 assert_eq!(h.request_in_workspace("PATCH",&format!("/profile-fields/{}",private["id"].as_str().unwrap()),&hr,&ws.to_string(),json!({"show_on_people_page":true})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PATCH",&format!("/users/{staff}/profile-fields"),Some(&hr),json!({"values":{(first_id):"FWA-only value"}})).await.0,StatusCode::OK);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/users/{staff}/profile-fields"),&hr,&ws.to_string(),json!({"values":{(second_id):"NYFF-only value"}})).await.0,StatusCode::OK);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/users/{staff}/profile-fields"),&hr,&ws.to_string(),json!({"values":{(first_id):"wrong workspace"}})).await.0,StatusCode::NOT_FOUND);
 let (_,fwa,_)=h.request("GET",&format!("/users/{staff}"),Some(&hr),Value::Null).await;let (_,nyff)=h.request_in_workspace("GET",&format!("/users/{staff}"),&hr,&ws.to_string(),Value::Null).await;
 assert_eq!(fwa["profile_fields"]["favorite_area"],"FWA-only value");assert_eq!(nyff["profile_fields"]["favorite_area"],"NYFF-only value");
 let (_,fwa_search,_)=h.request("GET","/users?q=NYFF-only",Some(&hr),Value::Null).await;assert_eq!(fwa_search["total"],0);
 let (_,nyff_search)=h.request_in_workspace("GET","/users?q=FWA-only",&hr,&ws.to_string(),Value::Null).await;assert_eq!(nyff_search["total"],0);
 let (_,profile)=h.request_in_workspace("GET",&format!("/users/{staff}/profile-fields"),&hr,&ws.to_string(),Value::Null).await;assert_eq!(profile.as_array().unwrap().len(),1);assert_eq!(profile[0]["id"],second["id"]);
 sqlx::query("INSERT INTO workspace_permission_thresholds(permission,minimum_rank,workspace_id) VALUES('people.read_sensitive',10,'00000000-0000-4000-8000-000000000001')").execute(&h.db).await.unwrap();
 let (status,export,_)=h.request("GET",&format!("/users/{staff}/export"),Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{export}");assert!(export.to_string().contains("FWA-only value"));assert!(!export.to_string().contains("NYFF-only value"));
}

#[sqlx::test(migrations="./migrations")]
async fn profile_definition_edits_preserve_values_and_privacy(db: PgPool) {
 let h=Harness::new(db).await; let hr=h.login().await; let person=h.id("staff").await;
 let (status,field,_)=h.request("POST","/profile-fields",Some(&hr),json!({"key":"edit_choice","label":"Original","type":"single_select","choices":["A","B"],"visibility":"personnel","show_on_people_page":true})).await;
 assert_eq!(status,StatusCode::OK,"{field}"); let id=field["id"].as_str().unwrap();
 assert_eq!(h.request("PATCH",&format!("/users/{person}/profile-fields"),Some(&hr),json!({"values":{(id):"A"}})).await.0,StatusCode::OK);
 assert_eq!(h.request("PATCH",&format!("/profile-fields/{id}"),Some(&hr),json!({"choices":["B"]})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PATCH",&format!("/profile-fields/{id}"),Some(&hr),json!({"visibility":"sensitive"})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PATCH",&format!("/profile-fields/{id}"),Some(&hr),json!({"type":"boolean"})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PATCH",&format!("/profile-fields/{id}"),Some(&hr),json!({"label":"Renamed","choices":["A","C"],"visibility":"sensitive","editable_by":"self","show_on_people_page":false})).await.0,StatusCode::OK);
 let (_,fields,_)=h.request("GET","/profile-fields",Some(&hr),Value::Null).await;
 let edited=fields.as_array().unwrap().iter().find(|f|f["id"]==id).unwrap();
 assert_eq!(edited["label"],"Renamed");assert_eq!(edited["choices_json"],json!(["A","C"]));assert_eq!(edited["visibility"],"sensitive");
 let value:Value=sqlx::query_scalar("SELECT value_json FROM profile_field_values WHERE user_id=$1 AND definition_id=$2::text::uuid").bind(person).bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(value,"A");
}

#[sqlx::test(migrations="./migrations")]
async fn settings_records_are_editable_and_workspace_scoped(db: PgPool) {
 let h=Harness::new(db).await;let base=h.login().await;let sys=h.switch(&base,"sys").await;
 let (status,event,_)=h.request("POST","/events",Some(&sys),json!({"name":"Mistake","year":2026,"starts_at":"2026-06-01T10:00:00Z","ends_at":"2026-06-01T11:00:00Z","active":true})).await;assert_eq!(status,StatusCode::OK,"{event}");
 let id=event["id"].as_str().unwrap();
 assert_eq!(h.request("PATCH",&format!("/events/{id}"),Some(&sys),json!({"name":"Corrected","year":2027,"starts_at":null,"ends_at":null})).await.0,StatusCode::OK);
 let row:(String,i32,Option<chrono::DateTime<chrono::Utc>>)=sqlx::query_as("SELECT name,year,starts_at FROM event_editions WHERE id=$1::text::uuid").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(row,("Corrected".into(),2027,None));
 let(status,level,_)=h.request("POST","/levels",Some(&sys),json!({"label":"Temp","slug":"temp","rank":44})).await;assert_eq!(status,StatusCode::OK,"{level}");
 let id=level["id"].as_str().unwrap();assert_eq!(h.request("PATCH",&format!("/levels/{id}"),Some(&sys),json!({"label":"Correct level","slug":"correct","rank":45})).await.0,StatusCode::OK);
 let(status,q,_)=h.request("POST","/default-questions",Some(&sys),json!({"key":"temporary","label":"Original","type":"text","required":false,"sensitive":false})).await;assert_eq!(status,StatusCode::OK,"{q}");
 let id=q["id"].as_str().unwrap();assert_eq!(h.request("PATCH",&format!("/default-questions/{id}"),Some(&sys),json!({"key":"corrected","label":"Corrected","type":"number","required":true,"sensitive":true})).await.0,StatusCode::OK);
 let (_,questions,_)=h.request("GET","/default-questions",Some(&sys),Value::Null).await;assert!(questions.as_array().unwrap().iter().any(|q|q["key"]=="corrected"&&q["sensitive"]==true));
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("PATCH",&format!("/default-questions/{id}"),&sys,&ws.to_string(),json!({"key":"wrong","label":"Wrong","type":"text","required":false,"sensitive":false})).await.0,StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations="./migrations")]
async fn skills_and_person_exports_are_isolated_for_shared_people(db:PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let staff=h.id("staff").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(ws).bind(actor).bind(staff).execute(&h.db).await.unwrap();
 let nyff_dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'NYFF historic team','nyff-historic') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO user_departments(workspace_id,user_id,department_id,ended_at) VALUES($1,$2,$3,now())").bind(ws).bind(staff).bind(nyff_dept).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'people.read_sensitive',10),('00000000-0000-4000-8000-000000000001','people.read_sensitive',10) ON CONFLICT DO NOTHING").bind(ws).execute(&h.db).await.unwrap();
 let(status,skill)=h.request_in_workspace("POST","/skills",&hr,&ws.to_string(),json!({"name":"NYFF only"})).await;assert_eq!(status,StatusCode::OK,"{skill}");let id=skill["id"].as_str().unwrap();
 assert_eq!(h.request("PUT",&format!("/users/{staff}/skills/{id}"),Some(&hr),json!({})).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("PUT",&format!("/users/{staff}/skills/{id}"),&hr,&ws.to_string(),json!({})).await.0,StatusCode::OK);
 let (_,fwa,_)=h.request("GET",&format!("/users/{staff}"),Some(&hr),Value::Null).await;
 let (_,nyff)=h.request_in_workspace("GET",&format!("/users/{staff}"),&hr,&ws.to_string(),Value::Null).await;
 assert!(!fwa["skills"].to_string().contains("NYFF only"));assert!(nyff["skills"].to_string().contains("NYFF only"));
 let (_,export)=h.request_in_workspace("GET",&format!("/users/{staff}/export"),&hr,&ws.to_string(),Value::Null).await;
 assert!(export["directory"]["skills"].to_string().contains("NYFF only"));assert!(export["department_history"].to_string().contains("NYFF historic team"));assert!(!export.to_string().contains("Guest support"));
 let (_,export,_)=h.request("GET",&format!("/users/{staff}/export"),Some(&hr),Value::Null).await;assert!(!export.to_string().contains("NYFF only"));assert!(!export.to_string().contains("NYFF historic team"));
}

#[sqlx::test(migrations="./migrations")]
async fn person_export_includes_history_and_respects_interview_note_privacy(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let sys=h.id("sys").await;let applicant=h.id("applicant").await;let staff=h.id("staff").await;
 sqlx::query("INSERT INTO workspace_permission_thresholds(permission,minimum_rank,workspace_id) VALUES('people.read_sensitive',10,'00000000-0000-4000-8000-000000000001') ON CONFLICT DO NOTHING").execute(&h.db).await.unwrap();
 let interview:Uuid=sqlx::query_scalar("SELECT id FROM interviews LIMIT 1").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO interview_notes(interview_id,author_user_id,body,visibility) VALUES($1,$2,'Visible HR note','hr'),($1,$3,'Private reviewer note','author_only')").bind(interview).bind(actor).bind(sys).execute(&h.db).await.unwrap();
 let(status,export,_)=h.request("GET",&format!("/users/{applicant}/export"),Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{export}");
 assert!(export["interviews"].to_string().contains(&interview.to_string()));assert!(export["interview_notes"].to_string().contains("Visible HR note"));assert!(!export.to_string().contains("Private reviewer note"));
 let(status,history,_)=h.request("GET",&format!("/users/{staff}/export"),Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{history}");assert!(!history["department_history"].as_array().unwrap().is_empty());assert!(!history["manager_history"].as_array().unwrap().is_empty());
}

#[sqlx::test(migrations="./migrations")]
async fn paginated_tables_sort_before_pagination_and_validate_columns(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let volunteer=h.id("volunteer").await;let dept=h.dept("Registration").await;
 sqlx::query("INSERT INTO audit_events(actor_user_id,action,resource_type) SELECT $1,'zz_sort_'||lpad(n::text,2,'0'),'test' FROM generate_series(1,30) n").bind(actor).execute(&h.db).await.unwrap();
 let(status,first,_)=h.request("GET","/audit-events?sort=action&order=desc&page=1&page_size=10",Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(first[0]["action"],"zz_sort_30");
 let(_,second,_)=h.request("GET","/audit-events?sort=action&order=desc&page=2&page_size=10",Some(&hr),Value::Null).await;assert_eq!(second[0]["action"],"zz_sort_20");
 assert_eq!(h.request("GET","/audit-events?sort=bad&order=asc",Some(&hr),Value::Null).await.0,StatusCode::BAD_REQUEST);
 sqlx::query("INSERT INTO users(display_name,email,status) SELECT 'Sort Person '||lpad(n::text,2,'0'),'sort-person-'||n||'@example.invalid','active' FROM generate_series(1,30) n").execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO applications(position_posting_id,applicant_user_id,status) SELECT (SELECT id FROM position_postings LIMIT 1),id,'submitted' FROM users WHERE email LIKE 'sort-person-%@example.invalid'").execute(&h.db).await.unwrap();
 let(status,first,_)=h.request("GET","/applications?sort=applicant_name&order=asc&status=submitted&page=1&page_size=10",Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(first[0]["applicant_name"],"Sort Person 01");
 let(_,second,_)=h.request("GET","/applications?sort=applicant_name&order=asc&status=submitted&page=2&page_size=10",Some(&hr),Value::Null).await;assert_eq!(second[0]["applicant_name"],"Sort Person 11");
 assert_eq!(h.request("GET","/applications?sort=bad",Some(&hr),Value::Null).await.0,StatusCode::BAD_REQUEST);
 sqlx::query("INSERT INTO volunteer_entries(volunteer_user_id,department_id,work_date,minutes_worked,work_description,status) SELECT $1,$2,current_date,n,'Sort fixture','draft' FROM generate_series(1,30) n").bind(volunteer).bind(dept).execute(&h.db).await.unwrap();
 let(status,first,_)=h.request("GET","/volunteer/entries?sort=minutes_worked&order=asc&page=1&page_size=10",Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(first[0]["minutes_worked"],1);
 let(_,second,_)=h.request("GET","/volunteer/entries?sort=minutes_worked&order=asc&page=2&page_size=10",Some(&hr),Value::Null).await;assert_eq!(second[0]["minutes_worked"],11);
 assert_eq!(h.request("GET","/volunteer/entries?sort=bad",Some(&hr),Value::Null).await.0,StatusCode::BAD_REQUEST);
 sqlx::query("INSERT INTO bulk_change_jobs(creator_user_id,requested_filter_snapshot_json,target_user_ids_json,operation_json,preview_count,status) SELECT $1,'{}','[]',jsonb_build_object('field','status','value','active'),n,'previewed' FROM generate_series(1,30) n").bind(actor).execute(&h.db).await.unwrap();
 let(status,jobs,_)=h.request("GET","/bulk-changes?sort=preview_count&order=desc&page=2&page_size=10",Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(jobs[0]["preview_count"],20);
 assert_eq!(h.request("GET","/bulk-changes?sort=bad",Some(&hr),Value::Null).await.0,StatusCode::BAD_REQUEST);
 sqlx::query("INSERT INTO users(display_name,email,status) SELECT 'ZZ Compliance '||lpad(n::text,2,'0'),'sort-compliance-'||n||'@example.invalid','active' FROM generate_series(1,30) n").execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id) SELECT '00000000-0000-4000-8000-000000000001',id FROM users WHERE email LIKE 'sort-compliance-%@example.invalid'").execute(&h.db).await.unwrap();
 let(status,compliance,_)=h.request("GET","/terms/compliance?sort=display_name&order=desc&page=2&page_size=10",Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{compliance}");assert_eq!(compliance[0]["display_name"],"ZZ Compliance 20");
 assert_eq!(h.request("GET","/terms/compliance?sort=bad",Some(&hr),Value::Null).await.0,StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_hr_ordinary_access_follows_rank_thresholds(db: PgPool) {
 let h=Harness::new(db).await; let base=h.login().await; let hr_id=h.id("hr").await;
 let workspace=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let rank:i32=sqlx::query_scalar("SELECT l.rank FROM workspace_memberships m JOIN personnel_levels l ON l.id=m.personnel_level_id WHERE m.workspace_id=$1 AND m.user_id=$2").bind(workspace).bind(hr_id).fetch_one(&h.db).await.unwrap();assert!(rank>=35);
 let allowed=||sqlx::query_scalar::<_,bool>("SELECT has_workspace_permission($1,$2,'people.bulk_update',NULL)").bind(hr_id).bind(workspace).fetch_one(&h.db);
 assert!(allowed().await.unwrap());
 sqlx::query("UPDATE workspace_permission_thresholds SET minimum_rank=40 WHERE workspace_id=$1 AND permission='people.bulk_update'").bind(workspace).execute(&h.db).await.unwrap();
 assert!(!allowed().await.unwrap());
 let can_manage:bool=sqlx::query_scalar("SELECT has_workspace_permission($1,$2,'workspace.roles.manage',NULL)").bind(hr_id).bind(workspace).fetch_one(&h.db).await.unwrap();assert!(can_manage);
 assert_eq!(h.request("GET","/bulk-changes",Some(&base),Value::Null).await.0,StatusCode::FORBIDDEN);
 let other=h.id("staff").await;
 let sys_session=h.switch(&base,"sys").await;
 assert_eq!(h.request("PUT","/permission-thresholds",Some(&sys_session),json!({"permission":"people.bulk_update","minimum_rank":null})).await.0,StatusCode::OK);
 sqlx::query("UPDATE workspace_memberships SET role='hr' WHERE workspace_id=$1 AND user_id=$2").bind(workspace).bind(other).execute(&h.db).await.unwrap();
 sqlx::raw_sql(include_str!("../fixtures/demo_rank_permissions.sql")).execute(&h.db).await.unwrap();
 assert!(!allowed().await.unwrap());
}

#[sqlx::test(migrations="./migrations")]
async fn ordinary_individual_grants_are_rejected_for_system_administrators(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let sys=h.switch(&hr,"sys").await;
 let target=h.id("staff").await;
 let (status,_,_)=h.request("POST","/permission-grants",Some(&sys),json!({"user_id":target,"permission":"people.edit","scope_type":"global","scope_id":null})).await;
 assert_eq!(status,StatusCode::BAD_REQUEST);
 let allowed:bool=sqlx::query_scalar("SELECT has_workspace_permission($1,'00000000-0000-4000-8000-000000000001','people.edit',NULL)").bind(target).fetch_one(&h.db).await.unwrap();
 assert!(!allowed);
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_permission_settings_do_not_cross_boundaries_or_grant_system_access(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let sys=h.switch(&hr,"sys").await;let staff=h.id("staff").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let (status,new_level)=h.request_in_workspace("POST","/levels",&sys,&ws.to_string(),json!({"label":"Lead","slug":"lead","rank":100})).await;assert_eq!(status,StatusCode::OK,"{new_level}");
 let level:Uuid=new_level["id"].as_str().unwrap().parse().unwrap();
 let position:Uuid=sqlx::query_scalar("INSERT INTO position_levels(workspace_id,label) VALUES($1,'Coordinator') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("PATCH",&format!("/position-levels/{position}"),&sys,&ws.to_string(),json!({"personnel_level_id":level})).await.0,StatusCode::OK);
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id) VALUES($1,$2,$3)").bind(ws).bind(staff).bind(level).execute(&h.db).await.unwrap();
 let (status,_)=h.request_in_workspace("PUT","/permission-thresholds",&sys,&ws.to_string(),json!({"permission":"audit.read","minimum_rank":50})).await;assert_eq!(status,StatusCode::OK);
 let allowed:bool=sqlx::query_scalar("SELECT has_workspace_permission($1,$2,'audit.read',NULL)").bind(staff).bind(ws).fetch_one(&h.db).await.unwrap();assert!(allowed);
 let allowed:bool=sqlx::query_scalar("SELECT has_workspace_permission($1,$2,'settings.manage',NULL)").bind(staff).bind(ws).fetch_one(&h.db).await.unwrap();assert!(!allowed);
 sqlx::query("INSERT INTO permission_grants(workspace_id,user_id,permission,scope_type) VALUES($1,$2,'settings.manage','global')").bind(ws).bind(staff).execute(&h.db).await.unwrap();
 let base=h.login().await;let staff_session=h.switch(&base,"staff").await;let(status,identity)=h.request_in_workspace("GET","/auth/me",&staff_session,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(!identity["grants"].as_array().unwrap().iter().any(|grant|grant["permission"]=="settings.manage"));
 assert_eq!(h.request_in_workspace("GET","/permission-grants",&staff_session,&ws.to_string(),Value::Null).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request_in_workspace("PUT","/permission-thresholds",&sys,&ws.to_string(),json!({"permission":"settings.manage","minimum_rank":50})).await.0,StatusCode::OK);
 let allowed:bool=sqlx::query_scalar("SELECT has_workspace_permission($1,$2,'settings.manage',NULL)").bind(staff).bind(ws).fetch_one(&h.db).await.unwrap();assert!(allowed);
 let hr_id=h.id("hr").await; let other=h.id("staff2").await;
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(ws).bind(hr_id).bind(other).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("PATCH",&format!("/users/{other}"),&hr,&ws.to_string(),json!({"personnel_level_id":level})).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request_in_workspace("PUT",&format!("/workspaces/{ws}/members/{other}"),&hr,&ws.to_string(),json!({"status":"active","personnel_level_id":level,"volunteer_eligible":false})).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request_in_workspace("POST","/bulk-changes/preview",&hr,&ws.to_string(),json!({"user_ids":[other],"operation":{"field":"personnel_level_id","value":level}})).await.0,StatusCode::FORBIDDEN);
 let(status,identity)=h.request_in_workspace("GET","/auth/me",&staff_session,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(!identity["user"]["is_system_admin"].as_bool().unwrap());
 assert_eq!(h.request_in_workspace("PUT","/permission-thresholds",&staff_session,&ws.to_string(),json!({"permission":"settings.manage","minimum_rank":1})).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request_in_workspace("PUT","/permission-thresholds",&sys,&ws.to_string(),json!({"permission":"settings.manage","minimum_rank":null})).await.0,StatusCode::OK);
 let (status,_)=h.request_in_workspace("POST","/permission-grants",&sys,&ws.to_string(),json!({"user_id":staff,"permission":"requests.send","scope_type":"global","scope_id":null})).await;assert_eq!(status,StatusCode::BAD_REQUEST);
 let allowed:bool=sqlx::query_scalar("SELECT has_workspace_permission($1,$2,'audit.read',NULL)").bind(staff).bind(Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap()).fetch_one(&h.db).await.unwrap();assert!(!allowed);
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_team_management_keeps_departments_separate(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let hr_id=h.id("hr").await;let staff=h.id("staff").await;let outsider=h.id("staff2").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(ws).bind(hr_id).bind(staff).execute(&h.db).await.unwrap();
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'lead','Lead',20) RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 sqlx::query("UPDATE workspace_memberships SET personnel_level_id=$3 WHERE workspace_id=$1 AND user_id=$2").bind(ws).bind(staff).bind(level).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'people.read',20),($1,'people.edit',20) ON CONFLICT(workspace_id,permission) DO UPDATE SET minimum_rank=EXCLUDED.minimum_rank").bind(ws).execute(&h.db).await.unwrap();
 let dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'Gaming','gaming') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO user_departments(workspace_id,user_id,department_id) VALUES($1,$2,$3)").bind(ws).bind(staff).bind(dept).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("PATCH",&format!("/departments/{dept}"),&hr,&ws.to_string(),json!({"lead_user_id":outsider})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/departments/{dept}"),&hr,&ws.to_string(),json!({"lead_user_id":staff})).await.0,StatusCode::OK);
 let base=h.login().await;let lead=h.switch(&base,"staff").await;
 let(status,members)=h.request_in_workspace("GET",&format!("/departments/{dept}/members"),&lead,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(members.as_array().unwrap().len(),1);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/departments/{dept}/members/{staff}"),&lead,&ws.to_string(),json!({"membership_status":"inactive"})).await.0,StatusCode::OK);
 assert_eq!(h.request_in_workspace("GET",&format!("/departments/{dept}/members"),&lead,&ws.to_string(),Value::Null).await.0,StatusCode::OK);
 sqlx::query("DELETE FROM workspace_permission_thresholds WHERE workspace_id=$1 AND permission='people.read'").bind(ws).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("GET",&format!("/departments/{dept}/members"),&lead,&ws.to_string(),Value::Null).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("GET",&format!("/departments/{dept}/members"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 let fwa_dept=h.dept("Registration").await;assert_eq!(h.request_in_workspace("PATCH",&format!("/departments/{fwa_dept}"),&hr,&ws.to_string(),json!({"name":"Wrong"})).await.0,StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations="./migrations")]
async fn selected_bulk_profile_updates_are_scoped_and_validated(db: PgPool) {
 let h=Harness::new(db).await; let hr=h.login().await; let person=h.id("staff").await;
 let (status,field,_)=h.request("POST","/profile-fields",Some(&hr),json!({"key":"bulk_choice","label":"Bulk choice","type":"single_select","choices":["A","B"],"visibility":"personnel"})).await; assert_eq!(status,StatusCode::OK,"{field}");
 let operation=json!({"field":"profile_field","field_id":field["id"],"value":"B"});
 let (status,preview,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"user_ids":[person],"operation":operation})).await; assert_eq!(status,StatusCode::OK,"{preview}"); assert_eq!(preview["count"],1);
 let(status,result,_)=h.request("POST","/bulk-changes/execute",Some(&hr),json!({"preview_id":preview["id"],"confirmed":true})).await; assert_eq!(status,StatusCode::OK,"{result}"); assert_eq!(result["results"][0]["status"],"updated");
 let value:Value=sqlx::query_scalar("SELECT value_json FROM profile_field_values WHERE user_id=$1 AND definition_id=$2").bind(person).bind(Uuid::parse_str(field["id"].as_str().unwrap()).unwrap()).fetch_one(&h.db).await.unwrap(); assert_eq!(value,"B");
 let(status,_,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"user_ids":[person],"operation":{"field":"profile_field","field_id":field["id"],"value":"invalid"}})).await; assert_eq!(status,StatusCode::BAD_REQUEST);
 let(status,_,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"user_ids":[person,person],"operation":operation})).await; assert_eq!(status,StatusCode::BAD_REQUEST);
 let(status,_,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"user_ids":[Uuid::new_v4()],"operation":operation})).await; assert_eq!(status,StatusCode::NOT_FOUND);
 let department=h.dept("Registration").await;
 let(status,preview,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"user_ids":[person],"operation":{"field":"primary_department_id","value":department}})).await; assert_eq!(status,StatusCode::OK,"{preview}");
 let(status,result,_)=h.request("POST","/bulk-changes/execute",Some(&hr),json!({"preview_id":preview["id"],"confirmed":true})).await; assert_eq!(status,StatusCode::OK,"{result}"); assert_eq!(result["results"][0]["status"],"updated");
 let actual:Uuid=sqlx::query_scalar("SELECT primary_department_id FROM workspace_memberships WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1").bind(person).fetch_one(&h.db).await.unwrap(); assert_eq!(actual,department);
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_lists_and_bulk_actions_keep_shared_people_separate(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let staff=h.id("staff").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(ws).bind(actor).bind(staff).execute(&h.db).await.unwrap();
 let name:String=sqlx::query_scalar("SELECT display_name FROM users WHERE id=$1").bind(staff).fetch_one(&h.db).await.unwrap();
 let filter=json!({"op":"eq","field":"display_name","value":name});
 let(status,list)=h.request_in_workspace("POST","/saved-lists",&hr,&ws.to_string(),json!({"name":"NYFF people","filter_ast_json":filter})).await;assert_eq!(status,StatusCode::OK,"{list}");let list_id=list["id"].as_str().unwrap();
 assert_eq!(h.request("GET",&format!("/saved-lists/{list_id}"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 let(status,run)=h.request_in_workspace("POST",&format!("/saved-lists/{list_id}/run"),&hr,&ws.to_string(),json!({})).await;assert_eq!(status,StatusCode::OK);assert_eq!(run["total"],1);
 let(status,preview)=h.request_in_workspace("POST","/bulk-changes/preview",&hr,&ws.to_string(),json!({"filter":filter,"operation":{"field":"status","value":"inactive"}})).await;assert_eq!(status,StatusCode::OK,"{preview}");assert_eq!(preview["count"],1);
 assert_eq!(h.request("POST","/bulk-changes/execute",Some(&hr),json!({"preview_id":preview["id"],"confirmed":true})).await.0,StatusCode::NOT_FOUND);
 let(status,result)=h.request_in_workspace("POST","/bulk-changes/execute",&hr,&ws.to_string(),json!({"preview_id":preview["id"],"confirmed":true})).await;assert_eq!(status,StatusCode::OK,"{result}");assert_eq!(result["status"],"completed");
 let statuses:Vec<String>=sqlx::query_scalar("SELECT status FROM workspace_memberships WHERE user_id=$1 AND workspace_id='00000000-0000-4000-8000-000000000001'").bind(staff).fetch_all(&h.db).await.unwrap();assert_eq!(statuses,vec!["active"]);
 let identity:String=sqlx::query_scalar("SELECT status FROM users WHERE id=$1").bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(identity,"active");
 let nyff:String=sqlx::query_scalar("SELECT status FROM workspace_memberships WHERE user_id=$1 AND workspace_id=$2").bind(staff).bind(ws).fetch_one(&h.db).await.unwrap();assert_eq!(nyff,"inactive");
 let(_,preview)=h.request_in_workspace("POST","/bulk-changes/preview",&hr,&ws.to_string(),json!({"filter":filter,"operation":{"field":"status","value":"active"}})).await;
 sqlx::query("UPDATE workspace_memberships SET status='former' WHERE workspace_id=$1 AND user_id=$2").bind(ws).bind(staff).execute(&h.db).await.unwrap();
 let(_,result)=h.request_in_workspace("POST","/bulk-changes/execute",&hr,&ws.to_string(),json!({"preview_id":preview["id"],"confirmed":true})).await;assert_eq!(result["status"],"partially_failed");assert_eq!(result["results"][0]["status"],"conflict");
 let(_,fwa_preview,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"filter":filter,"operation":{"field":"status","value":"inactive"}})).await;
 let(status,result,_)=h.request("POST","/bulk-changes/execute",Some(&hr),json!({"preview_id":fwa_preview["id"],"confirmed":true})).await;assert_eq!(status,StatusCode::OK,"{result}");assert_eq!(result["status"],"completed");
 let nyff:String=sqlx::query_scalar("SELECT status FROM workspace_memberships WHERE user_id=$1 AND workspace_id=$2").bind(staff).bind(ws).fetch_one(&h.db).await.unwrap();assert_eq!(nyff,"former");
 let identity:String=sqlx::query_scalar("SELECT status FROM users WHERE id=$1").bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(identity,"active");
}

#[sqlx::test(migrations="./migrations")]
async fn legacy_volunteer_views_and_approvals_do_not_reach_other_workspaces(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let person=h.id("volunteer").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'NYFF-only gaming','nyff-gaming') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,volunteer_eligible) VALUES($1,$2,true)").bind(ws).bind(person).execute(&h.db).await.unwrap();
 let entry:Uuid=sqlx::query_scalar("INSERT INTO volunteer_entries(workspace_id,volunteer_user_id,department_id,work_date,minutes_worked,work_description,status,submitted_at) VALUES($1,$2,$3,current_date,60,'NYFF-only work','submitted',now()) RETURNING id").bind(ws).bind(person).bind(dept).fetch_one(&h.db).await.unwrap();
 let(_,entries,_)=h.request("GET","/volunteer/entries",Some(&hr),Value::Null).await;assert!(!entries.to_string().contains(&entry.to_string()));
 assert_eq!(h.request("GET",&format!("/volunteer/entries/{entry}"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request("POST","/volunteer/manual-decisions",Some(&hr),json!({"entry_id":entry,"decision":"approve","note":"","idempotency_key":Uuid::new_v4()})).await.0,StatusCode::NOT_FOUND);
 let volunteer=h.switch(&hr,"volunteer").await;assert_eq!(h.request("POST",&format!("/volunteer/entries/{entry}/approval-qr"),Some(&volunteer),json!({})).await.0,StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations="./migrations")]
async fn volunteer_hours_and_qr_approvals_stay_with_their_workspace(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let volunteer_id=h.id("volunteer").await;let staff_id=h.id("staff").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'staff','Staff',10) RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 let dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'NYFF gaming','gaming') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role,volunteer_eligible,personnel_level_id) VALUES($1,$2,'hr',false,NULL),($1,$3,'member',true,NULL),($1,$4,'member',false,$5)").bind(ws).bind(actor).bind(volunteer_id).bind(staff_id).bind(level).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'volunteer.time.approve',10) ON CONFLICT(workspace_id,permission) DO UPDATE SET minimum_rank=EXCLUDED.minimum_rank").bind(ws).execute(&h.db).await.unwrap();
 let base=h.login().await;let volunteer=h.switch(&base,"volunteer").await;let base=h.login().await;let staff=h.switch(&base,"staff").await;
 let body=json!({"department_id":dept,"work_date":chrono::Utc::now().date_naive(),"minutes_worked":90,"work_description":"Helped in gaming"});
 assert_eq!(h.request_in_workspace("POST","/volunteer/entries",&staff,&ws.to_string(),body.clone()).await.0,StatusCode::BAD_REQUEST);
 let(status,created)=h.request_in_workspace("POST","/volunteer/entries",&volunteer,&ws.to_string(),body).await;assert_eq!(status,StatusCode::OK,"{created}");let id=created["id"].as_str().unwrap();
 assert_eq!(h.request("GET",&format!("/volunteer/entries/{id}"),Some(&volunteer),Value::Null).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("POST",&format!("/volunteer/entries/{id}/submit"),&volunteer,&ws.to_string(),json!({})).await.0,StatusCode::OK);
 let(status,qr)=h.request_in_workspace("POST",&format!("/volunteer/entries/{id}/approval-qr"),&volunteer,&ws.to_string(),json!({})).await;assert_eq!(status,StatusCode::OK,"{qr}");
 let url=reqwest::Url::parse(qr["url"].as_str().unwrap()).unwrap();let token=url.query_pairs().find(|(key,_)|key=="t").unwrap().1.into_owned();assert_eq!(url.query_pairs().find(|(key,_)|key=="workspace").unwrap().1,ws.to_string());
 sqlx::query("DELETE FROM workspace_permission_thresholds WHERE workspace_id=$1 AND permission='volunteer.time.approve'").bind(ws).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("GET",&format!("/volunteer/approval-preview?token={token}"),&staff,&ws.to_string(),Value::Null).await.0,StatusCode::FORBIDDEN);
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'volunteer.time.approve',10)").bind(ws).execute(&h.db).await.unwrap();
 assert_eq!(h.request("GET",&format!("/volunteer/approval-preview?token={token}"),Some(&staff),Value::Null).await.0,StatusCode::CONFLICT);
 assert_eq!(h.request_in_workspace("GET",&format!("/volunteer/approval-preview?token={token}"),&staff,&ws.to_string(),Value::Null).await.0,StatusCode::OK);
 assert_eq!(h.request_in_workspace("GET",&format!("/volunteer/approval-preview?token={token}"),&volunteer,&ws.to_string(),Value::Null).await.0,StatusCode::FORBIDDEN);
 let decision=json!({"token":token,"decision":"approve","note":"","idempotency_key":Uuid::new_v4()});
 sqlx::query("UPDATE workspace_memberships SET status='inactive' WHERE workspace_id=$1 AND user_id=$2").bind(ws).bind(staff_id).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("POST","/volunteer/approval-decisions",&staff,&ws.to_string(),decision.clone()).await.0,StatusCode::FORBIDDEN);
 sqlx::query("UPDATE workspace_memberships SET status='active' WHERE workspace_id=$1 AND user_id=$2").bind(ws).bind(staff_id).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("POST","/volunteer/approval-decisions",&staff,&ws.to_string(),decision.clone()).await.0,StatusCode::OK);
 let(status,replay)=h.request_in_workspace("POST","/volunteer/approval-decisions",&staff,&ws.to_string(),decision).await;assert_eq!(status,StatusCode::OK);assert_eq!(replay["replayed"],true);
 let(_,nyff)=h.request_in_workspace("GET","/volunteer/reports/hours",&hr,&ws.to_string(),Value::Null).await;assert!(nyff.to_string().contains("NYFF gaming"));
 let(_,fwa,_)=h.request("GET","/volunteer/reports/hours",Some(&hr),Value::Null).await;assert!(!fwa.to_string().contains("NYFF gaming"));
 let audit:Uuid=sqlx::query_scalar("SELECT workspace_id FROM audit_events WHERE action='volunteer.approved' AND resource_id=$1::uuid ORDER BY created_at DESC LIMIT 1").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(audit,ws);
 assert_eq!(h.request_in_workspace("POST",&format!("/volunteer/entries/{id}/reopen"),&hr,&ws.to_string(),json!({"reason":"Correct the duration"})).await.0,StatusCode::OK);
 let correction=json!({"department_id":dept,"work_date":chrono::Utc::now().date_naive(),"minutes_worked":120,"work_description":"Helped at the gaming desk"});
 assert_eq!(h.request_in_workspace("PATCH",&format!("/volunteer/entries/{id}"),&volunteer,&ws.to_string(),correction).await.0,StatusCode::OK);
 assert_eq!(h.request_in_workspace("POST",&format!("/volunteer/entries/{id}/submit"),&volunteer,&ws.to_string(),json!({})).await.0,StatusCode::OK);
 let manual=json!({"entry_id":id,"decision":"approve","note":"","idempotency_key":Uuid::new_v4()});
 assert_eq!(h.request_in_workspace("POST","/volunteer/manual-decisions",&staff,&ws.to_string(),manual.clone()).await.0,StatusCode::OK);
 let(status,replay)=h.request_in_workspace("POST","/volunteer/manual-decisions",&staff,&ws.to_string(),manual).await;assert_eq!(status,StatusCode::OK);assert_eq!(replay["replayed"],true);
 let adjustments:i64=sqlx::query_scalar("SELECT count(*) FROM volunteer_adjustments WHERE entry_id=$1::uuid").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(adjustments,1);
}

#[sqlx::test(migrations="./migrations")]
async fn service_years_follow_active_team_membership_in_each_workspace(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let person=h.id("staff").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'NYFF gaming','gaming') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(ws).bind(actor).bind(person).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO user_departments(workspace_id,user_id,department_id,membership_status) VALUES($1,$2,$3,'inactive')").bind(ws).bind(person).bind(dept).execute(&h.db).await.unwrap();
 let path=format!("/users/{person}/service-years/2025");
 assert_eq!(h.request_in_workspace("PUT",&path,&hr,&ws.to_string(),json!({"verification_status":"verified"})).await.0,StatusCode::BAD_REQUEST);
 sqlx::query("UPDATE user_departments SET membership_status='active' WHERE workspace_id=$1 AND user_id=$2 AND department_id=$3").bind(ws).bind(person).bind(dept).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("PUT",&path,&hr,&ws.to_string(),json!({"verification_status":"verified"})).await.0,StatusCode::OK);
 let(_,nyff)=h.request_in_workspace("GET",&format!("/users/{person}"),&hr,&ws.to_string(),Value::Null).await;assert_eq!(nyff["service_years"],json!([2025]));
 let(_,fwa,_)=h.request("GET",&format!("/users/{person}"),Some(&hr),Value::Null).await;assert_eq!(fwa["service_years"],json!([2021,2023,2025]));
 let(_,filtered)=h.request_in_workspace("GET","/users?year=2021",&hr,&ws.to_string(),Value::Null).await;assert!(!filtered["items"].as_array().unwrap().iter().any(|item|item["id"]==person.to_string()));
 assert_eq!(h.request_in_workspace("DELETE",&path,&hr,&ws.to_string(),Value::Null).await.0,StatusCode::OK);
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM user_service_years WHERE user_id=$1 AND year=2025 AND workspace_id='00000000-0000-4000-8000-000000000001'").bind(person).fetch_one(&h.db).await.unwrap();assert_eq!(count,1);
}

#[sqlx::test(migrations="./migrations")]
async fn policies_and_signatures_are_scoped_to_the_selected_workspace(db: PgPool) {
 let h=Harness::new(db).await;
 let hr=h.login().await;
 let second:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let hr_id=h.id("hr").await;
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr')").bind(second).bind(hr_id).execute(&h.db).await.unwrap();
 let workspace=second.to_string();
 let fields=json!([{"key":"comment","label":"Comment","type":"text","required":false}]);
 let (status, created)=h.request_in_workspace("POST","/terms",&hr,&workspace,json!({"title":"NYFF-only policy","audience":"all","body_markdown":"Read this policy","fields":fields})).await;
 assert_eq!(status,StatusCode::OK,"{created}");
 let term=created["id"].as_str().unwrap();
 let version=created["version_id"].as_str().unwrap();
 assert_eq!(h.request("POST",&format!("/terms/{term}/publish"),Some(&hr),json!({"version_id":version})).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("POST",&format!("/terms/{term}/publish"),&hr,&workspace,json!({"version_id":version})).await.0,StatusCode::OK);
 let (status,draft)=h.request_in_workspace("POST",&format!("/terms/{term}/versions"),&hr,&workspace,json!({"body_markdown":"Updated policy"})).await;
 assert_eq!(status,StatusCode::OK,"{draft}");
 let draft_id:Uuid=draft["id"].as_str().unwrap().parse().unwrap();
 let draft_fields:Value=sqlx::query_scalar("SELECT form_schema_json FROM term_versions WHERE id=$1").bind(draft_id).fetch_one(&h.db).await.unwrap();
 assert_eq!(draft_fields[0]["key"],"comment");
 let (_, scoped)=h.request_in_workspace("GET","/terms",&hr,&workspace,Value::Null).await;
 assert_eq!(scoped.as_array().unwrap().len(),1);
 assert_eq!(scoped[0]["id"],term);
 let (_, default, _)=h.request("GET","/terms",Some(&hr),Value::Null).await;
 assert!(!default.as_array().unwrap().iter().any(|p|p["id"]==term));
 let (_, applicable)=h.request_in_workspace("GET","/terms/applicable",&hr,&workspace,Value::Null).await;
 assert_eq!(applicable.as_array().unwrap().len(),1);
 let signature=json!({"typed_name":"Juniper Fox","consent":true,"answers":{},"signature_svg":"<svg><path d=\"M 0,0 L 1,1\"/></svg>"});
 assert_eq!(h.request("POST",&format!("/term-versions/{version}/sign"),Some(&hr),signature.clone()).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("POST",&format!("/term-versions/{version}/sign"),&hr,&workspace,signature).await.0,StatusCode::OK);
 let (_, compliance)=h.request_in_workspace("GET","/terms/compliance",&hr,&workspace,Value::Null).await;
 assert_eq!(compliance.as_array().unwrap().len(),1);
 assert_eq!(compliance[0]["user_id"],hr_id.to_string());
 let (_, export, _)=h.request("GET",&format!("/users/{hr_id}/export"),Some(&hr),Value::Null).await;
 assert!(!export.to_string().contains("NYFF-only policy"));
 let (_, audit, _)=h.request("GET","/audit-events",Some(&hr),Value::Null).await;
 assert!(!audit.as_array().unwrap().iter().any(|entry|entry["resource_id"]==term));
 let (_, default_dashboard, _)=h.request("GET","/dashboard",Some(&hr),Value::Null).await;
 assert_eq!(default_dashboard["counts"]["pending_terms"],json!(1));
 let (status,nyff_dashboard)=h.request_in_workspace("GET","/dashboard",&hr,&workspace,Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{nyff_dashboard}");assert_eq!(nyff_dashboard["counts"]["pending_terms"],json!(0));assert_eq!(nyff_dashboard["counts"]["people"],json!(1));
 let (_,nyff_audit)=h.request_in_workspace("GET","/audit-events",&hr,&workspace,Value::Null).await;
 assert!(nyff_audit.as_array().unwrap().iter().any(|entry|entry["resource_id"]==term));
 let other=h.switch(&hr,"staff").await;
 assert_eq!(h.request_in_workspace("GET","/terms/applicable",&other,&workspace,Value::Null).await.0,StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_copy_and_sharing_api_require_hr_in_both_workspaces(db: PgPool) {
 let h=Harness::new(db).await;
 let hr=h.login().await;
 let first=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let second:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let hr_id=h.id("hr").await;
 let person=h.id("staff").await;
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'member')").bind(second).bind(hr_id).execute(&h.db).await.unwrap();
 let (term,version):(Uuid,Uuid)=sqlx::query_as("SELECT t.id,v.id FROM terms t JOIN term_versions v ON v.term_id=t.id LIMIT 1").fetch_one(&h.db).await.unwrap();
 let policy_path=format!("/workspaces/{second}/policies/copy");
 let policy=json!({"source_workspace_id":first,"term_id":term,"version_id":version});
 assert_eq!(h.request("POST",&policy_path,Some(&hr),policy.clone()).await.0,StatusCode::FORBIDDEN);
 sqlx::query("UPDATE workspace_memberships SET role='hr' WHERE workspace_id=$1 AND user_id=$2").bind(second).bind(hr_id).execute(&h.db).await.unwrap();
 let old_event:Uuid=sqlx::query_scalar("INSERT INTO event_editions(name,year,active) VALUES('Previous FWA',2020,false) RETURNING id").fetch_one(&h.db).await.unwrap();
 let (status,events,_)=h.request("GET",&format!("/workspaces/{first}/events"),Some(&hr),Value::Null).await;
 assert_eq!(status,StatusCode::OK);assert!(events.as_array().unwrap().iter().any(|event|event["id"]==old_event.to_string()));
 let (status,copied,_)=h.request("POST",&policy_path,Some(&hr),policy).await;
 assert_eq!(status,StatusCode::OK,"{copied}");
 let new_term:Uuid=copied["id"].as_str().unwrap().parse().unwrap();
 let unpublished:bool=sqlx::query_scalar("SELECT v.published_at IS NULL FROM term_versions v JOIN terms t ON t.id=v.term_id WHERE t.id=$1 AND t.workspace_id=$2").bind(new_term).bind(second).fetch_one(&h.db).await.unwrap();
 assert!(unpublished);
 let share_path=format!("/workspaces/{second}/people/share");
 let share=json!({"source_workspace_id":first,"user_id":person});
 assert_eq!(h.request("POST",&share_path,Some(&hr),share.clone()).await.1["added"],true);
 assert_eq!(h.request("POST",&share_path,Some(&hr),share).await.1["added"],false);
 let role_path=format!("/workspaces/{second}/members/{person}/role");
 assert_eq!(h.request("PUT",&role_path,Some(&hr),json!({"role":"sys"})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PUT",&role_path,Some(&hr),json!({"role":"hr"})).await.0,StatusCode::OK);
 let source_event:Uuid=sqlx::query_scalar("SELECT id FROM event_editions WHERE active LIMIT 1").fetch_one(&h.db).await.unwrap();
 let source_dept=h.dept("Registration").await;
 let target_event:Uuid=sqlx::query_scalar("INSERT INTO event_editions(workspace_id,name,year) VALUES($1,'NYFF',2027) RETURNING id").bind(second).fetch_one(&h.db).await.unwrap();
 let target_dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'Gaming','gaming') RETURNING id").bind(second).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO event_shifts(event_edition_id,department_id,title,starts_at,ends_at,slots,created_by_user_id) VALUES($1,$2,'Welcome',now(),now()+interval '1 hour',2,$3)").bind(source_event).bind(source_dept).bind(hr_id).execute(&h.db).await.unwrap();
 let path=format!("/workspaces/{second}/schedules/copy");
 let mut mapping=serde_json::Map::new();mapping.insert(source_dept.to_string(),target_dept.to_string().into());
 let (status,copy,_)=h.request("POST",&path,Some(&hr),json!({"source_workspace_id":first,"source_event_id":source_event,"target_event_id":target_event,"department_map":mapping})).await;
 assert_eq!(status,StatusCode::OK,"{copy}");assert_eq!(copy["shifts"],1);
 let lead=h.switch(&hr,"lead").await;
 assert_eq!(h.request("POST",&share_path,Some(&lead),json!({"source_workspace_id":first,"user_id":h.id("staff2").await})).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("GET",&format!("/workspaces/{first}/events"),Some(&lead),Value::Null).await.0,StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_membership_management_preserves_other_workspace_data(db: PgPool) {
 let h=Harness::new(db).await;
 let hr=h.login().await;
 let workspace:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let hr_id=h.id("hr").await;
 let person=h.id("staff").await;
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(workspace).bind(hr_id).bind(person).execute(&h.db).await.unwrap();
 let dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'Gaming','gaming') RETURNING id").bind(workspace).fetch_one(&h.db).await.unwrap();
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'staff','Staff',10) RETURNING id").bind(workspace).fetch_one(&h.db).await.unwrap();
 let original_dept=h.dept("Registration").await;
 let path=format!("/workspaces/{workspace}/members/{person}");
 let (status,members,_)=h.request("GET",&format!("/workspaces/{workspace}/members"),Some(&hr),Value::Null).await;
 assert_eq!(status,StatusCode::OK);assert_eq!(members.as_array().unwrap().len(),2);
 assert_eq!(h.request("PUT",&path,Some(&hr),json!({"status":"active","personnel_level_id":level,"volunteer_eligible":true})).await.0,StatusCode::BAD_REQUEST);
 let original_level:Uuid=sqlx::query_scalar("SELECT personnel_level_id FROM users WHERE id=$1").bind(person).fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request("PUT",&path,Some(&hr),json!({"status":"active","personnel_level_id":original_level,"volunteer_eligible":false})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PUT",&path,Some(&hr),json!({"status":"inactive","personnel_level_id":level,"volunteer_eligible":false})).await.0,StatusCode::OK);
 let departments_path=format!("{path}/departments");
 assert_eq!(h.request("PUT",&departments_path,Some(&hr),json!({"department_ids":[original_dept],"primary_department_id":original_dept})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PUT",&departments_path,Some(&hr),json!({"department_ids":[dept,dept],"primary_department_id":dept})).await.0,StatusCode::BAD_REQUEST);
 let (status,body,_)=h.request("PUT",&departments_path,Some(&hr),json!({"department_ids":[dept],"primary_department_id":dept})).await;
 assert_eq!(status,StatusCode::OK,"{body}");
 let state:(String,Option<Uuid>,Option<Uuid>)=sqlx::query_as("SELECT status,personnel_level_id,primary_department_id FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2").bind(workspace).bind(person).fetch_one(&h.db).await.unwrap();
 assert_eq!(state,("inactive".into(),Some(level),Some(dept)));
 let other:(String,Option<Uuid>,Option<Uuid>)=sqlx::query_as("SELECT status,personnel_level_id,primary_department_id FROM workspace_memberships WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1").bind(person).fetch_one(&h.db).await.unwrap();
 assert_eq!(other,("active".into(),Some(original_level),Some(original_dept)));
 let lead=h.switch(&hr,"lead").await;
 assert_eq!(h.request("GET",&format!("/workspaces/{workspace}/members"),Some(&lead),Value::Null).await.0,StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations="./migrations")]
async fn hr_creates_a_pending_person_only_in_the_selected_workspace(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;
 let workspace:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr')").bind(workspace).bind(h.id("hr").await).execute(&h.db).await.unwrap();
 let path=format!("/workspaces/{workspace}/people");
 assert_eq!(h.request("POST",&path,Some(&hr),json!({"display_name":"New Person","email":"invalid"})).await.0,StatusCode::BAD_REQUEST);
 let (status,created,_)=h.request("POST",&path,Some(&hr),json!({"display_name":"New Person","email":"new@example.invalid"})).await;
 assert_eq!(status,StatusCode::OK,"{created}");assert_eq!(created["status"],"pending_identity");
 let id:Uuid=created["id"].as_str().unwrap().parse().unwrap();
 let memberships:Vec<(Uuid,String)>=sqlx::query_as("SELECT workspace_id,status FROM workspace_memberships WHERE user_id=$1").bind(id).fetch_all(&h.db).await.unwrap();
 assert_eq!(memberships,vec![(workspace,"pending_identity".into())]);
 assert_eq!(h.request("POST",&path,Some(&hr),json!({"display_name":"Duplicate","email":"new@example.invalid"})).await.0,StatusCode::CONFLICT);
 let (_,fwa,_)=h.request("GET","/users?q=New%20Person",Some(&hr),Value::Null).await;assert_eq!(fwa["total"],0);
 let (_,nyff)=h.request_in_workspace("GET","/users?q=New%20Person",&hr,&workspace.to_string(),Value::Null).await;assert_eq!(nyff["total"],1);
 let lead=h.switch(&hr,"lead").await;
 assert_eq!(h.request("POST",&path,Some(&lead),json!({"display_name":"No Access"})).await.0,StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations="./migrations")]
async fn people_directory_uses_membership_status_level_and_departments_in_each_workspace(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;
 let workspace:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let hr_id=h.id("hr").await;let shared=h.id("staff").await;
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'lead','NYFF Lead',20) RETURNING id").bind(workspace).fetch_one(&h.db).await.unwrap();
 let dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'NYFF Gaming','nyff-gaming') RETURNING id").bind(workspace).fetch_one(&h.db).await.unwrap();
 let other:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('NYFF Only','active') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role,status,personnel_level_id,primary_department_id) VALUES($1,$2,'hr','active',NULL,NULL),($1,$3,'member','inactive',$4,$5),($1,$6,'member','active',NULL,NULL)").bind(workspace).bind(hr_id).bind(shared).bind(level).bind(dept).bind(other).execute(&h.db).await.unwrap();
 sqlx::query("UPDATE workspace_memberships SET personnel_level_id=$3 WHERE workspace_id=$1 AND user_id=$2").bind(workspace).bind(hr_id).bind(level).execute(&h.db).await.unwrap();
 sqlx::query("UPDATE workspace_permission_thresholds SET minimum_rank=20 WHERE workspace_id=$1 AND permission='people.read'").bind(workspace).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'people.read_sensitive',20)").bind(workspace).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO user_departments(workspace_id,user_id,department_id,is_primary) VALUES($1,$2,$3,true)").bind(workspace).bind(shared).bind(dept).execute(&h.db).await.unwrap();
 let (status,nyff)=h.request_in_workspace("GET","/users",&hr,&workspace.to_string(),Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{nyff}");assert_eq!(nyff["total"],3);
 let person=nyff["items"].as_array().unwrap().iter().find(|person|person["id"]==shared.to_string()).unwrap();
 assert_eq!(person["status"],"inactive");assert_eq!(person["level"],"NYFF Lead");assert_eq!(person["department"],"NYFF Gaming");
 assert!(!person["departments"].to_string().contains("Registration"));
 let (status,profile)=h.request_in_workspace("GET",&format!("/users/{shared}"),&hr,&workspace.to_string(),Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{profile}");assert_eq!(profile["status"],"inactive");assert_eq!(profile["department"],"NYFF Gaming");assert!(profile["sensitive"].is_object());
 let (_,profile,_)=h.request("GET",&format!("/users/{shared}"),Some(&hr),Value::Null).await;
 assert_eq!(profile["status"],"active");assert_eq!(profile["department"],"Registration");assert!(profile.get("sensitive").is_none());
 let (_,fwa,_)=h.request("GET","/users?q=NYFF",Some(&hr),Value::Null).await;assert_eq!(fwa["total"],0);
 let (_,filtered)=h.request_in_workspace("GET",&format!("/users?department={}",h.dept("Registration").await),&hr,&workspace.to_string(),Value::Null).await;assert_eq!(filtered["total"],0);
 let (_,filtered)=h.request_in_workspace("GET",&format!("/users?department={dept}"),&hr,&workspace.to_string(),Value::Null).await;assert_eq!(filtered["total"],1);
 let (status,me)=h.request_in_workspace("GET","/auth/me",&hr,&workspace.to_string(),Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{me}");assert_eq!(me["workspace_id"],workspace.to_string());
 assert_eq!(me["user"]["is_system_admin"],false);
 assert!(me["grants"].as_array().unwrap().iter().any(|grant|grant["permission"]=="people.read_sensitive"));
 let (_,default_me,_)=h.request("GET","/auth/me",Some(&hr),Value::Null).await;
 assert!(!default_me["grants"].as_array().unwrap().iter().any(|grant|grant["permission"]=="people.read_sensitive"));
 let notification:Uuid=sqlx::query_scalar("INSERT INTO notifications(workspace_id,recipient_user_id,type,payload_json) VALUES($1,$2,'test','{}') RETURNING id").bind(workspace).bind(hr_id).fetch_one(&h.db).await.unwrap();
 let (_,notices)=h.request_in_workspace("GET","/notifications",&hr,&workspace.to_string(),Value::Null).await;
 assert!(notices.as_array().unwrap().iter().any(|notice|notice["id"]==notification.to_string()));
 assert_eq!(h.request("POST",&format!("/notifications/{notification}/read"),Some(&hr),json!({})).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("POST",&format!("/notifications/{notification}/read"),&hr,&workspace.to_string(),json!({})).await.0,StatusCode::OK);
 let sys=h.switch(&hr,"sys").await;
 let (status,sys_me)=h.request_in_workspace("GET","/auth/me",&sys,&workspace.to_string(),Value::Null).await;
 assert_eq!(status,StatusCode::OK,"{sys_me}");assert!(sys_me["user"]["department"].is_null());
 assert_eq!(sys_me["user"]["is_system_admin"],true);
 assert!(sys_me["grants"].as_array().unwrap().iter().any(|grant|grant["permission"]=="settings.manage"));
}

#[sqlx::test(migrations="./migrations")]
async fn workspace_organization_setup_enforces_scope_and_department_lead_membership(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;
 let workspace:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let hr_id=h.id("hr").await;let staff=h.id("staff").await;
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'staff','Staff',10) RETURNING id").bind(workspace).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id,role) VALUES($1,$2,$4,'hr'),($1,$3,$4,'member')").bind(workspace).bind(hr_id).bind(staff).bind(level).execute(&h.db).await.unwrap();
 let ws=workspace.to_string();
 let (status,division)=h.request_in_workspace("POST","/divisions",&hr,&ws,json!({"name":"Events"})).await;assert_eq!(status,StatusCode::OK,"{division}");
 let division=division["id"].as_str().unwrap();
 let invalid=json!({"name":"Gaming","slug":"gaming","division_id":division,"lead_user_id":h.id("staff2").await});
 assert_eq!(h.request_in_workspace("POST","/departments",&hr,&ws,invalid).await.0,StatusCode::BAD_REQUEST);
 let (status,department)=h.request_in_workspace("POST","/departments",&hr,&ws,json!({"name":"Gaming","slug":"gaming","division_id":division,"lead_user_id":staff})).await;assert_eq!(status,StatusCode::OK,"{department}");
 let department:Uuid=department["id"].as_str().unwrap().parse().unwrap();
 let lead_member:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_departments WHERE workspace_id=$1 AND department_id=$2 AND user_id=$3 AND ended_at IS NULL)").bind(workspace).bind(department).bind(staff).fetch_one(&h.db).await.unwrap();assert!(lead_member);
 let other_division:Uuid=sqlx::query_scalar("SELECT id FROM divisions WHERE workspace_id='00000000-0000-4000-8000-000000000001' LIMIT 1").fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("POST","/departments",&hr,&ws,json!({"name":"Invalid","slug":"invalid","division_id":other_division})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request_in_workspace("POST","/events",&hr,&ws,json!({"name":"NYFF","year":2027})).await.0,StatusCode::FORBIDDEN);
 let sys=h.switch(&hr,"sys").await;
 let(status,event)=h.request_in_workspace("POST","/events",&sys,&ws,json!({"name":"NYFF","year":2027})).await;assert_eq!(status,StatusCode::OK,"{event}");
 let event=event["id"].as_str().unwrap();
 assert_eq!(h.request("PATCH",&format!("/events/{event}"),Some(&sys),json!({"active":false})).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/events/{event}"),&sys,&ws,json!({"active":false})).await.0,StatusCode::OK);
}

#[sqlx::test(migrations="./migrations")]
async fn requests_and_notifications_are_isolated_by_workspace(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;
 let workspace:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let hr_id=h.id("hr").await;let staff=h.id("staff").await;
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($1,$3,'member')").bind(workspace).bind(hr_id).bind(staff).execute(&h.db).await.unwrap();
 assert_eq!(h.request_in_workspace("GET","/notification-preferences",&hr,&workspace.to_string(),Value::Null).await.0,StatusCode::OK);
 let preferences=json!({"request_alerts":"urgent","quiet_enabled":false,"timezone":"UTC","quiet_start":1320,"quiet_end":480});
 assert_eq!(h.request_in_workspace("PUT","/notification-preferences",&hr,&workspace.to_string(),preferences).await.0,StatusCode::OK);
 let audit_workspace:Uuid=sqlx::query_scalar("SELECT workspace_id FROM audit_events WHERE action='notifications.preferences_updated' AND actor_user_id=$1 ORDER BY created_at DESC LIMIT 1").bind(hr_id).fetch_one(&h.db).await.unwrap();assert_eq!(audit_workspace,workspace);
 assert_eq!(h.request_in_workspace("GET","/push/config",&hr,&workspace.to_string(),Value::Null).await.0,StatusCode::OK);
 let key=Uuid::new_v4();
 let body=json!({"recipient_user_id":staff,"title":"Please help","body":"A workspace request","urgency":"normal","idempotency_key":key});
 let(status,first,_)=h.request("POST","/requests",Some(&hr),body.clone()).await;assert_eq!(status,StatusCode::OK,"{first}");
 let(status,second)=h.request_in_workspace("POST","/requests",&hr,&workspace.to_string(),body.clone()).await;assert_eq!(status,StatusCode::OK,"{second}");
 assert_ne!(first["id"],second["id"]);
 let (_,replayed)=h.request_in_workspace("POST","/requests",&hr,&workspace.to_string(),body).await;assert_eq!(replayed["replayed"],true);assert_eq!(replayed["id"],second["id"]);
 let second_id=second["id"].as_str().unwrap();
 assert_eq!(h.request("GET",&format!("/requests/{second_id}"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request("GET",&format!("/requests/{second_id}/follow-up"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 let(status,_)=h.request_in_workspace("PUT",&format!("/requests/{second_id}/follow-up"),&hr,&workspace.to_string(),json!({"reminder_after_minutes":30})).await;assert_eq!(status,StatusCode::OK);
 assert_eq!(h.request_in_workspace("GET",&format!("/requests/{second_id}/follow-up"),&hr,&workspace.to_string(),Value::Null).await.0,StatusCode::OK);
 let (_,fwa,_)=h.request("GET","/requests",Some(&hr),Value::Null).await;assert!(!fwa.as_array().unwrap().iter().any(|item|item["id"]==second["id"]));
 let (_,nyff)=h.request_in_workspace("GET","/requests",&hr,&workspace.to_string(),Value::Null).await;assert!(nyff.as_array().unwrap().iter().any(|item|item["id"]==second["id"]));
 let notice_workspace:Uuid=sqlx::query_scalar("SELECT workspace_id FROM notifications WHERE payload_json->>'request_id'=$1 AND recipient_user_id=$2 LIMIT 1").bind(second_id).bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(notice_workspace,workspace);
 let notice_url:String=sqlx::query_scalar("SELECT payload_json->>'url' FROM notifications WHERE payload_json->>'request_id'=$1 AND recipient_user_id=$2 LIMIT 1").bind(second_id).bind(staff).fetch_one(&h.db).await.unwrap();assert_eq!(notice_url,format!("/requests?id={second_id}&workspace={workspace}"));
 sqlx::query("UPDATE request_follow_ups SET reminder_at=now()-interval '1 minute' WHERE request_id=$1::uuid").bind(second_id).execute(&h.db).await.unwrap();
 sqlx::query("UPDATE service_requests SET last_reminded_at=now()-interval '30 minutes' WHERE id=$1::uuid").bind(second_id).execute(&h.db).await.unwrap();
 let state=AppState::new(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(h.db.clone()),Config{dev_auth:true,origin:"http://localhost:5173".into(),bind:"127.0.0.1:3000".into(),default_user:"dev.hr@purrsonnel.local".into(),max_volunteer_minutes:960});
 purrsonnel_api::features::request_follow_up::process_due(&state).await.unwrap();
 let reminder_workspace:Uuid=sqlx::query_scalar("SELECT workspace_id FROM notifications WHERE payload_json->>'request_id'=$1 AND type='request_reminder' LIMIT 1").bind(second_id).fetch_one(&h.db).await.unwrap();assert_eq!(reminder_workspace,workspace);
 let other=h.id("staff2").await;
 let(status,_)=h.request_in_workspace("POST","/requests",&hr,&workspace.to_string(),json!({"recipient_user_id":other,"title":"No access","body":"Not a member","urgency":"normal","idempotency_key":Uuid::new_v4()})).await;assert_eq!(status,StatusCode::FORBIDDEN);
 let staff_base=h.login().await;let staff_session=h.switch(&staff_base,"staff").await;
 let(status,result)=h.request_in_workspace("POST",&format!("/requests/{second_id}/respond"),&staff_session,&workspace.to_string(),json!({"action":"accept"})).await;assert_eq!(status,StatusCode::OK,"{result}");
}

#[sqlx::test(migrations="./migrations")]
async fn legacy_directory_and_team_edits_do_not_reach_another_workspace(db: PgPool) {
 let h=Harness::new(db).await;let hr=h.login().await;
 let second:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 let other:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('NYFF private person','active') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id) VALUES($1,$2)").bind(second).bind(other).execute(&h.db).await.unwrap();
 let division:Uuid=sqlx::query_scalar("INSERT INTO divisions(workspace_id,name) VALUES($1,'NYFF division') RETURNING id").bind(second).fetch_one(&h.db).await.unwrap();
 let department:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug,lead_user_id) VALUES($1,'NYFF private team','nyff-private',$2) RETURNING id").bind(second).bind(h.id("hr").await).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO permission_grants(workspace_id,user_id,permission,scope_type) VALUES($1,$2,'people.read_sensitive','global')").bind(second).bind(h.id("hr").await).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO user_departments(workspace_id,user_id,department_id) VALUES($1,$2,$3)").bind(second).bind(h.id("staff").await).bind(department).execute(&h.db).await.unwrap();
 let (_,directory,_)=h.request("GET","/users?q=NYFF",Some(&hr),Value::Null).await;
 assert_eq!(directory["total"],0);
 let (_,me,_)=h.request("GET","/auth/me",Some(&hr),Value::Null).await;
 assert!(!me["grants"].as_array().unwrap().iter().any(|grant|grant["permission"]=="people.read_sensitive"));
 assert_eq!(h.request("GET",&format!("/users/{other}"),Some(&hr),Value::Null).await.0,StatusCode::FORBIDDEN);
 let (_,person,_)=h.request("GET",&format!("/users/{}",h.id("staff").await),Some(&hr),Value::Null).await;
 assert!(!person.to_string().contains("NYFF private team"));
 let staff=h.id("staff").await;let manager=h.id("staff2").await;
 sqlx::query("INSERT INTO manager_relationships(workspace_id,manager_user_id,direct_user_id) VALUES($1,$2,$3)").bind(second).bind(manager).bind(staff).execute(&h.db).await.unwrap();
 let (status,body,_)=h.request("PATCH",&format!("/users/{staff}"),Some(&hr),json!({"department_ids":[],"clear_manager":true})).await;assert_eq!(status,StatusCode::OK,"{body}");
 let remains:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_departments WHERE workspace_id=$1 AND user_id=$2 AND department_id=$3 AND ended_at IS NULL)").bind(second).bind(staff).bind(department).fetch_one(&h.db).await.unwrap();assert!(remains);
 let manager_remains:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM manager_relationships WHERE workspace_id=$1 AND direct_user_id=$2 AND ended_at IS NULL)").bind(second).bind(staff).fetch_one(&h.db).await.unwrap();assert!(manager_remains);
 assert_eq!(h.request("PATCH",&format!("/departments/{department}"),Some(&hr),json!({"name":"Changed"})).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("GET",&format!("/departments/{department}/members"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request("PATCH",&format!("/divisions/{division}"),Some(&hr),json!({"name":"Changed"})).await.0,StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations="./migrations")]async fn health_and_api_reference_are_available(db:PgPool){
 let h=Harness::new(db).await;
 for path in ["/health/live","/health/ready","/api-docs/openapi.json"]{
  let response=h.router.clone().oneshot(Request::builder().uri(path).header("host","localhost:5173").body(Body::empty()).unwrap()).await.unwrap();
  assert_eq!(response.status(),StatusCode::OK,"{path}");
  let bytes=response.into_body().collect().await.unwrap().to_bytes();let body:Value=serde_json::from_slice(&bytes).unwrap();
  if path=="/api-docs/openapi.json"{assert!(body["paths"]["/api/v1/schedules"]["get"].is_object());assert!(body["components"]["securitySchemes"]["csrf"].is_object());assert_eq!(body["paths"]["/api/v1/schedules/staff"]["get"]["parameters"][0]["name"],"department_id");assert!(body["paths"]["/api/v1/schedules"]["get"]["parameters"].as_array().unwrap().iter().any(|p|p["name"]=="X-Workspace-Id"));assert!(body["paths"]["/api/v1/schedules"]["post"]["requestBody"]["content"]["application/json"]["schema"]["properties"]["slots"].is_object());assert!(body["paths"]["/api/v1/workspaces"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]["items"]["properties"]["role"].is_object());assert_eq!(body["paths"]["/api/v1/profile-fields/{id}"]["patch"]["requestBody"]["content"]["application/json"]["schema"]["properties"]["show_on_people_page"]["type"],"boolean");}
  else {assert!(body["status"].is_string());}
 }
}
#[sqlx::test(migrations="./migrations")]async fn main_workspace_reads_are_online(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;
 for path in ["/dashboard","/requests","/users","/organization/tree","/schedules","/terms/applicable","/volunteer/entries","/volunteer/reports/hours","/positions","/applications","/interviews","/saved-lists","/bulk-changes","/audit-events"]{
  let(status,body,_)=h.request("GET",path,Some(&hr),Value::Null).await;
  assert_eq!(status,StatusCode::OK,"{path}: {body}");assert!(!body.is_null(),"{path} returned an empty or malformed JSON response");
 }
 let sys=h.switch(&hr,"sys").await;
 for path in ["/permission-grants","/permission-thresholds","/events","/profile-fields"]{
  let(status,body,_)=h.request("GET",path,Some(&sys),Value::Null).await;assert_eq!(status,StatusCode::OK,"{path}: {body}");assert!(!body.is_null());
 }
}
#[sqlx::test(migrations="./migrations")]async fn liveness_remains_available_when_database_is_unavailable(db:PgPool){
 let h=Harness::new(db).await;
 h.db.close().await;
 for(path,expected) in [("/health/live",StatusCode::OK),("/health/ready",StatusCode::INTERNAL_SERVER_ERROR)]{
  let response=h.router.clone().oneshot(Request::builder().uri(path).header("host","localhost:5173").body(Body::empty()).unwrap()).await.unwrap();
  assert_eq!(response.status(),expected,"{path}");
 }
}

#[sqlx::test(migrations="./migrations")]async fn auto_login_persists_and_does_not_expose_session_token(db:PgPool){let h=Harness::new(db).await;let s=h.login().await;let(status,b,_)=h.request("GET","/auth/me",Some(&s),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(b["user"]["display_name"],"Juniper Fox");assert!(b["grants"].as_array().unwrap().iter().any(|g|g["permission"]=="people.bulk_update"));assert!(!b.to_string().contains(&s.cookie));let(_,_,cookie)=h.request("POST","/auth/dev/bootstrap",Some(&s),json!({})).await;assert!(cookie.is_none());}
#[sqlx::test(migrations="./migrations")]
async fn api_reference_documents_core_payloads_and_workspace_headers(_db:PgPool){
 let doc=purrsonnel_api::openapi::document().await.0;
 let routes=include_str!("../src/app.rs").split("if s.config.dev_auth").next().unwrap();
 for section in routes.split(".route(\"").skip(1) {
  let path=section.split('"').next().unwrap();
  assert!(doc["paths"][format!("/api/v1{path}")].is_object(),"API reference is missing route {path}");
 }
 for (path,method,field) in [("/api/v1/requests","post","idempotency_key"),("/api/v1/interviews","post","scheduled_start_at"),("/api/v1/positions","post","hiring_owner_user_id"),("/api/v1/users/{id}","patch","display_name"),("/api/v1/volunteer/entries","post","work_date"),("/api/v1/term-versions/{id}/sign","post","signature_svg"),("/api/v1/bulk-changes/execute","post","confirmed")] {
  let op=&doc["paths"][path][method];
  assert!(op["requestBody"]["content"]["application/json"]["schema"]["properties"][field].is_object(),"missing {field} in {path}");
  assert!(op["parameters"].as_array().unwrap().iter().any(|p|p["name"]=="X-Workspace-Id"));
  assert_eq!(op["responses"]["400"]["content"]["application/json"]["schema"]["$ref"],"#/components/schemas/ApiError");
 }
 assert!(doc["paths"]["/api/v1/volunteer/entries/{id}/submit"]["post"].get("requestBody").is_none());
}

#[tokio::test]
async fn api_reference_covers_success_responses_and_valid_parameters() {
 let doc=purrsonnel_api::openapi::document().await.0;
 let mut missing=Vec::new();
 for (path,item) in doc["paths"].as_object().unwrap() {
  if !path.starts_with("/api/v1/") {continue;}
  for (method,op) in item.as_object().unwrap() {
   if op["responses"]["200"]["content"]["application/json"]["schema"].is_null() {missing.push(format!("{method} {path}"));}
   let mut names=std::collections::HashSet::new();
   for parameter in op["parameters"].as_array().unwrap() {
    let key=(parameter["in"].as_str().unwrap(),parameter["name"].as_str().unwrap());
    assert!(names.insert(key),"duplicate parameter {key:?} in {method} {path}");
   }
   if let Some(body)=op.get("requestBody") {
    let schema=&body["content"]["application/json"]["schema"];
    assert!(schema.get("properties").is_some() || schema.get("$ref").is_some(),"generic body in {method} {path}");
   }
  }
 }
 assert!(missing.is_empty(),"undocumented success responses: {}",missing.join(", "));
}

// Compare the documented field types with real handler responses, including
// nested references and array items. Additional server fields remain allowed.
fn assert_openapi_shape(doc:&Value, schema:&Value, value:&Value, location:&str) {
 if let Some(reference)=schema["$ref"].as_str() {
  let target=doc.pointer(reference.strip_prefix('#').unwrap()).expect("schema reference exists");
  return assert_openapi_shape(doc,target,value,location);
 }
 let matches=|kind:&str| match kind {
  "null"=>value.is_null(),"object"=>value.is_object(),"array"=>value.is_array(),
  "string"=>value.is_string(),"integer"=>value.is_i64()||value.is_u64(),
  "number"=>value.is_number(),"boolean"=>value.is_boolean(),_=>false,
 };
 if let Some(kind)=schema["type"].as_str(){assert!(matches(kind),"{location}: expected {kind}, received {value}");}
 if let Some(kinds)=schema["type"].as_array(){assert!(kinds.iter().any(|kind|kind.as_str().is_some_and(matches)),"{location}: incompatible value {value}");}
 if let Some(required)=schema["required"].as_array(){for name in required {let name=name.as_str().unwrap();assert!(value.get(name).is_some(),"{location}: missing {name}");}}
 if let (Some(properties),Some(object))=(schema["properties"].as_object(),value.as_object()) {
  for (name,field) in properties {if let Some(actual)=object.get(name){assert_openapi_shape(doc,field,actual,&format!("{location}.{name}"));}}
 }
 if let Some(items)=value.as_array(){if schema["items"].is_object(){for item in items {assert_openapi_shape(doc,&schema["items"],item,location);}}}
}

#[sqlx::test(migrations="./migrations")]
async fn openapi_schemas_match_representative_live_responses(db:PgPool) {
 let h=Harness::new(db).await;let session=h.login().await;
 let doc=purrsonnel_api::openapi::document().await.0;
 for path in ["/dashboard","/users","/organization/tree","/departments","/divisions","/levels","/profile-fields","/skills","/default-questions","/positions","/applications","/interviews","/terms","/terms/applicable","/terms/compliance","/volunteer/entries","/volunteer/reports/hours","/requests/recipients","/notification-preferences","/push/config","/schedules"] {
  let (status,body,_)=h.request("GET",path,Some(&session),Value::Null).await;
  assert_eq!(status,StatusCode::OK,"{path}: {body}");
  let schema=&doc["paths"][format!("/api/v1{path}")]["get"]["responses"]["200"]["content"]["application/json"]["schema"];
  assert_openapi_shape(&doc,schema,&body,path);
 }
}

#[sqlx::test(migrations="./migrations")]async fn directory_paginates_one_thousand_people_without_loss(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;
 sqlx::query("INSERT INTO users(display_name,status) SELECT 'Load Person '||lpad(n::text,4,'0'),'active' FROM generate_series(1,1000) n").execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id) SELECT '00000000-0000-4000-8000-000000000001',id FROM users WHERE display_name LIKE 'Load Person %'").execute(&h.db).await.unwrap();
 let mut seen=std::collections::HashSet::new();
 for page in 1..=10 {let(status,body,_)=h.request("GET",&format!("/users?q=Load%20Person&page={page}&page_size=100"),Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{body}");for person in body["items"].as_array().unwrap(){assert!(seen.insert(person["id"].as_str().unwrap().to_string()));}}
 assert_eq!(seen.len(),1000);
}
#[sqlx::test(migrations="./migrations")]async fn one_thousand_distinct_sessions_can_read_their_identity(db:PgPool){
 let h=Harness::new(db).await;
 let users:Vec<Uuid>=sqlx::query_scalar("INSERT INTO users(display_name,status) SELECT 'Concurrent User '||n,'active' FROM generate_series(1,1000) n RETURNING id").fetch_all(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id) SELECT '00000000-0000-4000-8000-000000000001',id FROM users WHERE display_name LIKE 'Concurrent User %'").execute(&h.db).await.unwrap();
 let mut tasks=tokio::task::JoinSet::new();
 let barrier=std::sync::Arc::new(tokio::sync::Barrier::new(1001));
 for id in users {
  let raw=Uuid::new_v4().to_string();
  sqlx::query("INSERT INTO sessions(token_hash,user_id,csrf_token,expires_at) VALUES($1,$2,'test',now()+interval '1 hour')").bind(purrsonnel_api::auth::hash(&raw)).bind(id).execute(&h.db).await.unwrap();
  let router=h.router.clone();
  let barrier=barrier.clone();
  tasks.spawn(async move{
   barrier.wait().await;
   let mut results=Vec::new();
   for path in ["/api/v1/auth/me","/api/v1/dashboard","/api/v1/organization/tree","/api/v1/schedules"] {
    let req=Request::builder().method("GET").uri(path).header("host","localhost:5173").header("cookie",format!("purrsonnel_session={raw}")).body(Body::empty()).unwrap();
    let response=router.clone().oneshot(req).await.unwrap();
    let status=response.status();let bytes=response.into_body().collect().await.unwrap().to_bytes();
    let body:Value=serde_json::from_slice(&bytes).unwrap();
    results.push((path,status,body));
   }
   (id,results)
  });
 }
 barrier.wait().await;
 let mut completed=0;
 while let Some(result)=tasks.join_next().await {let(id,results)=result.unwrap();for(path,status,body)in results{assert_eq!(status,StatusCode::OK,"{path}: {body}");if path=="/api/v1/auth/me"{assert_eq!(body["user"]["id"],id.to_string());}}completed+=1;}
 assert_eq!(completed,1000);
}
#[sqlx::test(migrations="./migrations")]async fn schedules_validate_requests_and_enforce_capacity(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;
 let event:Uuid=sqlx::query_scalar("SELECT id FROM event_editions WHERE active LIMIT 1").fetch_one(&h.db).await.unwrap();
 let dept=h.dept("Registration").await;
 let body=json!({"event_edition_id":event,"department_id":dept,"title":"Welcome","starts_at":"2027-05-01T10:00:00Z","ends_at":"2027-05-01T12:00:00Z","slots":1});
 assert_eq!(h.request("POST","/schedules",Some(&hr),json!({})).await.0,StatusCode::UNPROCESSABLE_ENTITY);
 let mut invalid=body.clone();invalid["slots"]=json!(0);
 assert_eq!(h.request("POST","/schedules",Some(&hr),invalid).await.0,StatusCode::BAD_REQUEST);
 let(status,shift,_)=h.request("POST","/schedules",Some(&hr),body).await;assert_eq!(status,StatusCode::OK,"{shift}");
 let id=shift["id"].as_str().unwrap();let volunteer=h.switch(&hr,"volunteer").await;
 assert_eq!(h.request("POST",&format!("/schedules/{id}/claim"),Some(&volunteer),json!({})).await.0,StatusCode::OK);
 let other=h.switch(&volunteer,"volunteer2").await;
 assert_eq!(h.request("POST",&format!("/schedules/{id}/claim"),Some(&other),json!({})).await.0,StatusCode::CONFLICT);
}
#[sqlx::test(migrations="./migrations")]async fn competing_volunteers_cannot_overfill_a_shift(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;
 let event:Uuid=sqlx::query_scalar("SELECT id FROM event_editions WHERE active LIMIT 1").fetch_one(&h.db).await.unwrap();
 let(_,shift,_)=h.request("POST","/schedules",Some(&hr),json!({"event_edition_id":event,"department_id":h.dept("Registration").await,"title":"Coverage","starts_at":"2027-05-01T10:00:00Z","ends_at":"2027-05-01T12:00:00Z","slots":1})).await;
 let first=h.switch(&hr,"volunteer").await;let another=h.login().await;let second=h.switch(&another,"volunteer2").await;
 let path=format!("/schedules/{}/claim",shift["id"].as_str().unwrap());
 let (a,b)=tokio::join!(h.request("POST",&path,Some(&first),json!({})),h.request("POST",&path,Some(&second),json!({})));
 let mut statuses=[a.0,b.0];statuses.sort();assert_eq!(statuses,[StatusCode::OK,StatusCode::CONFLICT]);
}
#[sqlx::test(migrations="./migrations")]async fn leads_assign_staff_from_another_department_and_cannot_overfill(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let lead=h.switch(&hr,"lead").await;
 let event:Uuid=sqlx::query_scalar("SELECT id FROM event_editions WHERE active LIMIT 1").fetch_one(&h.db).await.unwrap();
 let(status,shift,_)=h.request("POST","/schedules",Some(&lead),json!({"event_edition_id":event,"department_id":h.dept("Registration").await,"title":"Coverage","starts_at":"2027-05-01T10:00:00Z","ends_at":"2027-05-01T12:00:00Z","slots":1})).await;assert_eq!(status,StatusCode::OK,"{shift}");
 let path=format!("/schedules/{}/assignments",shift["id"].as_str().unwrap());
 assert_eq!(h.request("POST",&path,Some(&lead),json!({})).await.0,StatusCode::UNPROCESSABLE_ENTITY);
 assert_eq!(h.request("POST",&path,Some(&lead),json!({"user_id":"not-a-uuid"})).await.0,StatusCode::UNPROCESSABLE_ENTITY);
 assert_eq!(h.request("POST",&path,Some(&lead),json!({"user_id":h.id("volunteer").await})).await.0,StatusCode::CONFLICT);
 let(status,staff_list,_)=h.request("GET",&format!("/schedules/staff?department_id={}",h.dept("Registration").await),Some(&lead),Value::Null).await;
 let other_staff=h.id("staff2").await.to_string();
 assert_eq!(status,StatusCode::OK,"{staff_list}");assert!(staff_list.as_array().unwrap().iter().any(|p|p["id"]==other_staff));
 assert_eq!(h.request("POST",&path,Some(&lead),json!({"user_id":h.id("staff2").await})).await.0,StatusCode::OK);
 assert_eq!(h.request("POST",&path,Some(&lead),json!({"user_id":h.id("staff").await})).await.0,StatusCode::CONFLICT);
 let staff=h.switch(&lead,"staff").await;
 assert_eq!(h.request("POST",&path,Some(&staff),json!({"user_id":h.id("staff").await})).await.0,StatusCode::FORBIDDEN);
}
#[sqlx::test(migrations="./migrations")]async fn cookies_have_required_security_flags(db:PgPool){let h=Harness::new(db).await;let req=Request::builder().method("POST").uri("/api/v1/auth/dev/bootstrap").header("host","localhost:5173").header("origin","http://localhost:5173").body(Body::empty()).unwrap();let r=h.router.oneshot(req).await.unwrap();let cookie=r.headers()["set-cookie"].to_str().unwrap();for value in ["HttpOnly","SameSite=Lax","Path=/","Max-Age=43200"]{assert!(cookie.contains(value));}}
#[sqlx::test(migrations="./migrations")]async fn bootstrap_rejects_cross_origin_and_rebinding(db:PgPool){let h=Harness::new(db).await;for(host,origin)in[("localhost:5173","http://evil.example"),("evil.example","http://localhost:5173")]{let r=h.router.clone().oneshot(Request::builder().method("POST").uri("/api/v1/auth/dev/bootstrap").header("host",host).header("origin",origin).body(Body::empty()).unwrap()).await.unwrap();assert_eq!(r.status(),StatusCode::FORBIDDEN);}}
#[sqlx::test(migrations="./migrations")]async fn mutations_reject_missing_csrf(db:PgPool){let h=Harness::new(db).await;let mut s=h.login().await;s.csrf.clear();let(status,_,_)=h.request("POST","/auth/dev/switch",Some(&s),json!({"user_id":h.id("volunteer").await})).await;assert_eq!(status,StatusCode::FORBIDDEN);}
#[sqlx::test(migrations="./migrations")]async fn switch_rotates_session_and_retains_permission_checks(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let vol=h.switch(&hr,"volunteer").await;assert_ne!(hr.cookie,vol.cookie);assert_eq!(h.request("GET","/auth/me",Some(&hr),Value::Null).await.0,StatusCode::UNAUTHORIZED);for path in ["/audit-events","/bulk-changes","/permission-grants"]{assert_eq!(h.request("GET",path,Some(&vol),Value::Null).await.0,StatusCode::FORBIDDEN);}assert_eq!(h.request("POST","/positions",Some(&vol),json!({"title":"No","department_id":h.dept("Registration").await,"position_level_id":Uuid::new_v4(),"is_leadership":false,"description_markdown":"No","hiring_owner_user_id":h.id("volunteer").await,"status":"open"})).await.0,StatusCode::FORBIDDEN);}
#[sqlx::test(migrations="./migrations")]async fn multiple_memberships_and_service_year_gaps(db:PgPool){let h=Harness::new(db).await;let s=h.login().await;let id=h.id("staff").await;for dept in ["Registration","Programming"]{let(_,b,_)=h.request("GET",&format!("/users?department={}",h.dept(dept).await),Some(&s),Value::Null).await;assert!(b["items"].as_array().unwrap().iter().any(|u|u["id"]==id.to_string()));}let(_,b,_)=h.request("GET",&format!("/users/{id}"),Some(&s),Value::Null).await;assert_eq!(b["verified_years"],3);assert_eq!(b["service_years"],json!([2021,2023,2025]));let hr=h.id("hr").await;let(_,b,_)=h.request("GET",&format!("/users/{hr}"),Some(&s),Value::Null).await;assert_eq!(b["verified_years"],2);}
#[sqlx::test(migrations="./migrations")]async fn lead_rank_applies_across_the_current_workspace(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let lead=h.switch(&hr,"lead").await;let target=h.id("staff2").await;assert_eq!(h.request("GET",&format!("/users/{target}"),Some(&lead),Value::Null).await.0,StatusCode::OK);let(_,b,_)=h.request("GET","/users",Some(&lead),Value::Null).await;assert!(b["items"].as_array().unwrap().iter().any(|u|u["id"]==target.to_string()));}
#[sqlx::test(migrations="./migrations")]async fn dashboard_people_counts_follow_scoped_visibility(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;
 let(_,all,_)=h.request("GET","/dashboard",Some(&hr),Value::Null).await;
 let lead=h.switch(&hr,"lead").await;let(_,scoped,_)=h.request("GET","/dashboard",Some(&lead),Value::Null).await;
 let expected:i64=sqlx::query_scalar("SELECT count(*) FROM users WHERE visible_person($1,id,'people.read')").bind(h.id("lead").await).fetch_one(&h.db).await.unwrap();
 assert_eq!(scoped["counts"]["people"],expected);assert_eq!(all["counts"]["people"].as_i64().unwrap(),expected);
 let volunteer=h.switch(&lead,"volunteer").await;let(_,own,_)=h.request("GET","/dashboard",Some(&volunteer),Value::Null).await;
 assert_eq!(own["counts"]["people"],0);assert_eq!(own["counts"]["staff"],0);
}
#[sqlx::test(migrations="./migrations")]async fn director_has_no_implicit_admin(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let d=h.switch(&hr,"director").await;assert_eq!(h.request("GET","/permission-grants",Some(&d),Value::Null).await.0,StatusCode::FORBIDDEN);assert_eq!(h.request("GET","/audit-events",Some(&d),Value::Null).await.0,StatusCode::FORBIDDEN);}
#[sqlx::test(migrations="./migrations")]async fn permission_thresholds_enforce_boundary_and_revocation(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let sys=h.switch(&hr,"sys").await;
 assert_eq!(h.request("PUT","/permission-thresholds",Some(&sys),json!({"permission":"audit.read","minimum_rank":30})).await.0,StatusCode::OK);
 assert_eq!(h.request("PUT","/permission-thresholds",Some(&sys),json!({"permission":"audit.read","minimum_rank":0})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("PUT","/permission-thresholds",Some(&sys),json!({"permission":"unknown","minimum_rank":30})).await.0,StatusCode::BAD_REQUEST);
 let director=h.switch(&sys,"director").await;
 assert_eq!(h.request("GET","/audit-events",Some(&director),Value::Null).await.0,StatusCode::OK);
 let lead=h.switch(&director,"lead").await;
 assert_eq!(h.request("GET","/audit-events",Some(&lead),Value::Null).await.0,StatusCode::FORBIDDEN);
 let sys=h.switch(&lead,"sys").await;
 assert_eq!(h.request("PUT","/permission-thresholds",Some(&sys),json!({"permission":"audit.read","minimum_rank":null})).await.0,StatusCode::OK);
 let director=h.switch(&sys,"director").await;
 assert_eq!(h.request("GET","/audit-events",Some(&director),Value::Null).await.0,StatusCode::FORBIDDEN);
}
#[sqlx::test(migrations="./migrations")]async fn manager_cycle_is_rejected_and_directs_are_inverse(db:PgPool){let h=Harness::new(db).await;let s=h.login().await;let lead=h.id("lead").await;let staff=h.id("staff").await;assert_eq!(h.request("PATCH",&format!("/users/{lead}"),Some(&s),json!({"manager_id":staff})).await.0,StatusCode::BAD_REQUEST);let(_,b,_)=h.request("GET",&format!("/users/{lead}/directs"),Some(&s),Value::Null).await;assert!(b.as_array().unwrap().iter().any(|u|u["id"]==staff.to_string()));}
#[sqlx::test(migrations="./migrations")]async fn years_are_idempotent_and_corrections_audited(db:PgPool){let h=Harness::new(db).await;let s=h.login().await;let id=h.id("staff").await;for _ in 0..2{assert_eq!(h.request("PUT",&format!("/users/{id}/service-years/2023"),Some(&s),json!({"verification_status":"verified"})).await.0,StatusCode::OK);}let n:i64=sqlx::query_scalar("SELECT count(*) FROM user_service_years WHERE user_id=$1").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(n,3);let n:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE resource_id=$1 AND action='service_year.recorded'").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(n,2);}
#[sqlx::test(migrations="./migrations")]async fn lead_can_mark_team_activity_and_only_active_members_receive_verified_years(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let lead=h.switch(&hr,"lead").await;let department=h.dept("Registration").await;let lead_id=h.id("lead").await;assert_eq!(h.request("GET",&format!("/departments/{department}/members"),Some(&lead),Value::Null).await.0,StatusCode::OK);assert_eq!(h.request("PATCH",&format!("/departments/{department}/members/{lead_id}"),Some(&lead),json!({"membership_status":"inactive"})).await.0,StatusCode::OK);let hr=h.login().await;assert_eq!(h.request("PUT",&format!("/users/{lead_id}/service-years/2026"),Some(&hr),json!({"verification_status":"verified"})).await.0,StatusCode::BAD_REQUEST);let lead=h.switch(&hr,"lead").await;assert_eq!(h.request("PATCH",&format!("/departments/{department}/members/{lead_id}"),Some(&lead),json!({"membership_status":"active"})).await.0,StatusCode::OK);let hr=h.login().await;assert_eq!(h.request("PUT",&format!("/users/{lead_id}/service-years/2026"),Some(&hr),json!({"verification_status":"verified"})).await.0,StatusCode::OK);}
#[sqlx::test(migrations="./migrations")]async fn multiple_terms_are_independent_and_signing_is_idempotent(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let v=h.switch(&hr,"volunteer").await;let(_,terms,_)=h.request("GET","/terms/applicable",Some(&v),Value::Null).await;assert_eq!(terms.as_array().unwrap().len(),2);let id=terms[0]["version_id"].as_str().unwrap();let signed=json!({"typed_name":"Maple Bunny","consent":true,"answers":{},"signature_svg":"<svg><path d=\"M 0,0 L 1,1\"/></svg>"});for _ in 0..2{assert_eq!(h.request("POST",&format!("/term-versions/{id}/sign"),Some(&v),signed.clone()).await.0,StatusCode::OK);}let(_,terms,_)=h.request("GET","/terms/applicable",Some(&v),Value::Null).await;assert_eq!(terms.as_array().unwrap().iter().filter(|t|!t["signed_at"].is_null()).count(),1);assert_eq!(h.request("POST",&format!("/term-versions/{id}/sign"),Some(&v),json!({"typed_name":"Maple Bunny","consent":false,"answers":{},"signature_svg":"<svg><path d=\"M 0,0 L 1,1\"/></svg>"})).await.0,StatusCode::BAD_REQUEST);}
#[sqlx::test(migrations="./migrations")]async fn republishing_requires_fresh_acknowledgment_preserves_evidence(db:PgPool){let h=Harness::new(db).await;let s=h.login().await;let(_,terms,_)=h.request("GET","/terms/applicable",Some(&s),Value::Null).await;let t=&terms[0];let version=t["version_id"].as_str().unwrap();h.request("POST",&format!("/term-versions/{version}/sign"),Some(&s),json!({"typed_name":"Juniper Fox","consent":true,"answers":{},"signature_svg":"<svg><path d=\"M 0,0 L 1,1\"/></svg>"})).await;let term=t["id"].as_str().unwrap();let(_,new,_)=h.request("POST",&format!("/terms/{term}/versions"),Some(&s),json!({"body_markdown":"New fictional version"})).await;assert_eq!(h.request("POST",&format!("/terms/{term}/publish"),Some(&s),json!({"version_id":new["id"]})).await.0,StatusCode::OK);let(_,terms,_)=h.request("GET","/terms/applicable",Some(&s),Value::Null).await;assert!(terms[0]["signed_at"].is_null());let count:i64=sqlx::query_scalar("SELECT count(*) FROM term_signatures WHERE term_version_id=$1::text::uuid").bind(version).fetch_one(&h.db).await.unwrap();assert_eq!(count,1);assert!(sqlx::query("UPDATE term_versions SET body_markdown='changed' WHERE id=$1::text::uuid").bind(version).execute(&h.db).await.is_err());assert!(sqlx::query("DELETE FROM term_signatures").execute(&h.db).await.is_err());}
#[sqlx::test(migrations="./migrations")]async fn volunteers_only_terms_do_not_apply_to_nonvolunteer_staff(db:PgPool){let h=Harness::new(db).await;let s=h.login().await;let(_,terms,_)=h.request("GET","/terms/applicable",Some(&s),Value::Null).await;assert_eq!(terms.as_array().unwrap().len(),1);assert_eq!(terms[0]["audience"],"all");}
#[sqlx::test(migrations="./migrations")]async fn volunteer_submit_qr_approve_records_actor_and_prevents_replay(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let v=h.switch(&hr,"volunteer").await;let(status,b,_)=h.request("POST","/volunteer/entries",Some(&v),json!({"department_id":h.dept("Registration").await,"work_date":chrono::Utc::now().date_naive(),"minutes_worked":90,"work_description":"Registration assistance"})).await;assert_eq!(status,StatusCode::OK,"{b}");let id=b["id"].as_str().unwrap();assert_eq!(h.request("POST",&format!("/volunteer/entries/{id}/submit"),Some(&v),json!({})).await.0,StatusCode::OK);let(_,qr,_)=h.request("POST",&format!("/volunteer/entries/{id}/approval-qr"),Some(&v),json!({})).await;let token=qr["url"].as_str().unwrap().split("?t=").nth(1).unwrap();assert_eq!(h.request("GET",&format!("/volunteer/approval-preview?token={token}"),Some(&v),Value::Null).await.0,StatusCode::FORBIDDEN);let staff=h.switch(&v,"staff").await;let preview=h.request("GET",&format!("/volunteer/approval-preview?token={token}"),Some(&staff),Value::Null).await;assert_eq!(preview.0,StatusCode::OK);let decision=json!({"token":token,"decision":"approve","note":"","idempotency_key":Uuid::new_v4()});assert_eq!(h.request("POST","/volunteer/approval-decisions",Some(&staff),decision.clone()).await.0,StatusCode::OK);assert_eq!(h.request("POST","/volunteer/approval-decisions",Some(&staff),decision).await.0,StatusCode::OK);assert_eq!(h.request("POST","/volunteer/approval-decisions",Some(&staff),json!({"token":token,"decision":"approve","note":"","idempotency_key":Uuid::new_v4()})).await.0,StatusCode::CONFLICT);let actor:Uuid=sqlx::query_scalar("SELECT decided_by_user_id FROM volunteer_entries WHERE id=$1::text::uuid").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(actor,h.id("staff").await);let events:i64=sqlx::query_scalar("SELECT count(*) FROM volunteer_decision_events WHERE entry_id=$1::text::uuid").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(events,1);}
#[sqlx::test(migrations="./migrations")]async fn staff_cannot_approve_own_time_but_any_other_staff_can_preview(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let staff=h.switch(&hr,"staff").await;let id=h.submitted(h.id("staff").await,h.dept("Registration").await).await;let(_,qr,_)=h.request("POST",&format!("/volunteer/entries/{id}/approval-qr"),Some(&staff),json!({})).await;let token=qr["url"].as_str().unwrap().split("?t=").nth(1).unwrap();assert_eq!(h.request("POST","/volunteer/approval-decisions",Some(&staff),json!({"token":token,"decision":"approve","note":"","idempotency_key":Uuid::new_v4()})).await.0,StatusCode::FORBIDDEN);let other=h.switch(&staff,"staff2").await;assert_eq!(h.request("GET",&format!("/volunteer/approval-preview?token={token}"),Some(&other),Value::Null).await.0,StatusCode::OK);}
#[sqlx::test(migrations="./migrations")]async fn qr_expiration_rotation_and_no_mutation_on_get(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let v=h.switch(&hr,"volunteer").await;let id=h.submitted(h.id("volunteer").await,h.dept("Registration").await).await;let(_,qr,_)=h.request("POST",&format!("/volunteer/entries/{id}/approval-qr"),Some(&v),json!({})).await;let first=qr["url"].as_str().unwrap().split("?t=").nth(1).unwrap();let(_,qr,_)=h.request("POST",&format!("/volunteer/entries/{id}/approval-qr"),Some(&v),json!({})).await;let second=qr["url"].as_str().unwrap().split("?t=").nth(1).unwrap();let staff=h.switch(&v,"staff").await;assert_eq!(h.request("GET",&format!("/volunteer/approval-preview?token={first}"),Some(&staff),Value::Null).await.0,StatusCode::CONFLICT);assert_eq!(h.request("GET",&format!("/volunteer/approval-preview?token={second}"),Some(&staff),Value::Null).await.0,StatusCode::OK);let status:String=sqlx::query_scalar("SELECT status FROM volunteer_entries WHERE id=$1").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(status,"submitted");sqlx::query("UPDATE volunteer_approval_tokens SET expires_at=now()-interval '1 second' WHERE entry_id=$1").bind(id).execute(&h.db).await.unwrap();assert_eq!(h.request("GET",&format!("/volunteer/approval-preview?token={second}"),Some(&staff),Value::Null).await.0,StatusCode::CONFLICT);}
#[sqlx::test(migrations="./migrations")]async fn hiring_requires_owner_or_explicit_hr_override_and_is_atomic(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let director=h.switch(&hr,"director").await;let app:Uuid=sqlx::query_scalar("SELECT id FROM applications LIMIT 1").fetch_one(&h.db).await.unwrap();let payload=json!({"decision":"approve","reason":"Good fit after panel review","idempotency_key":Uuid::new_v4()});assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&director),payload.clone()).await.0,StatusCode::FORBIDDEN);let owner=h.switch(&director,"lead").await;assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&owner),payload.clone()).await.0,StatusCode::OK);assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&owner),payload).await.0,StatusCode::OK);let count:i64=sqlx::query_scalar("SELECT count(*) FROM application_final_decisions WHERE application_id=$1").bind(app).fetch_one(&h.db).await.unwrap();assert_eq!(count,1);let n:i64=sqlx::query_scalar("SELECT count(*) FROM user_departments WHERE user_id=$1 AND department_id=$2 AND ended_at IS NULL").bind(h.id("applicant").await).bind(h.dept("Registration").await).fetch_one(&h.db).await.unwrap();assert_eq!(n,1);let n:i64=sqlx::query_scalar("SELECT count(*) FROM permission_grants WHERE user_id=$1 AND permission='settings.manage'").bind(h.id("applicant").await).fetch_one(&h.db).await.unwrap();assert_eq!(n,0);}
#[sqlx::test(migrations="./migrations")]async fn panel_recommendation_does_not_finalize(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let interview:Uuid=sqlx::query_scalar("SELECT id FROM interviews LIMIT 1").fetch_one(&h.db).await.unwrap();assert_eq!(h.request("PUT",&format!("/interviews/{interview}/my-decision"),Some(&hr),json!({"decision":"approve","note":"Great experience"})).await.0,StatusCode::OK);let state:String=sqlx::query_scalar("SELECT status FROM applications LIMIT 1").fetch_one(&h.db).await.unwrap();assert_eq!(state,"interviewing");}
#[sqlx::test(migrations="./migrations")]async fn interview_note_visibility_and_sensitive_answers_do_not_leak(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let interview:Uuid=sqlx::query_scalar("SELECT id FROM interviews LIMIT 1").fetch_one(&h.db).await.unwrap();for visibility in ["author_only","interview_panel","hr"]{assert_eq!(h.request("POST",&format!("/interviews/{interview}/notes"),Some(&hr),json!({"body":format!("{visibility} note"),"visibility":visibility})).await.0,StatusCode::OK);}let lead=h.switch(&hr,"lead").await;let(_,notes,_)=h.request("GET",&format!("/interviews/{interview}/notes"),Some(&lead),Value::Null).await;assert_eq!(notes.as_array().unwrap().len(),1);assert_eq!(notes[0]["visibility"],"interview_panel");let app:Uuid=sqlx::query_scalar("UPDATE applications SET answers_json=answers_json||'{\"accommodations\":\"restricted response\"}'::jsonb RETURNING id").fetch_one(&h.db).await.unwrap();let(_,a,_)=h.request("GET",&format!("/applications/{app}"),Some(&lead),Value::Null).await;assert!(a["answers_json"]["accommodations"].is_null());}
#[sqlx::test(migrations="./migrations")]async fn bulk_snapshot_conflicts_are_reported_and_admin_assignment_is_rejected(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let filter=json!({"op":"eq","field":"display_name","value":"Maple Bunny"});let(status,preview,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"filter":filter,"operation":{"field":"status","value":"inactive"}})).await;assert_eq!(status,StatusCode::OK);assert_eq!(preview["count"],1);sqlx::query("UPDATE users SET updated_at=now()+interval '1 second' WHERE id=$1").bind(h.id("volunteer").await).execute(&h.db).await.unwrap();let(status,result,_)=h.request("POST","/bulk-changes/execute",Some(&hr),json!({"preview_id":preview["id"],"confirmed":true})).await;assert_eq!(status,StatusCode::OK);assert_eq!(result["status"],"partially_failed");assert_eq!(result["results"][0]["status"],"conflict");assert_eq!(h.request("POST","/bulk-changes/preview",Some(&hr),json!({"filter":{"op":"and","args":[]},"operation":{"field":"permissions","value":["settings.manage"]}})).await.0,StatusCode::BAD_REQUEST);}
#[sqlx::test(migrations="./migrations")]async fn bulk_requires_confirmation_and_audits_each_changed_person(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let(_,preview,_)=h.request("POST","/bulk-changes/preview",Some(&hr),json!({"filter":{"op":"eq","field":"display_name","value":"Maple Bunny"},"operation":{"field":"volunteer_eligible","value":false}})).await;assert_eq!(h.request("POST","/bulk-changes/execute",Some(&hr),json!({"preview_id":preview["id"],"confirmed":false})).await.0,StatusCode::BAD_REQUEST);let(status,b,_)=h.request("POST","/bulk-changes/execute",Some(&hr),json!({"preview_id":preview["id"],"confirmed":true})).await;assert_eq!(status,StatusCode::OK,"{b}");assert_eq!(b["status"],"completed");let count:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action='people.bulk_updated'").fetch_one(&h.db).await.unwrap();assert_eq!(count,1);assert!(sqlx::query("DELETE FROM audit_events").execute(&h.db).await.is_err());}
#[sqlx::test(migrations="./migrations")]async fn permission_grants_require_system_admin_and_last_admin_cannot_be_removed(db:PgPool){let h=Harness::new(db).await;let hr=h.login().await;let body=json!({"user_id":h.id("volunteer").await,"permission":"people.read","scope_type":"department","scope_id":h.dept("Registration").await});assert_eq!(h.request("POST","/permission-grants",Some(&hr),body.clone()).await.0,StatusCode::FORBIDDEN);let sys=h.switch(&hr,"sys").await;assert_eq!(h.request("POST","/permission-grants",Some(&sys),body).await.0,StatusCode::BAD_REQUEST);let id:Uuid=sqlx::query_scalar("SELECT id FROM permission_grants WHERE permission='settings.manage'").fetch_one(&h.db).await.unwrap();assert_eq!(h.request("DELETE",&format!("/permission-grants/{id}"),Some(&sys),json!({})).await.0,StatusCode::CONFLICT);}

#[sqlx::test(migrations="./migrations")]
async fn system_administrator_grants_and_revocations_update_global_authority(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let sys=h.switch(&hr,"sys").await;
 let staff=h.id("staff").await;
 let(status,grant,_)=h.request("POST","/permission-grants",Some(&sys),json!({"user_id":staff,"permission":"settings.manage","scope_type":"global","scope_id":null})).await;
 assert_eq!(status,StatusCode::OK,"{grant}");
 let is_admin:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1)").bind(staff).fetch_one(&h.db).await.unwrap();assert!(is_admin);
 let id=grant["id"].as_str().unwrap();
 assert_eq!(h.request("DELETE",&format!("/permission-grants/{id}"),Some(&sys),json!({})).await.0,StatusCode::OK);
 let is_admin:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1)").bind(staff).fetch_one(&h.db).await.unwrap();assert!(!is_admin);
}

#[sqlx::test(migrations="./migrations")]async fn hr_intake_and_finalization_preserve_unverified_identity(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let post:Uuid=sqlx::query_scalar("SELECT id FROM position_postings WHERE title='Registration team member'").fetch_one(&h.db).await.unwrap();
 let(status,person,_)=h.request("POST","/users",Some(&hr),json!({"display_name":"Aster Test Fox","position_posting_id":post,"unverified_myfwa_id":"UNVERIFIED-123","answers_json":{"motivation":"Welcome everyone","experience":"Community events","availability":"All weekend"}})).await;
 assert_eq!(status,StatusCode::OK,"{person}");let app=person["application_id"].as_str().unwrap();assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&hr),json!({"decision":"approve","reason":"Approved following reviewed intake","idempotency_key":Uuid::new_v4()})).await.0,StatusCode::OK);
 let status:String=sqlx::query_scalar("SELECT status FROM users WHERE id=$1::text::uuid").bind(person["id"].as_str().unwrap()).fetch_one(&h.db).await.unwrap();assert_eq!(status,"pending_identity");
 let linked:bool=sqlx::query_scalar("SELECT myfwa_id IS NOT NULL OR dev_identity FROM users WHERE id=$1::text::uuid").bind(person["id"].as_str().unwrap()).fetch_one(&h.db).await.unwrap();assert!(!linked);
 let sessions:i64=sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id=$1::text::uuid").bind(person["id"].as_str().unwrap()).fetch_one(&h.db).await.unwrap();assert_eq!(sessions,0);
}
#[sqlx::test(migrations="./migrations")]async fn supervisor_reopen_keeps_immutable_decision_and_snapshot(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let id=h.submitted(h.id("volunteer").await,h.dept("Registration").await).await;
 sqlx::query("UPDATE volunteer_entries SET status='approved',decided_by_user_id=$2,decided_at=now() WHERE id=$1").bind(id).bind(h.id("hr").await).execute(&h.db).await.unwrap();
 sqlx::query("INSERT INTO volunteer_decision_events(entry_id,actor_user_id,decision,note,method,idempotency_key) VALUES($1,$2,'approved','Original decision','manual',$3)").bind(id).bind(h.id("hr").await).bind(Uuid::new_v4()).execute(&h.db).await.unwrap();
 assert_eq!(h.request("POST",&format!("/volunteer/entries/{id}/reopen"),Some(&hr),json!({"reason":"Correct the recorded duration"})).await.0,StatusCode::OK);
 let original:Value=sqlx::query_scalar("SELECT previous_json FROM volunteer_adjustments WHERE entry_id=$1").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(original["status"],"approved");assert_eq!(original["minutes_worked"],90);
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM volunteer_decision_events WHERE entry_id=$1").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(count,1);assert!(sqlx::query("DELETE FROM volunteer_adjustments").execute(&h.db).await.is_err());
}
#[sqlx::test(migrations="./migrations")]async fn draft_edit_is_owner_only_and_decided_entries_are_protected(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let id=h.submitted(h.id("volunteer").await,h.dept("Registration").await).await;let body=json!({"department_id":h.dept("Registration").await,"work_date":chrono::Utc::now().date_naive(),"minutes_worked":120,"work_description":"Corrected activity"});
 assert_eq!(h.request("PATCH",&format!("/volunteer/entries/{id}"),Some(&hr),body.clone()).await.0,StatusCode::CONFLICT);let v=h.switch(&hr,"volunteer").await;
 assert_eq!(h.request("PATCH",&format!("/volunteer/entries/{id}"),Some(&v),body.clone()).await.0,StatusCode::CONFLICT);sqlx::query("UPDATE volunteer_entries SET status='draft' WHERE id=$1").bind(id).execute(&h.db).await.unwrap();assert_eq!(h.request("PATCH",&format!("/volunteer/entries/{id}"),Some(&v),body).await.0,StatusCode::OK);
}
#[sqlx::test(migrations="./migrations")]async fn ordinary_staff_can_apply_but_duplicate_submissions_conflict(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let staff=h.switch(&hr,"staff").await;let post:Uuid=sqlx::query_scalar("SELECT id FROM position_postings WHERE title='Registration team member'").fetch_one(&h.db).await.unwrap();let body=json!({"position_posting_id":post,"answers_json":{"motivation":"Help people","experience":"Team support","availability":"All weekend"}});
 let(status,a,_)=h.request("POST","/applications",Some(&staff),body.clone()).await;assert_eq!(status,StatusCode::OK,"{a}");assert_eq!(h.request("POST","/applications",Some(&staff),body).await.0,StatusCode::CONFLICT);assert_eq!(h.request("POST",&format!("/applications/{}/submit",a["id"].as_str().unwrap()),Some(&staff),json!({})).await.0,StatusCode::OK);
}
#[sqlx::test(migrations="./migrations")]async fn older_postings_can_be_approved_with_a_direct_personnel_level(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;sqlx::query("UPDATE position_postings SET position_level_id=(SELECT id FROM position_levels WHERE label='Other') WHERE title='Registration team member'").execute(&h.db).await.unwrap();let app:Uuid=sqlx::query_scalar("SELECT id FROM applications LIMIT 1").fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&hr),json!({"decision":"approve","reason":"Try unmapped Other","idempotency_key":Uuid::new_v4()})).await.0,StatusCode::BAD_REQUEST);let count:i64=sqlx::query_scalar("SELECT count(*) FROM application_final_decisions").fetch_one(&h.db).await.unwrap();assert_eq!(count,0);let state:String=sqlx::query_scalar("SELECT status FROM applications WHERE id=$1").bind(app).fetch_one(&h.db).await.unwrap();assert_eq!(state,"interviewing");
 let level:Uuid=sqlx::query_scalar("SELECT id FROM personnel_levels WHERE slug='staff' AND workspace_id='00000000-0000-4000-8000-000000000001'").fetch_one(&h.db).await.unwrap();
 let(status,result,_)=h.request("POST",&format!("/applications/{app}/finalize"),Some(&hr),json!({"decision":"approve","reason":"Select personnel level directly","personnel_level_id":level,"idempotency_key":Uuid::new_v4()})).await;assert_eq!(status,StatusCode::OK,"{result}");
}

#[sqlx::test(migrations="./migrations")]async fn concurrent_qr_decisions_commit_exactly_one_event(db:PgPool){
 let h=Harness::new(db).await;let initial=h.login().await;let v=h.switch(&initial,"volunteer").await;let id=h.submitted(h.id("volunteer").await,h.dept("Registration").await).await;
 let(_,qr,_)=h.request("POST",&format!("/volunteer/entries/{id}/approval-qr"),Some(&v),json!({})).await;let token=qr["url"].as_str().unwrap().split("?t=").nth(1).unwrap();let staff=h.switch(&v,"staff").await;let hr=h.login().await;
 let(a,b)=tokio::join!(h.request("POST","/volunteer/approval-decisions",Some(&staff),json!({"token":token,"decision":"approve","note":"","idempotency_key":Uuid::new_v4()})),h.request("POST","/volunteer/approval-decisions",Some(&hr),json!({"token":token,"decision":"deny","note":"Concurrent review","idempotency_key":Uuid::new_v4()})));
 assert!((a.0==StatusCode::OK&&b.0==StatusCode::CONFLICT)||(b.0==StatusCode::OK&&a.0==StatusCode::CONFLICT),"{:?} {:?}",a,b);
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM volunteer_decision_events WHERE entry_id=$1").bind(id).fetch_one(&h.db).await.unwrap();assert_eq!(count,1);
}
#[sqlx::test(migrations="./migrations")]async fn concurrent_finalization_is_idempotent(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let app:Uuid=sqlx::query_scalar("SELECT id FROM applications LIMIT 1").fetch_one(&h.db).await.unwrap();let path=format!("/applications/{app}/finalize");let payload=json!({"decision":"approve","reason":"Reviewed final decision","idempotency_key":Uuid::new_v4()});
 let(a,b)=tokio::join!(h.request("POST",&path,Some(&hr),payload.clone()),h.request("POST",&path,Some(&hr),payload));assert_eq!(a.0,StatusCode::OK,"{a:?}");assert_eq!(b.0,StatusCode::OK,"{b:?}");
 assert_eq!(a.1["status"],"approved");assert_eq!(b.1["status"],"approved");
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM application_final_decisions WHERE application_id=$1").bind(app).fetch_one(&h.db).await.unwrap();assert_eq!(count,1);
}

#[sqlx::test(migrations="./migrations")]
async fn hiring_owner_can_find_and_finalize_their_interview_without_panel_membership(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let staff=h.id("staff").await;
 let app:Uuid=sqlx::query_scalar("SELECT id FROM applications LIMIT 1").fetch_one(&h.db).await.unwrap();

 sqlx::query("DELETE FROM permission_grants WHERE user_id=$1").bind(staff).execute(&h.db).await.unwrap();
 sqlx::query("UPDATE workspace_memberships SET personnel_level_id=(SELECT id FROM personnel_levels WHERE slug='lead' AND workspace_id=workspace_memberships.workspace_id) WHERE user_id=$1").bind(staff).execute(&h.db).await.unwrap();
 sqlx::query("UPDATE position_postings SET hiring_owner_user_id=$2 WHERE id=(SELECT position_posting_id FROM applications WHERE id=$1)").bind(app).bind(staff).execute(&h.db).await.unwrap();
 sqlx::query("DELETE FROM interview_participants WHERE interviewer_user_id=$1").bind(staff).execute(&h.db).await.unwrap();
 let owner=h.switch(&hr,"staff").await;
 let(status,interviews,_)=h.request("GET","/interviews",Some(&owner),Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(interviews.as_array().unwrap().iter().any(|i|i["application_id"]==app.to_string()));
 let(status,applications,_)=h.request("GET","/applications",Some(&owner),Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(applications.as_array().unwrap().iter().any(|a|a["id"]==app.to_string()));
 let decision=json!({"decision":"deny","reason":"Other candidate was a better fit","idempotency_key":Uuid::new_v4()});
 let(status,result,_)=h.request("POST",&format!("/applications/{app}/finalize"),Some(&owner),decision.clone()).await;assert_eq!(status,StatusCode::OK,"{result}");assert_eq!(result["status"],"rejected");
 let(status,replay,_)=h.request("POST",&format!("/applications/{app}/finalize"),Some(&owner),decision).await;assert_eq!(status,StatusCode::OK);assert_eq!(replay["status"],"rejected");assert_eq!(replay["replayed"],true);
}

#[sqlx::test(migrations="./migrations")]
async fn interview_finalization_updates_only_the_selected_workspace(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let actor=h.id("hr").await;let person=h.id("staff").await;
 let ws:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('NYFF') RETURNING id").fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role,volunteer_eligible) VALUES($1,$2,'hr',false),($1,$3,'member',true)").bind(ws).bind(actor).bind(person).execute(&h.db).await.unwrap();
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'staff','Staff',10) RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 let dept:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'Gaming','gaming') RETURNING id").bind(ws).fetch_one(&h.db).await.unwrap();
 let(status,template)=h.request_in_workspace("POST","/form-templates",&hr,&ws.to_string(),json!({"name":"NYFF interview","department_id":dept,"schema":[{"key":"motivation","label":"Motivation","type":"text","required":false}]})).await;assert_eq!(status,StatusCode::OK,"{template}");
 let template:Uuid=template["id"].as_str().unwrap().parse().unwrap();
 let version:Uuid=sqlx::query_scalar("SELECT id FROM form_template_versions WHERE template_id=$1 AND version_number=1").bind(template).fetch_one(&h.db).await.unwrap();
 let(_,templates,_)=h.request("GET","/form-templates",Some(&hr),Value::Null).await;assert!(!templates.to_string().contains(&template.to_string()));
 let(status,created)=h.request_in_workspace("POST","/positions",&hr,&ws.to_string(),json!({"title":"NYFF Gaming","department_id":dept,"personnel_level_id":level,"is_leadership":false,"description_markdown":"Help","hiring_owner_user_id":actor,"status":"open","form_template_version_id":version})).await;assert_eq!(status,StatusCode::OK,"{created}");let posting:Uuid=created["id"].as_str().unwrap().parse().unwrap();
 let(status,positions)=h.request_in_workspace("GET","/positions",&hr,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK,"{positions}");assert!(positions.as_array().unwrap().iter().any(|p|p["id"]==posting.to_string() && p["level"]=="Staff"));
 let(status,draft)=h.request_in_workspace("POST","/applications",&hr,&ws.to_string(),json!({"position_posting_id":posting,"answers_json":{}})).await;assert_eq!(status,StatusCode::OK,"{draft}");let draft_id=draft["id"].as_str().unwrap();
 assert_eq!(h.request("PATCH",&format!("/applications/{draft_id}"),Some(&hr),json!({"answers_json":{"wrong":"workspace"}})).await.0,StatusCode::CONFLICT);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/applications/{draft_id}"),&hr,&ws.to_string(),json!({"answers_json":{}})).await.0,StatusCode::OK);
 assert_eq!(h.request("POST",&format!("/applications/{draft_id}/submit"),Some(&hr),json!({})).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("POST",&format!("/applications/{draft_id}/submit"),&hr,&ws.to_string(),json!({})).await.0,StatusCode::OK);
 let schedule=json!({"application_id":draft_id,"scheduled_start_at":"2027-01-01T10:00:00Z","scheduled_end_at":"2027-01-01T10:30:00Z","timezone":"UTC","location_label":"Online","panel":[actor]});
 let(status,scheduled)=h.request_in_workspace("POST","/interviews",&hr,&ws.to_string(),schedule).await;assert_eq!(status,StatusCode::OK,"{scheduled}");
 let app:Uuid=sqlx::query_scalar("INSERT INTO applications(position_posting_id,applicant_user_id,status) VALUES($1,$2,'interviewing') RETURNING id").bind(posting).bind(person).fetch_one(&h.db).await.unwrap();
 let interview:Uuid=sqlx::query_scalar("INSERT INTO interviews(application_id,scheduled_start_at,scheduled_end_at,location_label,created_by) VALUES($1,now(),now()+interval '30 minutes','Online',$2) RETURNING id").bind(app).bind(actor).fetch_one(&h.db).await.unwrap();
 sqlx::query("INSERT INTO interview_participants(interview_id,interviewer_user_id,assigned_by_user_id) VALUES($1,$2,$2)").bind(interview).bind(actor).execute(&h.db).await.unwrap();
 let edit=json!({"scheduled_start_at":"2027-01-01T10:00:00Z","scheduled_end_at":"2027-01-01T10:30:00Z","timezone":"UTC","location_label":"Online","status":"completed"});
 assert_eq!(h.request("PATCH",&format!("/interviews/{interview}"),Some(&hr),edit.clone()).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("PATCH",&format!("/interviews/{interview}"),&hr,&ws.to_string(),edit).await.0,StatusCode::OK);
 assert_eq!(h.request_in_workspace("POST",&format!("/interviews/{interview}/interviewers"),&hr,&ws.to_string(),json!({"interviewer_user_id":actor})).await.0,StatusCode::OK);
 assert_eq!(h.request_in_workspace("POST",&format!("/interviews/{interview}/interviewers"),&hr,&ws.to_string(),json!({"interviewer_user_id":person})).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request_in_workspace("POST",&format!("/positions/{posting}/owner"),&hr,&ws.to_string(),json!({"hiring_owner_user_id":person,"reason":"Reassign"})).await.0,StatusCode::BAD_REQUEST);
 let before:Value=sqlx::query_scalar("SELECT to_jsonb(m) FROM workspace_memberships m WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1").bind(person).fetch_one(&h.db).await.unwrap();
 let (_,fwa,_)=h.request("GET","/interviews",Some(&hr),Value::Null).await;assert!(!fwa.to_string().contains(&app.to_string()));
 let(status,nyff)=h.request_in_workspace("GET","/interviews",&hr,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(nyff.to_string().contains(&app.to_string()));
 let(status,filtered)=h.request_in_workspace("GET",&format!("/interviews?page_size=100&application_id={app}"),&hr,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK,"{filtered}");assert_eq!(filtered.as_array().unwrap().len(),1);
 let(status,other)=h.request_in_workspace("GET",&format!("/interviews?application_id={}",Uuid::new_v4()),&hr,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK);assert!(other.as_array().unwrap().is_empty());
 assert_eq!(h.request_in_workspace("GET",&format!("/applications/{app}"),&hr,&ws.to_string(),Value::Null).await.0,StatusCode::OK);
 assert_eq!(h.request("GET",&format!("/applications/{app}"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 let(status,note)=h.request_in_workspace("POST",&format!("/interviews/{interview}/notes"),&hr,&ws.to_string(),json!({"body":"Thoughtful answers","visibility":"interview_panel"})).await;assert_eq!(status,StatusCode::OK,"{note}");
 let(status,notes)=h.request_in_workspace("GET",&format!("/interviews/{interview}/notes"),&hr,&ws.to_string(),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(notes.as_array().unwrap().len(),1);
 assert_eq!(h.request("GET",&format!("/interviews/{interview}/notes"),Some(&hr),Value::Null).await.0,StatusCode::NOT_FOUND);
 assert_eq!(h.request_in_workspace("PUT",&format!("/interviews/{interview}/my-decision"),&hr,&ws.to_string(),json!({"decision":"approve","note":"Good fit"})).await.0,StatusCode::OK);
 assert_eq!(h.request("POST",&format!("/applications/{app}/finalize"),Some(&hr),json!({"decision":"approve","reason":"Approved for NYFF","idempotency_key":Uuid::new_v4()})).await.0,StatusCode::NOT_FOUND);
 let decision=json!({"decision":"approve","reason":"Approved for NYFF","idempotency_key":Uuid::new_v4()});
 let(status,result)=h.request_in_workspace("POST",&format!("/applications/{app}/finalize"),&hr,&ws.to_string(),decision.clone()).await;assert_eq!(status,StatusCode::OK,"{result}");assert_eq!(result["status"],"approved");
 let(_,replay)=h.request_in_workspace("POST",&format!("/applications/{app}/finalize"),&hr,&ws.to_string(),decision).await;assert_eq!(replay["status"],"approved");assert_eq!(replay["replayed"],true);
 let after:Value=sqlx::query_scalar("SELECT to_jsonb(m) FROM workspace_memberships m WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND user_id=$1").bind(person).fetch_one(&h.db).await.unwrap();assert_eq!(before,after);
 let membership:(Option<Uuid>,bool)=sqlx::query_as("SELECT personnel_level_id,volunteer_eligible FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2").bind(ws).bind(person).fetch_one(&h.db).await.unwrap();assert_eq!(membership,(Some(level),false));
 let belongs:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_departments WHERE workspace_id=$1 AND user_id=$2 AND department_id=$3 AND ended_at IS NULL)").bind(ws).bind(person).bind(dept).fetch_one(&h.db).await.unwrap();assert!(belongs);
}

#[sqlx::test(migrations="./migrations")]async fn typed_profile_fields_enforce_self_edit_policy_and_length(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let sys=h.switch(&hr,"sys").await;
 let(status,field,_)=h.request("POST","/profile-fields",Some(&sys),json!({"key":"pronouns","label":"Pronouns","type":"text","visibility":"personnel","editable_by":"self","max_length":12})).await;assert_eq!(status,StatusCode::OK,"{field}");
 let v=h.switch(&sys,"volunteer").await;let user=h.id("volunteer").await;let mut values=json!({});values[field["id"].as_str().unwrap()]=json!("they/them");
 assert_eq!(h.request("PATCH",&format!("/users/{user}/profile-fields"),Some(&v),json!({"values":values})).await.0,StatusCode::OK);
 values[field["id"].as_str().unwrap()]=json!("This is too long for the defined field");assert_eq!(h.request("PATCH",&format!("/users/{user}/profile-fields"),Some(&v),json!({"values":values})).await.0,StatusCode::BAD_REQUEST);
 let other=h.id("volunteer2").await;assert_eq!(h.request("PATCH",&format!("/users/{other}/profile-fields"),Some(&v),json!({"values":{}})).await.0,StatusCode::FORBIDDEN);
}
#[sqlx::test(migrations="./migrations")]async fn people_page_profile_fields_are_searchable_and_personnel_visible(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let sys=h.switch(&hr,"sys").await;
 assert_eq!(h.request("POST","/profile-fields",Some(&sys),json!({"key":"nickname","label":"Nickname","type":"text","visibility":"self","editable_by":"self","show_on_people_page":true})).await.0,StatusCode::BAD_REQUEST);
 let(status,field,_)=h.request("POST","/profile-fields",Some(&sys),json!({"key":"nickname","label":"Nickname","type":"text","visibility":"personnel","editable_by":"self","show_on_people_page":true})).await;assert_eq!(status,StatusCode::OK,"{field}");
 let volunteer=h.switch(&sys,"volunteer").await;let id=h.id("volunteer").await;assert_eq!(h.request("PATCH",&format!("/users/{id}/profile-fields"),Some(&volunteer),json!({"values":{field["id"].as_str().unwrap():"Maple"}})).await.0,StatusCode::OK);
 let hr=h.login().await;let(_,fields,_)=h.request("GET","/people-page-fields",Some(&hr),Value::Null).await;assert!(fields.as_array().unwrap().iter().any(|f|f["key"]=="nickname"));
 let(_,people,_)=h.request("GET","/users?q=Maple",Some(&hr),Value::Null).await;let person=people["items"].as_array().unwrap().iter().find(|p|p["id"]==id.to_string()).unwrap();assert_eq!(person["profile_fields"]["nickname"],"Maple");
 let staff=h.id("staff").await;let field_id=field["id"].as_str().unwrap();
 assert_eq!(h.request("PATCH",&format!("/users/{id}/profile-fields"),Some(&hr),json!({"values":{(field_id):"Tag Z"}})).await.0,StatusCode::OK);
 assert_eq!(h.request("PATCH",&format!("/users/{staff}/profile-fields"),Some(&hr),json!({"values":{(field_id):"Tag A"}})).await.0,StatusCode::OK);
 let(status,sorted,_)=h.request("GET",&format!("/users?q=Tag&sort=profile:{field_id}&order=asc"),Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{sorted}");
 assert_eq!(sorted["items"][0]["id"],staff.to_string());assert_eq!(sorted["items"][1]["id"],id.to_string());
 let(status,sorted,_)=h.request("GET",&format!("/users?q=Tag&sort=profile:{field_id}&order=desc"),Some(&hr),Value::Null).await;assert_eq!(status,StatusCode::OK,"{sorted}");
 assert_eq!(sorted["items"][0]["id"],id.to_string());assert_eq!(sorted["items"][1]["id"],staff.to_string());
}
#[sqlx::test(migrations="./migrations")]async fn notification_read_is_recipient_only(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let user=h.id("volunteer").await;let id:Uuid=sqlx::query_scalar("INSERT INTO notifications(recipient_user_id,type,payload_json) VALUES($1,'application_decision','{\"status\":\"approved\"}') RETURNING id").bind(user).fetch_one(&h.db).await.unwrap();
 assert_eq!(h.request("POST",&format!("/notifications/{id}/read"),Some(&hr),json!({})).await.0,StatusCode::NOT_FOUND);let v=h.switch(&hr,"volunteer").await;for _ in 0..2{assert_eq!(h.request("POST",&format!("/notifications/{id}/read"),Some(&v),json!({})).await.0,StatusCode::OK);}
}

fn request_body(user:Option<Uuid>,department:Option<Uuid>)->Value{json!({"recipient_user_id":user,"recipient_department_id":department,"title":"Help at the welcome desk","body":"Please bring badge stock to desk A.","urgency":"normal","idempotency_key":Uuid::new_v4()})}
#[sqlx::test(migrations="./migrations")]async fn individual_requests_have_private_inboxes_and_explicit_transitions(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let(status,sent,_)=h.request("POST","/requests",Some(&hr),request_body(Some(h.id("staff").await),None)).await;assert_eq!(status,StatusCode::OK,"{sent}");assert_eq!(sent["recipient_count"],1);assert_eq!(sent["push_queued"],0);
 let id=sent["id"].as_str().unwrap();let staff=h.switch(&hr,"staff").await;let(_,inbox,_)=h.request("GET","/requests?view=inbox",Some(&staff),Value::Null).await;assert_eq!(inbox.as_array().unwrap().len(),1);assert_eq!(inbox[0]["title"],"Help at the welcome desk");
 assert_eq!(h.request("POST",&format!("/requests/{id}/respond"),Some(&staff),json!({"action":"complete"})).await.0,StatusCode::CONFLICT);
 for action in ["accept","complete"]{assert_eq!(h.request("POST",&format!("/requests/{id}/respond"),Some(&staff),json!({"action":action})).await.0,StatusCode::OK);}
 let other=h.switch(&staff,"volunteer2").await;assert_eq!(h.request("GET",&format!("/requests/{id}"),Some(&other),Value::Null).await.0,StatusCode::NOT_FOUND);
 let(_,inbox,_)=h.request("GET","/requests?view=inbox",Some(&other),Value::Null).await;assert!(inbox.as_array().unwrap().is_empty());
}
#[sqlx::test(migrations="./migrations")]async fn team_requests_snapshot_active_members_and_deduplicate_send_retries(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let body=request_body(None,Some(h.dept("Registration").await));
 let(status,sent,_)=h.request("POST","/requests",Some(&hr),body.clone()).await;assert_eq!(status,StatusCode::OK,"{sent}");assert_eq!(sent["recipient_count"],4);
 let(status,retry,_)=h.request("POST","/requests",Some(&hr),body.clone()).await;assert_eq!(status,StatusCode::OK);assert_eq!(sent["id"],retry["id"]);assert_eq!(retry["replayed"],true);
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM notifications WHERE type='service_request'").fetch_one(&h.db).await.unwrap();assert_eq!(count,4);
 let mut different=body;different["body"]=json!("Changed request with reused key");assert_eq!(h.request("POST","/requests",Some(&hr),different).await.0,StatusCode::CONFLICT);
}
#[sqlx::test(migrations="./migrations")]async fn request_sending_enforces_department_capability(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let lead=h.switch(&hr,"lead").await;
 assert_eq!(h.request("POST","/requests",Some(&lead),request_body(None,Some(h.dept("Programming").await))).await.0,StatusCode::OK);
 let(_,targets,_)=h.request("GET","/requests/recipients",Some(&lead),Value::Null).await;assert!(targets["departments"].as_array().unwrap().iter().any(|d|d["name"]=="Registration"));assert!(targets["departments"].as_array().unwrap().iter().any(|d|d["name"]=="Programming"));
 let guest=h.switch(&lead,"applicant").await;assert_eq!(h.request("POST","/requests",Some(&guest),request_body(Some(h.id("staff").await),None)).await.0,StatusCode::FORBIDDEN);
}
#[sqlx::test(migrations="./migrations")]async fn concurrent_team_claims_have_exactly_one_owner(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let(_,sent,_)=h.request("POST","/requests",Some(&hr),request_body(None,Some(h.dept("Registration").await))).await;
 let staff=h.switch(&hr,"staff").await;let another=h.login().await;let lead=h.switch(&another,"lead").await;let path=format!("/requests/{}/respond",sent["id"].as_str().unwrap());
 let(a,b)=tokio::join!(h.request("POST",&path,Some(&staff),json!({"action":"accept"})),h.request("POST",&path,Some(&lead),json!({"action":"accept"})));
 assert!((a.0==StatusCode::OK&&b.0==StatusCode::CONFLICT)||(b.0==StatusCode::OK&&a.0==StatusCode::CONFLICT));
}
#[sqlx::test(migrations="./migrations")]async fn request_notifications_queue_real_outbox_jobs_when_push_is_configured(db:PgPool){
 use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD};use purrsonnel_api::features::push::PushService;
 let mut h=Harness::new(db).await;
 // Fictional fixture key, never used as a deployment credential. No worker/network call is started.
 let private=URL_SAFE_NO_PAD.encode([7u8;32]);let public=URL_SAFE_NO_PAD.encode(web_push::VapidSignatureBuilder::from_base64_no_sub(&private).unwrap().get_public_key());
 let mut state=AppState::new(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(h.db.clone()),Config{dev_auth:true,origin:"http://localhost:5173".into(),bind:"127.0.0.1:3000".into(),default_user:"dev.hr@purrsonnel.local".into(),max_volunteer_minutes:960});
 state.push=Some(PushService::configured(public,private,"mailto:dev@example.invalid".into()).unwrap());h.router=app::router(state);
 let staff=h.id("staff").await;sqlx::query("INSERT INTO push_subscriptions(user_id,endpoint_hash,endpoint,p256dh,auth) VALUES($1,'fixture','https://fcm.googleapis.com/test','fixture','fixture')").bind(staff).execute(&h.db).await.unwrap();
 let hr=h.login().await;let(status,sent,_)=h.request("POST","/requests",Some(&hr),request_body(Some(staff),None)).await;assert_eq!(status,StatusCode::OK,"{sent}");assert_eq!(sent["push_queued"],1);
 let jobs:i64=sqlx::query_scalar("SELECT count(*) FROM push_deliveries WHERE status='pending'").fetch_one(&h.db).await.unwrap();assert_eq!(jobs,1);
 let job:Uuid=sqlx::query_scalar("SELECT id FROM push_deliveries WHERE status='pending' LIMIT 1").fetch_one(&h.db).await.unwrap();
 let sea=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(h.db.clone());
 let row=purrsonnel_api::repositories::push::deliver_one_select_push_deliveries_2(&sea,job).await.unwrap();assert!(row.try_get::<bool>("","active_user").unwrap());
 sqlx::query("UPDATE workspace_memberships SET status='inactive' WHERE user_id=$1 AND workspace_id='00000000-0000-4000-8000-000000000001'").bind(staff).execute(&h.db).await.unwrap();
 let row=purrsonnel_api::repositories::push::deliver_one_select_push_deliveries_2(&sea,job).await.unwrap();assert!(!row.try_get::<bool>("","active_user").unwrap());
 sqlx::query("UPDATE workspace_memberships SET status='active' WHERE user_id=$1 AND workspace_id='00000000-0000-4000-8000-000000000001'").bind(staff).execute(&h.db).await.unwrap();
 let(_,other_status,_)=h.request("POST","/push/subscriptions/status",Some(&hr),json!({"endpoint":"https://fcm.googleapis.com/test"})).await;assert_eq!(other_status["active"],false);
 let owner=h.switch(&hr,"staff").await;let(_,own_status,_)=h.request("POST","/push/subscriptions/status",Some(&owner),json!({"endpoint":"https://fcm.googleapis.com/test"})).await;assert_eq!(own_status["active"],false);
 assert_eq!(h.request("DELETE","/push/subscriptions",Some(&owner),json!({"endpoint":"https://fcm.googleapis.com/test"})).await.0,StatusCode::OK);
 let(_,disabled,_)=h.request("POST","/push/subscriptions/status",Some(&owner),json!({"endpoint":"https://fcm.googleapis.com/test"})).await;assert_eq!(disabled["active"],false);
}
#[sqlx::test(migrations="./migrations")]
async fn push_operator_contact_is_system_admin_only_validated_and_persisted(db:PgPool){
 use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD};use purrsonnel_api::features::push::PushService;
 let mut h=Harness::new(db).await;
 let private=URL_SAFE_NO_PAD.encode([7u8;32]);let public=URL_SAFE_NO_PAD.encode(web_push::VapidSignatureBuilder::from_base64_no_sub(&private).unwrap().get_public_key());
 let mut state=AppState::new(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(h.db.clone()),Config{dev_auth:true,origin:"http://localhost:5173".into(),bind:"127.0.0.1:3000".into(),default_user:"dev.hr@purrsonnel.local".into(),max_volunteer_minutes:960});
 state.push=Some(PushService::configured_without_contact(public.clone(),private.clone()).unwrap());h.router=app::router(state);
 let hr=h.login().await;let base=h.login().await;let sys=h.switch(&base,"sys").await;
 assert_eq!(h.request("GET","/push/admin-config",Some(&hr),Value::Null).await.0,StatusCode::FORBIDDEN);
 assert_eq!(h.request("PUT","/push/admin-config",Some(&sys),json!({"subject":"bad"})).await.0,StatusCode::BAD_REQUEST);
 let(_,before,_)=h.request("GET","/push/config",Some(&hr),Value::Null).await;assert_eq!(before["enabled"],false);
 let(status,result,_)=h.request("PUT","/push/admin-config",Some(&sys),json!({"subject":"mailto:operator@example.org"})).await;assert_eq!(status,StatusCode::OK,"{result}");assert_eq!(result["enabled"],true);
 let(_,settings,_)=h.request("GET","/push/admin-config",Some(&sys),Value::Null).await;assert_eq!(settings["subject"],"mailto:operator@example.org");assert_eq!(settings["key_configured"],true);assert!(settings.get("private_key").is_none());
 let saved:String=sqlx::query_scalar("SELECT subject FROM push_operator_settings WHERE singleton").fetch_one(&h.db).await.unwrap();assert_eq!(saved,"mailto:operator@example.org");
 let mut restarted=AppState::new(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(h.db.clone()),Config{dev_auth:true,origin:"http://localhost:5173".into(),bind:"127.0.0.1:3000".into(),default_user:"dev.hr@purrsonnel.local".into(),max_volunteer_minutes:960});restarted.push=Some(PushService::configured_without_contact(public,private).unwrap());
 assert!(!restarted.push_enabled());purrsonnel_api::features::push::load_operator_contact(&restarted).await.unwrap();assert!(restarted.push_enabled());
}
#[sqlx::test(migrations="./migrations")]async fn phone_alerts_report_unconfigured_server_and_cannot_be_enabled_silently(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;let(_,config,_)=h.request("GET","/push/config",Some(&hr),Value::Null).await;assert_eq!(config["enabled"],false);assert!(config["public_key"].is_null());
 assert_eq!(h.request("POST","/push/subscriptions",Some(&hr),json!({"endpoint":"https://fcm.googleapis.com/test","keys":{"p256dh":"x","auth":"x"}})).await.0,StatusCode::SERVICE_UNAVAILABLE);
}

#[sqlx::test(migrations="./migrations")]async fn request_filters_run_before_pagination_without_expanding_visibility(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;
 for (recipient,title,completed) in [(h.id("staff").await,"Badge delivery",true),(h.id("staff").await,"Badge preparation",false),(h.id("staff2").await,"Badge private conversation",true)]{
  let mut body=request_body(Some(recipient),None);body["title"]=json!(title);
  let(status,sent,_)=h.request("POST","/requests",Some(&hr),body).await;assert_eq!(status,StatusCode::OK,"{sent}");
  if completed{sqlx::query("UPDATE service_requests SET status='completed',completed_at=now() WHERE id=$1::text::uuid").bind(sent["id"].as_str().unwrap()).execute(&h.db).await.unwrap();}
 }
 let staff=h.switch(&hr,"staff").await;
 let(status,rows,_)=h.request("GET","/requests?view=inbox&status=completed&q=badge&page_size=1",Some(&staff),Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(rows.as_array().unwrap().len(),1);assert_eq!(rows[0]["title"],"Badge delivery");
 let(_,next,_)=h.request("GET","/requests?view=inbox&status=completed&q=badge&page_size=1&page=2",Some(&staff),Value::Null).await;assert!(next.as_array().unwrap().is_empty());
 let(_,active,_)=h.request("GET","/requests?view=inbox&status=active&q=BADGE",Some(&staff),Value::Null).await;assert_eq!(active.as_array().unwrap().len(),1);assert_eq!(active[0]["title"],"Badge preparation");
}
#[sqlx::test(migrations="./migrations")]async fn request_search_treats_wildcards_as_text_and_rejects_invalid_filters(db:PgPool){
 let h=Harness::new(db).await;let hr=h.login().await;
 for title in ["Badge 50% stock","Badge desk"]{let mut body=request_body(Some(h.id("staff").await),None);body["title"]=json!(title);assert_eq!(h.request("POST","/requests",Some(&hr),body).await.0,StatusCode::OK);}
 let(_,rows,_)=h.request("GET","/requests?q=%25",Some(&hr),Value::Null).await;assert_eq!(rows.as_array().unwrap().len(),1);assert_eq!(rows[0]["title"],"Badge 50% stock");
 assert_eq!(h.request("GET","/requests?status=not-a-status",Some(&hr),Value::Null).await.0,StatusCode::BAD_REQUEST);
 assert_eq!(h.request("GET",&format!("/requests?q={}","x".repeat(161)),Some(&hr),Value::Null).await.0,StatusCode::BAD_REQUEST);
}
