//! Response contracts and query parameters for the authenticated HTTP API.
//!
//! Fields that depend on the caller's permissions are optional. The API may
//! add fields to database-backed records; clients must tolerate additions.
use serde_json::{json, Value};

fn reference(name: &str) -> Value {
    json!({"$ref":format!("#/components/schemas/{name}")})
}

fn response(document: &mut Value, path: &str, method: &str, schema: Value) {
    document["paths"][path][method]["responses"]["200"]["content"] =
        json!({"application/json":{"schema":schema}});
}

fn query(document: &mut Value, path: &str, name: &str, schema: Value, description: &str, required: bool) {
    document["paths"][path]["get"]["parameters"].as_array_mut().expect("operation parameters")
        .push(json!({"name":name,"in":"query","required":required,"schema":schema,"description":description}));
}

pub fn enrich(document: &mut Value) {
    let uuid = json!({"type":"string","format":"uuid"});
    let nullable_uuid = json!({"type":["string","null"],"format":"uuid"});
    let string = json!({"type":"string"});
    let nullable_string = json!({"type":["string","null"]});
    let time = json!({"type":"string","format":"date-time"});
    let nullable_time = json!({"type":["string","null"],"format":"date-time"});
    let boolean = json!({"type":"boolean"});
    let integer = json!({"type":"integer"});
    let flexible = json!({"type":"object","additionalProperties":true});
    let list = |item: Value| json!({"type":"array","items":item});
    let schemas = [
        ("IdResult", json!({"type":"object","required":["id"],"properties":{"id":uuid}})),
        ("OkResult", json!({"type":"object","required":["ok"],"properties":{"ok":boolean,"replayed":boolean}})),
        ("Person", json!({"type":"object","required":["id","display_name","status"],"properties":{"id":uuid,"workspace_id":uuid,"display_name":string,"status":string,"myfwa_id":nullable_string,"department":nullable_string,"level":nullable_string,"volunteer_eligible":boolean,"verified_years":integer,"profile_fields":flexible,"managers":list(flexible.clone()),"sensitive":{"type":["object","null"],"description":"Present only when the caller may read sensitive identity fields."}}})),
        ("Department",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"name":string,"slug":string,"division_id":nullable_uuid,"lead_user_id":nullable_uuid,"lead_name":nullable_string,"description":string,"active":boolean,"member_count":integer}})),
        ("Division",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"name":string,"lead_user_id":nullable_uuid,"description":string,"active":boolean}})),
        ("Event",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"name":string,"year":integer,"starts_at":nullable_time,"ends_at":nullable_time,"active":boolean}})),
        ("PersonnelLevel",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"slug":string,"label":string,"rank":integer,"active":boolean}})),
        ("ProfileField",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"key":string,"label":string,"type":string,"visibility":string,"editable_by":string,"active":boolean,"show_on_people_page":boolean,"choices_json":list(string.clone()),"validation_json":flexible}})),
        ("Position",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"title":string,"department_id":uuid,"department":string,"personnel_level_id":nullable_uuid,"hiring_owner_user_id":uuid,"owner_name":string,"description_markdown":string,"status":string,"application_count":{"type":["integer","null"],"description":"Null when the caller cannot review applications."},"opened_at":nullable_time,"closes_at":nullable_time,"questions":list(flexible.clone())}})),
        ("Application",json!({"type":"object","properties":{"id":uuid,"position_posting_id":uuid,"applicant_user_id":uuid,"applicant_name":string,"position":string,"department":string,"department_id":uuid,"status":string,"submitted_at":nullable_time,"submitted_myfwa_id":nullable_string,"created_at":time,"answers_json":{"type":"object","description":"Detail response only; sensitive answers may be removed."}}})),
        ("Interview",json!({"type":"object","properties":{"id":uuid,"application_id":uuid,"applicant_user_id":uuid,"applicant_name":string,"position":string,"department_id":uuid,"scheduled_start_at":time,"scheduled_end_at":time,"timezone":string,"location_label":string,"location_url":nullable_string,"status":string,"panel":list(json!({"type":"object","properties":{"user_id":uuid,"display_name":string,"response":string}}))}})),
        ("VolunteerEntry",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"volunteer_user_id":uuid,"volunteer_name":string,"event_edition_id":nullable_uuid,"event":nullable_string,"department_id":uuid,"department":string,"work_date":{"type":"string","format":"date"},"minutes_worked":integer,"work_description":string,"status":string,"submitted_at":nullable_time,"decided_at":nullable_time,"decision_note":nullable_string,"version":integer}})),
        ("VolunteerHours",json!({"type":"object","properties":{"user_id":uuid,"display_name":string,"event_edition_id":nullable_uuid,"event":nullable_string,"department":string,"minutes":integer}})),
        ("Policy",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"title":string,"audience":string,"active":boolean,"minimum_personnel_rank":{"type":["integer","null"]},"requires_volunteer":{"type":["boolean","null"]},"versions":list(flexible.clone())}})),
        ("ApplicablePolicy",json!({"type":"object","properties":{"id":uuid,"version_id":uuid,"version_number":integer,"title":string,"audience":string,"body_markdown":string,"body_sha256":string,"published_at":time,"signed_at":nullable_time,"typed_name":nullable_string,"signature_svg":nullable_string,"fields":list(flexible.clone()),"answers":{"type":["object","null"]}}})),
        ("Compliance",json!({"type":"object","properties":{"user_id":uuid,"display_name":string,"term_id":uuid,"title":string,"version_number":integer,"signed_at":nullable_time}})),
        ("ServiceRequest",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"sender_user_id":uuid,"sender_name":string,"recipient_user_id":nullable_uuid,"recipient_department_id":nullable_uuid,"recipient_name":nullable_string,"title":string,"body":string,"urgency":string,"status":string,"assigned_to_user_id":nullable_uuid,"due_at":nullable_time,"created_at":time,"completed_at":nullable_time,"recipient_count":integer,"is_recipient":boolean}})),
        ("Notification",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"recipient_user_id":uuid,"type":string,"payload_json":flexible,"read_at":nullable_time,"created_at":time}})),
        ("AuditEvent",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"actor_user_id":nullable_uuid,"actor_name":nullable_string,"action":string,"resource_type":string,"resource_id":nullable_uuid,"before_json":{},"after_json":{},"created_at":time}})),
        ("SavedList",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"owner_user_id":uuid,"name":string,"shared_scope":string,"filter_ast_json":flexible}})),
        ("BulkJob",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"creator_user_id":uuid,"status":string,"preview_count":integer,"operation_json":flexible,"created_at":time,"results_json":list(flexible.clone())}})),
        ("Skill",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"name":string}})),
        ("Question",json!({"type":"object","properties":{"id":uuid,"key":string,"label":string,"type":string,"required":boolean,"sensitive":boolean,"sort_order":integer,"max_length":integer}})),
        ("NotificationPreferences",json!({"type":"object","properties":{"request_alerts":{"type":"string","enum":["all","urgent","off"]},"quiet_enabled":boolean,"timezone":string,"quiet_start":integer,"quiet_end":integer}})),
        ("ServiceYear",json!({"type":"object","properties":{"id":uuid,"user_id":uuid,"year":integer,"verification_status":string,"verified_by_user_id":nullable_uuid}})),
        ("FormTemplate",json!({"type":"object","properties":{"id":uuid,"workspace_id":uuid,"name":string,"department_id":nullable_uuid,"active":boolean,"versions":list(flexible.clone())}})),
    ];
    for (name, schema) in schemas { document["components"]["schemas"][name] = schema; }
    document["components"]["schemas"]["PeopleFilter"] = json!({"type":"object","description":"A bounded filter expression. Groups use args, not uses arg, and comparisons use field and value (or min/max for range). Maximum nesting depth is 8.","required":["op"],"properties":{"op":{"type":"string","enum":["and","or","not","eq","in","contains","range","is_null"]},"field":{"type":"string","enum":["display_name","status","volunteer_eligible","level","department","verified_years","myfwa_id"]},"value":{},"min":{"type":"number"},"max":{"type":"number"},"arg":reference("PeopleFilter"),"args":{"type":"array","maxItems":20,"items":reference("PeopleFilter")}},"example":{"op":"eq","field":"status","value":"active"}});
    document["components"]["schemas"]["BulkOperation"] = json!({"type":"object","required":["field","value"],"properties":{"field":{"type":"string","enum":["status","volunteer_eligible","primary_department_id","personnel_level_id","profile_field"]},"field_id":{"type":"string","format":"uuid","description":"Required when field is profile_field."},"value":{"description":"A value valid for the selected field; profile fields are validated against their definition."}},"example":{"field":"status","value":"active"}});
    for (path,method,field) in [("/api/v1/saved-lists","post","filter_ast_json"),("/api/v1/saved-lists/{id}","patch","filter_ast_json"),("/api/v1/bulk-changes/preview","post","filter")] {
        document["paths"][path][method]["requestBody"]["content"]["application/json"]["schema"]["properties"][field]=reference("PeopleFilter");
    }
    document["paths"]["/api/v1/bulk-changes/preview"]["post"]["requestBody"]["content"]["application/json"]["schema"]["properties"]["operation"]=reference("BulkOperation");

    for (path,name) in [
        ("/api/v1/departments","Department"),("/api/v1/divisions","Division"),("/api/v1/events","Event"),
        ("/api/v1/workspaces/{workspace}/events","Event"),("/api/v1/levels","PersonnelLevel"),
        ("/api/v1/profile-fields","ProfileField"),("/api/v1/people-page-fields","ProfileField"),
        ("/api/v1/positions","Position"),("/api/v1/applications","Application"),("/api/v1/interviews","Interview"),
        ("/api/v1/volunteer/entries","VolunteerEntry"),("/api/v1/volunteer/reports/hours","VolunteerHours"),
        ("/api/v1/terms","Policy"),("/api/v1/terms/applicable","ApplicablePolicy"),("/api/v1/terms/compliance","Compliance"),
        ("/api/v1/requests","ServiceRequest"),("/api/v1/notifications","Notification"),("/api/v1/audit-events","AuditEvent"),
        ("/api/v1/saved-lists","SavedList"),("/api/v1/bulk-changes","BulkJob"),("/api/v1/skills","Skill"),
        ("/api/v1/default-questions","Question"),("/api/v1/users/{id}/service-years","ServiceYear"),
        ("/api/v1/form-templates","FormTemplate"),
    ] { response(document,path,"get",list(reference(name))); }
    for (path,name) in [
        ("/api/v1/departments/{id}","Department"),("/api/v1/users/{id}","Person"),
        ("/api/v1/positions/{id}","Position"),("/api/v1/applications/{id}","Application"),
        ("/api/v1/interviews/{id}","Interview"),("/api/v1/volunteer/entries/{id}","VolunteerEntry"),
        ("/api/v1/volunteer/approval-preview","VolunteerEntry"),("/api/v1/requests/{id}","ServiceRequest"),
        ("/api/v1/saved-lists/{id}","SavedList"),("/api/v1/bulk-changes/{id}","BulkJob"),
        ("/api/v1/notification-preferences","NotificationPreferences"),
    ] { response(document,path,"get",reference(name)); }
    for path in ["/api/v1/departments","/api/v1/divisions","/api/v1/events","/api/v1/levels","/api/v1/profile-fields","/api/v1/skills","/api/v1/default-questions","/api/v1/positions","/api/v1/applications","/api/v1/interviews","/api/v1/interviews/{id}/notes","/api/v1/schedules","/api/v1/volunteer/entries","/api/v1/saved-lists","/api/v1/form-templates","/api/v1/form-templates/{id}/versions","/api/v1/terms/{id}/versions"] {
        response(document,path,"post",reference("IdResult"));
    }
    for (path,method) in [
        ("/api/v1/auth/logout","post"),("/api/v1/notification-preferences","put"),("/api/v1/push/subscriptions","post"),("/api/v1/push/subscriptions","delete"),
        ("/api/v1/users/{id}","patch"),("/api/v1/users/{id}/profile-fields","patch"),("/api/v1/users/{id}/service-years/{year}","put"),("/api/v1/users/{id}/service-years/{year}","delete"),
        ("/api/v1/users/{id}/skills/{skill}","put"),("/api/v1/users/{id}/skills/{skill}","delete"),
        ("/api/v1/workspaces/{workspace}/members/{user}","put"),("/api/v1/workspaces/{workspace}/members/{user}/role","put"),("/api/v1/workspaces/{workspace}/members/{user}/departments","put"),
        ("/api/v1/departments/{id}","patch"),("/api/v1/departments/{id}/members/{user}","patch"),("/api/v1/divisions/{id}","patch"),("/api/v1/events/{id}","patch"),
        ("/api/v1/profile-fields/{id}","patch"),("/api/v1/levels/{id}","patch"),("/api/v1/position-levels/{id}","patch"),("/api/v1/permission-thresholds","put"),("/api/v1/permission-grants/{id}","delete"),
        ("/api/v1/terms/{id}/publish","post"),("/api/v1/positions/{id}","patch"),("/api/v1/positions/{id}/owner","post"),("/api/v1/default-questions/{id}","patch"),
        ("/api/v1/applications/{id}","patch"),("/api/v1/applications/{id}/submit","post"),("/api/v1/interviews/{id}","patch"),("/api/v1/interviews/{id}/my-decision","put"),("/api/v1/interviews/{id}/interviewers","post"),
        ("/api/v1/volunteer/entries/{id}","patch"),("/api/v1/volunteer/entries/{id}/submit","post"),("/api/v1/volunteer/entries/{id}/withdraw","post"),("/api/v1/volunteer/entries/{id}/reopen","post"),
        ("/api/v1/volunteer/approval-decisions","post"),("/api/v1/volunteer/manual-decisions","post"),("/api/v1/schedules/{id}/claim","post"),("/api/v1/schedules/{id}/assignments","post"),
        ("/api/v1/notifications/{id}/read","post"),("/api/v1/requests/{id}/follow-up","put"),("/api/v1/saved-lists/{id}","patch"),("/api/v1/saved-lists/{id}","delete"),
    ] { response(document,path,method,reference("OkResult")); }

    response(document,"/api/v1/organization/tree","get",json!({"type":"object","properties":{"departments":list(reference("Department")),"divisions":list(reference("Division")),"events":list(reference("Event")),"levels":list(reference("PersonnelLevel")),"position_levels":list(flexible.clone()),"volunteer_max_minutes":integer}}));
    response(document,"/api/v1/push/config","get",json!({"type":"object","properties":{"enabled":boolean,"public_key":nullable_string}}));
    response(document,"/api/v1/push/admin-config","get",json!({"type":"object","properties":{"subject":nullable_string,"key_configured":boolean,"enabled":boolean}}));
    response(document,"/api/v1/push/admin-config","put",json!({"type":"object","properties":{"ok":boolean,"enabled":boolean}}));
    response(document,"/api/v1/push/subscriptions/status","post",json!({"type":"object","properties":{"active":boolean}}));
    response(document,"/api/v1/volunteer/entries/{id}/approval-qr","post",json!({"type":"object","properties":{"url":{"type":"string","format":"uri"},"expires_at":time}}));
    response(document,"/api/v1/requests/recipients","get",json!({"type":"object","properties":{"departments":list(json!({"type":"object","properties":{"id":uuid,"name":string,"recipient_count":integer}})),"people":list(json!({"type":"object","properties":{"id":uuid,"display_name":string,"department":nullable_string}}))}}));
    response(document,"/api/v1/users/{id}/directs","get",list(json!({"type":"object","properties":{"id":uuid,"display_name":string,"department":nullable_string}})));
    response(document,"/api/v1/saved-lists/{id}/run","post",json!({"type":"object","properties":{"total":integer,"items":list(reference("Person"))}}));
    response(document,"/api/v1/terms","post",json!({"type":"object","properties":{"id":uuid,"version_id":uuid}}));
    response(document,"/api/v1/requests/{id}/respond","post",json!({"type":"object","properties":{"ok":boolean,"status":string}}));
    response(document,"/api/v1/requests/{id}/remind","post",json!({"type":"object","properties":{"ok":boolean,"recipient_count":integer}}));
    response(document,"/api/v1/applications/{id}/finalize","post",json!({"type":"object","properties":{"ok":boolean,"status":string,"user_id":uuid,"replayed":boolean}}));
    response(document,"/api/v1/hiring/approval-settings","get",json!({"type":"object","properties":{"can_manage":boolean,"require_interview_approval":boolean,"require_hiring_approval":boolean,"authorizations":list(json!({"type":"object","properties":{"user_id":uuid,"display_name":string,"can_schedule_interviews":boolean,"can_approve_applications":boolean}}))}}));
    response(document,"/api/v1/hiring/approval-settings","put",reference("OkResult"));
    response(document,"/api/v1/terms/signatures/access","get",json!({"type":"object","properties":{"can_view_others":boolean}}));
    response(document,"/api/v1/terms/signatures/batch","post",list(json!({"type":"object","properties":{"id":uuid,"user_id":uuid,"title":string,"version_number":integer,"body_markdown":string,"typed_name":string,"legal_name":nullable_string,"signature_svg":nullable_string,"signed_at":time,"document_sha256":string,"answers":flexible,"fields":list(flexible.clone())}})));
    response(document,"/api/v1/hiring/authorizations/{user}","put",reference("OkResult"));
    response(document,"/api/v1/workspaces","post",json!({"type":"object","properties":{"id":uuid,"name":string}}));
    response(document,"/api/v1/workspaces/{workspace}/policies/copy","post",reference("IdResult"));
    response(document,"/api/v1/workspaces/{workspace}/people/share","post",json!({"type":"object","properties":{"added":boolean}}));
    response(document,"/api/v1/workspaces/{workspace}/people","post",json!({"type":"object","properties":{"id":uuid,"status":string}}));
    response(document,"/api/v1/users","post",json!({"type":"object","properties":{"id":uuid,"application_id":nullable_uuid,"status":string}}));
    response(document,"/api/v1/permission-grants","post",reference("IdResult"));
    response(document,"/api/v1/permission-grants","get",json!({"type":"object","properties":{"permissions":list(string.clone()),"items":list(json!({"type":"object","properties":{"id":uuid,"user_id":uuid,"display_name":string,"permission":string,"scope_type":string,"scope_id":nullable_uuid}}))}}));
    response(document,"/api/v1/permission-thresholds","get",list(json!({"type":"object","properties":{"permission":string,"minimum_rank":integer}})));
    response(document,"/api/v1/departments/{id}/members","get",list(json!({"type":"object","properties":{"id":uuid,"display_name":string,"membership_status":string}})));
    response(document,"/api/v1/schedules/staff","get",list(json!({"type":"object","properties":{"id":uuid,"display_name":string}})));
    response(document,"/api/v1/workspaces/{workspace}/members","get",list(json!({"type":"object","properties":{"user_id":uuid,"display_name":string,"email":nullable_string,"role":string,"status":string,"personnel_level_id":nullable_uuid,"primary_department_id":nullable_uuid,"volunteer_eligible":boolean,"departments":list(uuid.clone())}})));
    response(document,"/api/v1/users/{id}/profile-fields","get",list(json!({"type":"object","properties":{"id":uuid,"key":string,"label":string,"type":string,"choices":list(string.clone()),"editable_by":string,"max_length":{"type":["integer","null"]},"value":{}}})));
    response(document,"/api/v1/interviews/{id}/notes","get",list(json!({"type":"object","properties":{"id":uuid,"interview_id":uuid,"author_user_id":uuid,"body":string,"visibility":string,"created_at":time}})));
    response(document,"/api/v1/requests","post",json!({"type":"object","properties":{"id":uuid,"recipient_count":integer,"push_queued":integer,"push_suppressed":integer,"push_enabled":boolean,"replayed":boolean}}));
    response(document,"/api/v1/requests/{id}/follow-up","get",json!({"type":"object","properties":{"follow_up":{"type":["object","null"]},"activity":list(flexible.clone()),"delivery":{"type":["array","null"],"items":flexible}}}));
    response(document,"/api/v1/bulk-changes/preview","post",json!({"type":"object","properties":{"id":uuid,"count":integer,"targets":list(flexible.clone()),"operation":flexible,"expires_in_minutes":integer}}));
    response(document,"/api/v1/bulk-changes/execute","post",json!({"type":"object","properties":{"status":string,"results":list(json!({"type":"object","properties":{"id":uuid,"status":string}}))}}));
    response(document,"/api/v1/dashboard","get",json!({"type":"object","properties":{"counts":{"type":"object","properties":{"incoming_requests":integer,"people":integer,"staff":integer,"pending_approvals":integer,"applications":integer,"volunteer_minutes":integer,"pending_terms":integer}},"departments":list(json!({"type":"object","properties":{"name":string,"count":integer}})),"notifications":list(flexible.clone())}}));
    response(document,"/api/v1/term-versions/{id}/sign","post",json!({"type":"object","description":"The immutable signature receipt. A retry returns the existing receipt.","properties":{"id":uuid,"term_version_id":uuid,"user_id":uuid,"typed_name":string,"signed_at":time}}));
    response(document,"/api/v1/workspaces/{workspace}/schedules/copy","post",json!({"type":"object","description":"Counts of copied shifts and assignments and skipped assignments.","properties":{"shifts":integer,"assignments":integer,"skipped_assignments":integer}}));
    response(document,"/api/v1/users/{id}/export","get",json!({"type":"object","description":"Sensitive workspace-scoped subject export. Interview evidence depends on permissions.","properties":{"person":flexible,"directory":reference("Person"),"service_years":list(reference("ServiceYear")),"custom_fields":list(flexible.clone()),"terms_evidence":list(flexible.clone()),"volunteer_entries":list(reference("VolunteerEntry")),"volunteer_decisions":list(flexible.clone()),"volunteer_adjustments":list(flexible.clone()),"department_history":list(flexible.clone()),"manager_history":list(flexible.clone()),"shift_assignments":list(flexible.clone()),"applications":list(reference("Application")),"interviews":list(reference("Interview")),"interview_notes":list(flexible.clone()),"application_decisions":list(flexible.clone())}}));

    for (name,schema,description) in [
        ("department",uuid.clone(),"Filter by department membership"),("division",uuid.clone(),"Filter by division"),("level",uuid.clone(),"Filter by personnel level"),("status",string.clone(),"Filter by membership status"),
        ("volunteer",boolean.clone(),"Filter by volunteer eligibility"),("year",integer.clone(),"Filter by verified service year"),("skill",string.clone(),"Filter by skill"),("manager",uuid.clone(),"Filter by manager"),("pending_terms",boolean.clone(),"Filter by pending policy acknowledgments"),
    ] { query(document,"/api/v1/users",name,schema,description,false); }
    query(document,"/api/v1/interviews","application_id",uuid.clone(),"Restrict interviews to an application",false);
    query(document,"/api/v1/volunteer/approval-preview","token",string.clone(),"Opaque approval token",true);
}
