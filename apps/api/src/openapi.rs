use axum::{extract::State,Json};
use serde::Serialize;
use utoipa::{OpenApi,ToSchema};
use crate::{AppState,error::Result};
#[derive(Serialize,ToSchema)]pub struct Health {status:String}
#[utoipa::path(get,path="/health/live",responses((status=200,description="Process is running",body=Health)))]
pub async fn live()->Json<Health>{Json(Health{status:"live".into()})}
#[utoipa::path(get,path="/health/ready",responses((status=200,description="Database is reachable",body=Health),(status=500,description="Database unavailable")))]
pub async fn ready(State(s):State<AppState>)->Result<Json<Health>>{crate::repositories::openapi::ready_select_policy(&s.db).await?;Ok(Json(Health{status:"ready".into()}))}
#[derive(OpenApi)]#[openapi(info(title="Purrsonnel health API",version="0.1.0",description="Health schema. See docs/API.md for the full authenticated feature API contract."),paths(live,ready),components(schemas(Health)))]
struct HealthApi;
pub async fn document()->Json<serde_json::Value>{
 let mut document=serde_json::to_value(HealthApi::openapi()).expect("OpenAPI is serializable");
 document["info"]["title"]=serde_json::json!("Purrsonnel API");
 document["info"]["description"]=serde_json::json!("Authenticated endpoints use the current browser session. For mutations, obtain csrf_token from /api/v1/auth/me and provide it in X-CSRF-Token. Development bootstrap is available only when enabled. See docs/API.md for field-level constraints.");
 document["components"]["securitySchemes"]=serde_json::json!({"session":{"type":"apiKey","in":"cookie","name":"purrsonnel_session"},"csrf":{"type":"apiKey","in":"header","name":"X-CSRF-Token"}});
 let endpoints=[
  ("/api/v1/auth/me","get","Current session"),("/api/v1/workspaces","get","Accessible workspaces"),("/api/v1/workspaces","post","Create a workspace"),("/api/v1/dashboard","get","Dashboard"),
  ("/api/v1/auth/logout","post","End the current session"),
  ("/api/v1/push/config","get","Phone alert configuration"),("/api/v1/push/subscriptions","post","Enable phone alerts"),("/api/v1/push/subscriptions","delete","Disable phone alerts"),("/api/v1/push/subscriptions/status","post","Check this device's subscription"),
  ("/api/v1/push/admin-config","get","Get operator contact"),("/api/v1/push/admin-config","put","Set operator contact"),
  ("/api/v1/notification-preferences","get","Get notification preferences"),("/api/v1/notification-preferences","put","Update notification preferences"),
  ("/api/v1/workspaces/{workspace}/policies/copy","post","Copy a policy as a draft"),("/api/v1/workspaces/{workspace}/schedules/copy","post","Copy a schedule"),
  ("/api/v1/workspaces/{workspace}/people/share","post","Share an existing person"),("/api/v1/workspaces/{workspace}/members/{user}/role","put","Set a workspace role"),
  ("/api/v1/workspaces/{workspace}/people","post","Create a pending person"),
  ("/api/v1/workspaces/{workspace}/members","get","List workspace members"),("/api/v1/workspaces/{workspace}/members/{user}","put","Update workspace membership"),("/api/v1/workspaces/{workspace}/members/{user}/departments","put","Set workspace departments"),
  ("/api/v1/workspaces/{workspace}/events","get","List workspace events for HR"),
  ("/api/v1/users","get","Search people"),("/api/v1/users","post","Create a pending person in the original workspace"),("/api/v1/users/{id}","get","Person details"),("/api/v1/users/{id}","patch","Edit person"),
  ("/api/v1/organization/tree","get","Organization catalog"),("/api/v1/events","get","Event editions"),("/api/v1/events","post","Create event"),("/api/v1/events/{id}","patch","Edit event"),
  ("/api/v1/schedules","get","List shifts"),("/api/v1/schedules","post","Create shift"),("/api/v1/schedules/staff","get","Find staff for assignment"),("/api/v1/schedules/{id}/claim","post","Claim opening"),("/api/v1/schedules/{id}/assignments","post","Assign staff"),
  ("/api/v1/requests","get","List requests"),("/api/v1/requests","post","Send request"),("/api/v1/requests/{id}","get","Request details"),
  ("/api/v1/positions","get","List positions"),("/api/v1/applications","get","List applications"),("/api/v1/interviews","get","List interviews"),
  ("/api/v1/hiring/approval-settings","get","Get hiring approval settings"),("/api/v1/hiring/approval-settings","put","Set hiring approval settings"),("/api/v1/hiring/authorizations/{user}","put","Authorize a staff member for hiring actions"),
  ("/api/v1/terms/applicable","get","Applicable policies"),("/api/v1/volunteer/entries","get","Volunteer entries"),("/api/v1/volunteer/reports/hours","get","Volunteer hours report"),
  ("/api/v1/permission-thresholds","get","Permission minimum levels"),("/api/v1/permission-thresholds","put","Set permission minimum level"),
  ("/api/v1/notifications","get","List notifications"),("/api/v1/notifications/{id}/read","post","Mark notification read"),
  ("/api/v1/requests/recipients","get","Available request recipients"),("/api/v1/requests/{id}/respond","post","Respond to request"),
  ("/api/v1/requests/{id}/follow-up","get","Request follow-up"),("/api/v1/requests/{id}/follow-up","put","Schedule request follow-up"),("/api/v1/requests/{id}/remind","post","Send request reminder"),
  ("/api/v1/departments","get","List departments"),("/api/v1/departments","post","Create department"),("/api/v1/departments/{id}","get","Department details"),("/api/v1/departments/{id}","patch","Edit department"),
  ("/api/v1/divisions","get","List divisions"),("/api/v1/divisions","post","Create division"),("/api/v1/divisions/{id}","patch","Edit division"),
  ("/api/v1/people-page-fields","get","Directory profile fields"),("/api/v1/profile-fields","get","Profile definitions"),("/api/v1/profile-fields","post","Create profile definition"),("/api/v1/profile-fields/{id}","patch","Show or hide a profile field in the People table"),
  ("/api/v1/users/{id}/profile-fields","get","Person profile fields"),("/api/v1/users/{id}/profile-fields","patch","Update profile fields"),("/api/v1/users/{id}/directs","get","Direct reports"),
  ("/api/v1/skills","get","Workspace skill catalog"),("/api/v1/skills","post","Create a skill"),("/api/v1/users/{id}/skills/{skill}","put","Assign a skill"),("/api/v1/users/{id}/skills/{skill}","delete","Remove a skill"),
  ("/api/v1/default-questions","get","Default application questions"),("/api/v1/default-questions","post","Create a default question"),("/api/v1/default-questions/{id}","patch","Edit a default question"),
  ("/api/v1/users/{id}/service-years","get","Service years"),("/api/v1/users/{id}/export","get","Export person record"),
  ("/api/v1/users/{id}/service-years/{year}","put","Record a service year"),("/api/v1/users/{id}/service-years/{year}","delete","Remove a service year"),
  ("/api/v1/departments/{id}/members","get","Department members"),("/api/v1/departments/{id}/members/{user}","patch","Update team activity"),
  ("/api/v1/levels","get","Personnel levels"),("/api/v1/levels","post","Create personnel level"),("/api/v1/levels/{id}","patch","Edit personnel level"),("/api/v1/position-levels/{id}","patch","Map position level"),
  ("/api/v1/permission-grants","get","List permission grants"),("/api/v1/permission-grants","post","Grant permission"),("/api/v1/permission-grants/{id}","delete","Revoke permission"),
  ("/api/v1/terms","get","List policies"),("/api/v1/terms","post","Create policy"),("/api/v1/terms/compliance","get","Policy compliance"),("/api/v1/terms/{id}/versions","post","Create policy version"),("/api/v1/terms/{id}/publish","post","Publish policy"),("/api/v1/term-versions/{id}/sign","post","Sign policy"),
  ("/api/v1/terms/signatures/access","get","Check signed document access"),("/api/v1/terms/signatures/batch","post","Read signed policy evidence"),
  ("/api/v1/form-templates","get","List application form templates"),("/api/v1/form-templates","post","Create application form template"),("/api/v1/form-templates/{id}/versions","post","Create form template version"),
  ("/api/v1/volunteer/entries","post","Create volunteer entry"),("/api/v1/volunteer/entries/{id}","get","Volunteer entry"),("/api/v1/volunteer/entries/{id}","patch","Edit volunteer entry"),("/api/v1/volunteer/entries/{id}/submit","post","Submit volunteer entry"),("/api/v1/volunteer/entries/{id}/withdraw","post","Withdraw volunteer entry"),("/api/v1/volunteer/entries/{id}/approval-qr","post","Create approval code"),
  ("/api/v1/volunteer/approval-preview","get","Preview volunteer approval"),("/api/v1/volunteer/approval-decisions","post","Decide volunteer approval"),("/api/v1/volunteer/manual-decisions","post","Manual volunteer approval"),
  ("/api/v1/volunteer/entries/{id}/reopen","post","Reopen a reviewed volunteer entry"),
  ("/api/v1/positions","post","Create position"),("/api/v1/positions/{id}","get","Position details"),("/api/v1/positions/{id}","patch","Edit position"),
  ("/api/v1/applications","post","Apply for position"),("/api/v1/applications/{id}","get","Application details"),("/api/v1/applications/{id}","patch","Edit application"),("/api/v1/applications/{id}/submit","post","Submit application"),("/api/v1/applications/{id}/finalize","post","Finalize application"),
  ("/api/v1/interviews","post","Schedule interview"),("/api/v1/interviews/{id}","get","Interview details"),("/api/v1/interviews/{id}","patch","Edit interview"),("/api/v1/interviews/{id}/my-decision","put","Record recommendation"),("/api/v1/interviews/{id}/notes","get","Interview notes"),("/api/v1/interviews/{id}/notes","post","Add interview note"),
  ("/api/v1/interviews/{id}/interviewers","post","Add an interviewer"),("/api/v1/positions/{id}/owner","post","Change the hiring owner"),
  ("/api/v1/saved-lists","get","List saved filters"),("/api/v1/saved-lists","post","Create saved filter"),("/api/v1/saved-lists/{id}","get","Saved filter"),("/api/v1/saved-lists/{id}/run","post","Run saved filter"),
  ("/api/v1/saved-lists/{id}","patch","Edit saved list"),("/api/v1/saved-lists/{id}","delete","Delete saved list"),("/api/v1/bulk-changes/{id}","get","Bulk change details"),
  ("/api/v1/bulk-changes","get","Bulk action history"),("/api/v1/bulk-changes/preview","post","Preview bulk action"),("/api/v1/bulk-changes/execute","post","Execute bulk action"),("/api/v1/audit-events","get","Audit history"),
 ];
 for (path,method,summary) in endpoints {
  let mut operation=serde_json::json!({"summary":summary,"security":[{"session":[]}],"responses":{"200":{"description":"Successful response"},"400":{"description":"Invalid request"},"401":{"description":"Authentication required"},"403":{"description":"Permission denied"}}});
  let parameters:Vec<_>=["id","workspace","user","skill"].into_iter().filter(|name|path.contains(&format!("{{{name}}}"))).map(|name|serde_json::json!({"name":name,"in":"path","required":true,"schema":{"type":"string","format":"uuid"}})).collect();
  if !parameters.is_empty(){operation["parameters"]=serde_json::json!(parameters);}
  if path.contains("{year}") { if !operation["parameters"].is_array(){operation["parameters"]=serde_json::json!([]);} operation["parameters"].as_array_mut().unwrap().push(serde_json::json!({"name":"year","in":"path","required":true,"schema":{"type":"integer","minimum":1990,"maximum":2200}})); }
  if method!="get"{operation["security"]=serde_json::json!([{"session":[],"csrf":[]}]);operation["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","additionalProperties":true}}}});}
  document["paths"][path][method]=operation;
 }
 document["paths"]["/api/v1/schedules"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["event_edition_id","department_id","title","starts_at","ends_at","slots"],"properties":{"event_edition_id":{"type":"string","format":"uuid"},"department_id":{"type":"string","format":"uuid"},"title":{"type":"string","maxLength":160},"starts_at":{"type":"string","format":"date-time"},"ends_at":{"type":"string","format":"date-time"},"location_label":{"type":"string"},"slots":{"type":"integer","minimum":1,"maximum":200}}}}}});
 document["paths"]["/api/v1/workspaces"]["get"]["responses"]["200"]["content"]=serde_json::json!({"application/json":{"schema":{"type":"array","items":{"type":"object","required":["id","name","role"],"properties":{"id":{"type":"string","format":"uuid"},"name":{"type":"string"},"role":{"type":"string","enum":["member","hr","system"]}}}}}});
 document["paths"]["/api/v1/workspaces"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["name"],"properties":{"name":{"type":"string","maxLength":120}}}}}});
 document["paths"]["/api/v1/schedules/{id}/assignments"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["user_id"],"properties":{"user_id":{"type":"string","format":"uuid"}}}}}});
 document["paths"]["/api/v1/permission-thresholds"]["put"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["permission","minimum_rank"],"properties":{"permission":{"type":"string"},"minimum_rank":{"type":["integer","null"],"minimum":1,"maximum":1000}}}}}});
 document["paths"]["/api/v1/profile-fields/{id}"]["patch"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","properties":{"key":{"type":"string","maxLength":60},"label":{"type":"string","maxLength":120},"type":{"type":"string","enum":["text","number","date","boolean","single_select","multi_select","url"]},"max_length":{"type":"integer","minimum":1,"maximum":10000},"visibility":{"type":"string","enum":["self","personnel","sensitive"]},"editable_by":{"type":"string","enum":["self","hr"]},"choices":{"type":"array","items":{"type":"string"}},"show_on_people_page":{"type":"boolean"}},"additionalProperties":false}}}});
 document["paths"]["/api/v1/profile-fields/{id}"]["patch"]["parameters"].as_array_mut().unwrap().push(serde_json::json!({"name":"X-Workspace-Id","in":"header","required":false,"description":"Workspace UUID; defaults to the original FWA workspace","schema":{"type":"string","format":"uuid"}}));
 document["paths"]["/api/v1/workspaces/{workspace}/policies/copy"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["source_workspace_id","term_id","version_id"],"properties":{"source_workspace_id":{"type":"string","format":"uuid"},"term_id":{"type":"string","format":"uuid"},"version_id":{"type":"string","format":"uuid"}}}}}});
 document["paths"]["/api/v1/workspaces/{workspace}/schedules/copy"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["source_workspace_id","source_event_id","target_event_id","department_map"],"properties":{"source_workspace_id":{"type":"string","format":"uuid"},"source_event_id":{"type":"string","format":"uuid"},"target_event_id":{"type":"string","format":"uuid"},"department_map":{"type":"object","additionalProperties":{"type":"string","format":"uuid"}},"offset_seconds":{"type":"integer"}}}}}});
 document["paths"]["/api/v1/workspaces/{workspace}/people/share"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["source_workspace_id","user_id"],"properties":{"source_workspace_id":{"type":"string","format":"uuid"},"user_id":{"type":"string","format":"uuid"}}}}}});
 document["paths"]["/api/v1/workspaces/{workspace}/people"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["display_name"],"properties":{"display_name":{"type":"string","maxLength":120},"email":{"type":["string","null"],"format":"email"}}}}}});
 document["paths"]["/api/v1/workspaces/{workspace}/members/{user}/role"]["put"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["role"],"properties":{"role":{"type":"string","enum":["member","hr"]}}}}}});
 document["paths"]["/api/v1/workspaces/{workspace}/members/{user}"]["put"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["status","volunteer_eligible"],"properties":{"status":{"type":"string","enum":["pending_identity","active","inactive","former"]},"personnel_level_id":{"type":["string","null"],"format":"uuid"},"volunteer_eligible":{"type":"boolean"}}}}}});
 document["paths"]["/api/v1/workspaces/{workspace}/members/{user}/departments"]["put"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["department_ids"],"properties":{"department_ids":{"type":"array","maxItems":20,"uniqueItems":true,"items":{"type":"string","format":"uuid"}},"primary_department_id":{"type":["string","null"],"format":"uuid"}}}}}});
 document["paths"]["/api/v1/schedules/{id}/claim"]["post"].as_object_mut().unwrap().remove("requestBody");
 for method in ["put","delete"] { document["paths"]["/api/v1/users/{id}/skills/{skill}"][method].as_object_mut().unwrap().remove("requestBody"); }
 document["paths"]["/api/v1/skills"]["post"]["requestBody"]=serde_json::json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["name"],"properties":{"name":{"type":"string","maxLength":80}},"additionalProperties":false}}}});
 document["paths"]["/api/v1/schedules"]["get"]["parameters"]=serde_json::json!([{"name":"event_id","in":"query","required":false,"schema":{"type":"string","format":"uuid"}}]);
 document["paths"]["/api/v1/schedules/staff"]["get"]["parameters"]=serde_json::json!([{"name":"department_id","in":"query","required":true,"description":"Department whose schedule the caller may edit","schema":{"type":"string","format":"uuid"}}]);
 for (path,method) in [("/api/v1/organization/tree","get"),("/api/v1/departments","get"),("/api/v1/departments","post"),("/api/v1/divisions","get"),("/api/v1/divisions","post"),("/api/v1/events","get"),("/api/v1/events","post"),("/api/v1/events/{id}","patch"),("/api/v1/schedules","get"),("/api/v1/schedules","post"),("/api/v1/schedules/staff","get"),("/api/v1/schedules/{id}/claim","post"),("/api/v1/schedules/{id}/assignments","post"),("/api/v1/terms","get"),("/api/v1/terms","post"),("/api/v1/terms/applicable","get"),("/api/v1/terms/compliance","get"),("/api/v1/terms/{id}/versions","post"),("/api/v1/terms/{id}/publish","post"),("/api/v1/term-versions/{id}/sign","post")] {
  let operation=&mut document["paths"][path][method];
  if !operation["parameters"].is_array(){operation["parameters"]=serde_json::json!([]);}
  operation["parameters"].as_array_mut().unwrap().push(serde_json::json!({"name":"X-Workspace-Id","in":"header","required":false,"description":"Workspace UUID; defaults to the original FWA workspace","schema":{"type":"string","format":"uuid"}}));
 }
 // Every API operation accepts the workspace header; keep Swagger's "Try it out"
 // usable in NYFF as well as the original workspace without duplicate parameters.
 if let Some(paths)=document["paths"].as_object_mut() {
  for (path,item) in paths {
   if !path.starts_with("/api/v1/") {continue;}
   if let Some(methods)=item.as_object_mut() { for operation in methods.values_mut() {
    if !operation["parameters"].is_array() {operation["parameters"]=serde_json::json!([]);}
    let parameters=operation["parameters"].as_array_mut().unwrap();
    if !parameters.iter().any(|parameter|parameter["name"]=="X-Workspace-Id") {
     parameters.push(serde_json::json!({"name":"X-Workspace-Id","in":"header","required":false,"description":"Workspace UUID; defaults to FWA","schema":{"type":"string","format":"uuid"}}));
    }
   }}
  }
 }
 crate::openapi_contracts::enrich(&mut document);
 crate::openapi_responses::enrich(&mut document);
 Json(document)
}
