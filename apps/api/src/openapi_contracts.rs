//! Field-level contracts for the most frequently integrated workflows.
//!
//! These describe the same request DTOs validated by the handlers. Keep the
//! required fields and enums synchronized with those DTOs and their tests.
use serde_json::{json, Value};

pub fn enrich(document: &mut Value) {
    let uuid=json!({"type":"string","format":"uuid"});
    let optional_uuid=json!({"type":["string","null"],"format":"uuid"});
    let date_time=json!({"type":"string","format":"date-time"});
    let optional_time=json!({"type":["string","null"],"format":"date-time"});
    let text=json!({"type":"string"});
    let boolean=json!({"type":"boolean"});
    let object=json!({"type":"object","additionalProperties":true});
    let contracts = [
        ("/api/v1/terms/signatures/batch","post",json!({"type":"object","required":["signature_ids"],"properties":{"signature_ids":{"type":"array","minItems":1,"maxItems":100,"uniqueItems":true,"items":uuid}},"additionalProperties":false})),
        ("/api/v1/hiring/approval-settings","put",json!({"type":"object","required":["require_interview_approval","require_hiring_approval"],"properties":{"require_interview_approval":boolean,"require_hiring_approval":boolean},"additionalProperties":false})),
        ("/api/v1/hiring/authorizations/{user}","put",json!({"type":"object","required":["can_schedule_interviews","can_approve_applications"],"properties":{"can_schedule_interviews":boolean,"can_approve_applications":boolean},"additionalProperties":false})),
        ("/api/v1/push/admin-config","put",json!({"type":"object","required":["subject"],"properties":{"subject":{"type":"string","description":"Operator contact as mailto: address or HTTPS URL","maxLength":500}},"additionalProperties":false})),
        ("/api/v1/users","post",json!({"type":"object","required":["display_name"],"properties":{"display_name":{"type":"string","maxLength":120},"email":{"type":["string","null"],"format":"email"},"position_posting_id":optional_uuid,"unverified_myfwa_id":{"type":["string","null"]},"answers_json":{"type":["object","null"],"additionalProperties":true}},"additionalProperties":false})),
        ("/api/v1/push/subscriptions","post",json!({"type":"object","required":["endpoint","keys"],"properties":{"endpoint":{"type":"string","format":"uri"},"keys":{"type":"object","required":["p256dh","auth"],"properties":{"p256dh":text,"auth":text},"additionalProperties":false}},"additionalProperties":false})),
        ("/api/v1/push/subscriptions","delete",json!({"type":"object","required":["endpoint"],"properties":{"endpoint":{"type":"string","format":"uri"}},"additionalProperties":false})),
        ("/api/v1/push/subscriptions/status","post",json!({"type":"object","required":["endpoint"],"properties":{"endpoint":{"type":"string","format":"uri"}},"additionalProperties":false})),
        ("/api/v1/notification-preferences","put",json!({"type":"object","required":["request_alerts","quiet_enabled","timezone","quiet_start","quiet_end"],"properties":{"request_alerts":{"type":"string","enum":["all","urgent","off"]},"quiet_enabled":boolean,"timezone":text,"quiet_start":{"type":"integer","minimum":0,"maximum":1439},"quiet_end":{"type":"integer","minimum":0,"maximum":1439}},"additionalProperties":false})),
        ("/api/v1/users/{id}/service-years/{year}","put",json!({"type":"object","required":["verification_status"],"properties":{"verification_status":{"type":"string","enum":["verified","self_reported"]}},"additionalProperties":false})),
        ("/api/v1/departments/{id}/members/{user}","patch",json!({"type":"object","required":["membership_status"],"properties":{"membership_status":{"type":"string","enum":["active","inactive"]}},"additionalProperties":false})),
        ("/api/v1/volunteer/entries/{id}/reopen","post",json!({"type":"object","required":["reason"],"properties":{"reason":text},"additionalProperties":false})),
        ("/api/v1/interviews/{id}/interviewers","post",json!({"type":"object","required":["interviewer_user_id"],"properties":{"interviewer_user_id":uuid},"additionalProperties":false})),
        ("/api/v1/positions/{id}/owner","post",json!({"type":"object","required":["hiring_owner_user_id","reason"],"properties":{"hiring_owner_user_id":uuid,"reason":text},"additionalProperties":false})),
        ("/api/v1/form-templates","post",json!({"type":"object","required":["name","schema"],"properties":{"name":text,"department_id":optional_uuid,"schema":{"type":"array","items":object}},"additionalProperties":false})),
        ("/api/v1/form-templates/{id}/versions","post",json!({"type":"object","required":["schema"],"properties":{"schema":{"type":"array","items":object}},"additionalProperties":false})),
        ("/api/v1/saved-lists/{id}","patch",json!({"type":"object","required":["name","filter_ast_json","shared_scope"],"properties":{"name":text,"filter_ast_json":object,"shared_scope":{"type":"string","enum":["private","hr"]}},"additionalProperties":false})),
        ("/api/v1/users/{id}","patch",json!({"type":"object","properties":{"display_name":text,"status":{"type":"string","enum":["active","inactive","former"]},"volunteer_eligible":boolean,"personnel_level_id":uuid,"department_ids":{"type":"array","items":uuid},"primary_department_id":uuid,"manager_id":uuid,"clear_manager":boolean},"additionalProperties":false})),
        ("/api/v1/users/{id}/profile-fields","patch",json!({"type":"object","required":["values"],"properties":{"values":{"type":"object","description":"Map profile field UUIDs to values matching their definitions.","additionalProperties":true}},"additionalProperties":false})),
        ("/api/v1/departments","post",json!({"type":"object","required":["name","slug"],"properties":{"name":text,"slug":text,"division_id":uuid,"description":text,"lead_user_id":uuid},"additionalProperties":false})),
        ("/api/v1/departments/{id}","patch",json!({"type":"object","properties":{"name":text,"description":text,"lead_user_id":uuid,"clear_lead":boolean,"active":boolean},"additionalProperties":false})),
        ("/api/v1/divisions","post",json!({"type":"object","required":["name"],"properties":{"name":text,"description":text}})),
        ("/api/v1/divisions/{id}","patch",json!({"type":"object","properties":{"name":text,"description":text,"lead_user_id":uuid,"clear_lead":boolean,"active":boolean},"additionalProperties":false})),
        ("/api/v1/events","post",json!({"type":"object","required":["name","year"],"properties":{"name":text,"year":{"type":"integer","minimum":2000,"maximum":2100},"starts_at":date_time,"ends_at":date_time,"active":boolean},"additionalProperties":false})),
        ("/api/v1/events/{id}","patch",json!({"type":"object","properties":{"name":text,"year":{"type":"integer","minimum":2000,"maximum":2100},"starts_at":{"type":["string","null"],"format":"date-time"},"ends_at":{"type":["string","null"],"format":"date-time"},"active":boolean},"additionalProperties":false})),
        ("/api/v1/levels","post",json!({"type":"object","required":["label","slug","rank"],"properties":{"label":text,"slug":text,"rank":{"type":"integer","minimum":1,"maximum":1000}},"additionalProperties":false})),
        ("/api/v1/levels/{id}","patch",json!({"type":"object","required":["label","slug","rank"],"properties":{"label":text,"slug":text,"rank":{"type":"integer","minimum":1,"maximum":1000}},"additionalProperties":false})),
        ("/api/v1/profile-fields","post",json!({"type":"object","required":["key","label","type"],"properties":{"key":text,"label":text,"type":{"type":"string","enum":["text","number","date","boolean","single_select","multi_select","url"]},"choices":{"type":"array","items":text},"visibility":{"type":"string","enum":["self","personnel","sensitive"]},"editable_by":{"type":"string","enum":["self","hr"]},"max_length":{"type":"integer","minimum":1,"maximum":10000},"show_on_people_page":boolean},"additionalProperties":false})),
        ("/api/v1/default-questions","post",json!({"type":"object","required":["key","label","type","required","sensitive"],"properties":{"key":text,"label":text,"type":text,"required":boolean,"sensitive":boolean},"additionalProperties":false})),
        ("/api/v1/default-questions/{id}","patch",json!({"type":"object","required":["key","label","type","required","sensitive"],"properties":{"key":text,"label":text,"type":text,"required":boolean,"sensitive":boolean},"additionalProperties":false})),
        ("/api/v1/position-levels/{id}","patch",json!({"type":"object","required":["personnel_level_id"],"properties":{"personnel_level_id":uuid},"additionalProperties":false})),
        ("/api/v1/permission-grants","post",json!({"type":"object","required":["user_id","permission","scope_type"],"properties":{"user_id":uuid,"permission":text,"scope_type":{"type":"string","enum":["global","department","division"]},"scope_id":optional_uuid},"additionalProperties":false})),
        ("/api/v1/positions","post",json!({"type":"object","required":["title","department_id","is_leadership","description_markdown","hiring_owner_user_id","status"],"properties":{"title":text,"department_id":uuid,"personnel_level_id":optional_uuid,"position_level_id":optional_uuid,"is_leadership":boolean,"description_markdown":text,"hiring_owner_user_id":uuid,"status":{"type":"string","enum":["draft","open"]},"questions":{"type":"array","items":object},"form_template_version_id":optional_uuid},"additionalProperties":false})),
        ("/api/v1/positions/{id}","patch",json!({"type":"object","required":["status"],"properties":{"status":{"type":"string","enum":["draft","open","closed","archived"]}},"additionalProperties":false})),
        ("/api/v1/interviews/{id}","patch",json!({"type":"object","required":["scheduled_start_at","scheduled_end_at","timezone","location_label","status"],"properties":{"scheduled_start_at":date_time,"scheduled_end_at":date_time,"timezone":text,"location_label":text,"location_url":{"type":["string","null"]},"status":text},"additionalProperties":false})),
        ("/api/v1/requests","post",json!({"type":"object","required":["title","body","urgency","idempotency_key"],"properties":{"title":{"type":"string","maxLength":160},"body":{"type":"string","maxLength":4000},"urgency":{"type":"string","enum":["normal","urgent"]},"recipient_user_id":optional_uuid,"recipient_department_id":optional_uuid,"due_at":optional_time,"idempotency_key":uuid},"description":"Provide exactly one recipient user or department.","additionalProperties":false})),
        ("/api/v1/requests/{id}/respond","post",json!({"type":"object","required":["action"],"properties":{"action":{"type":"string","enum":["accept","complete","cancel"]}},"additionalProperties":false})),
        ("/api/v1/requests/{id}/follow-up","put",json!({"type":"object","properties":{"reminder_at":date_time,"escalation_at":date_time,"escalation_user_id":uuid,"reminder_after_minutes":{"type":"integer"},"escalation_after_minutes":{"type":"integer"}},"additionalProperties":false})),
        ("/api/v1/applications","post",json!({"type":"object","required":["position_posting_id","answers_json"],"properties":{"position_posting_id":uuid,"answers_json":object},"additionalProperties":false})),
        ("/api/v1/applications/{id}","patch",json!({"type":"object","required":["answers_json"],"properties":{"answers_json":object},"additionalProperties":false})),
        ("/api/v1/applications/{id}/finalize","post",json!({"type":"object","required":["decision","reason","idempotency_key"],"properties":{"decision":{"type":"string","enum":["approve","deny"]},"reason":text,"idempotency_key":uuid,"personnel_level_id":uuid},"additionalProperties":false})),
        ("/api/v1/interviews","post",json!({"type":"object","required":["application_id","scheduled_start_at","scheduled_end_at","timezone","location_label","panel"],"properties":{"application_id":uuid,"scheduled_start_at":date_time,"scheduled_end_at":date_time,"timezone":text,"location_label":text,"location_url":text,"panel":{"type":"array","items":uuid}},"additionalProperties":false})),
        ("/api/v1/interviews/{id}/my-decision","put",json!({"type":"object","required":["decision","note"],"properties":{"decision":text,"note":text},"additionalProperties":false})),
        ("/api/v1/interviews/{id}/notes","post",json!({"type":"object","required":["body","visibility"],"properties":{"body":text,"visibility":text},"additionalProperties":false})),
        ("/api/v1/volunteer/entries","post",json!({"type":"object","required":["department_id","work_date","work_description"],"properties":{"department_id":uuid,"event_edition_id":optional_uuid,"work_date":{"type":"string","format":"date"},"minutes_worked":{"type":["integer","null"],"minimum":1,"maximum":960},"started_at":optional_time,"ended_at":optional_time,"work_description":{"type":"string","maxLength":2000}},"description":"Provide either minutes_worked or both started_at and ended_at.","additionalProperties":false})),
        ("/api/v1/volunteer/entries/{id}","patch",json!({"type":"object","required":["department_id","work_date","work_description"],"properties":{"department_id":uuid,"event_edition_id":optional_uuid,"work_date":{"type":"string","format":"date"},"minutes_worked":{"type":["integer","null"],"minimum":1,"maximum":960},"started_at":optional_time,"ended_at":optional_time,"work_description":{"type":"string","maxLength":2000}},"description":"Provide either minutes_worked or both started_at and ended_at.","additionalProperties":false})),
        ("/api/v1/volunteer/approval-decisions","post",json!({"type":"object","required":["token","decision","note","idempotency_key"],"properties":{"token":text,"decision":{"type":"string","enum":["approve","deny"]},"note":text,"idempotency_key":uuid},"additionalProperties":false})),
        ("/api/v1/volunteer/manual-decisions","post",json!({"type":"object","required":["entry_id","decision","note","idempotency_key"],"properties":{"entry_id":uuid,"decision":{"type":"string","enum":["approve","deny"]},"note":text,"idempotency_key":uuid},"additionalProperties":false})),
        ("/api/v1/terms","post",json!({"type":"object","required":["title","audience","body_markdown"],"properties":{"title":{"type":"string","maxLength":200},"audience":{"type":"string","enum":["all","volunteers","personnel"]},"body_markdown":text,"minimum_personnel_rank":{"type":"integer"},"requires_volunteer":boolean,"fields":{"type":"array","items":object}},"additionalProperties":false})),
        ("/api/v1/terms/{id}/versions","post",json!({"type":"object","required":["body_markdown"],"properties":{"body_markdown":text},"additionalProperties":false})),
        ("/api/v1/terms/{id}/publish","post",json!({"type":"object","required":["version_id"],"properties":{"version_id":uuid},"additionalProperties":false})),
        ("/api/v1/term-versions/{id}/sign","post",json!({"type":"object","required":["typed_name","consent","signature_svg","answers"],"properties":{"typed_name":text,"consent":boolean,"signature_svg":text,"answers":object},"additionalProperties":false})),
        ("/api/v1/bulk-changes/preview","post",json!({"type":"object","required":["operation"],"properties":{"filter":object,"user_ids":{"type":"array","maxItems":250,"items":uuid},"operation":object},"description":"Select people by filter or explicit user IDs.","additionalProperties":false})),
        ("/api/v1/bulk-changes/execute","post",json!({"type":"object","required":["preview_id","confirmed"],"properties":{"preview_id":uuid,"confirmed":boolean},"additionalProperties":false})),
        ("/api/v1/saved-lists","post",json!({"type":"object","required":["name","filter_ast_json"],"properties":{"name":text,"filter_ast_json":object},"additionalProperties":false})),
    ];
    for (path,method,schema) in contracts {
        document["paths"][path][method]["requestBody"]=json!({"required":true,"content":{"application/json":{"schema":schema}}});
    }
    let person=json!({"type":"object","required":["id","display_name","status"],"properties":{"id":uuid,"display_name":text,"status":text,"department":{"type":["string","null"]},"level":{"type":["string","null"]},"volunteer_eligible":boolean,"profile_fields":object}});
    document["paths"]["/api/v1/users"]["get"]["responses"]["200"]["content"]=json!({"application/json":{"schema":{"type":"object","required":["items","total","page","page_size"],"properties":{"items":{"type":"array","items":person},"total":{"type":"integer"},"page":{"type":"integer"},"page_size":{"type":"integer"}}}}});
    document["paths"]["/api/v1/auth/me"]["get"]["responses"]["200"]["content"]=json!({"application/json":{"schema":{"type":"object","required":["user","workspace_id","grants","dev_mode","csrf_token"],"properties":{"user":person,"workspace_id":uuid,"grants":{"type":"array","items":object},"dev_mode":boolean,"csrf_token":text,"identities":{"type":"array","items":object}}}}});
    document["paths"]["/api/v1/schedules"]["get"]["responses"]["200"]["content"]=json!({"application/json":{"schema":{"type":"array","items":{"type":"object","required":["id","event_edition_id","department_id","title","starts_at","ends_at","slots","assigned_count"],"properties":{"id":uuid,"event_edition_id":uuid,"department_id":uuid,"title":text,"starts_at":date_time,"ends_at":date_time,"slots":{"type":"integer"},"assigned_count":{"type":"integer"},"assigned":{"type":"array","items":{"type":"object","required":["id","display_name"],"properties":{"id":uuid,"display_name":text}}}}}}}});
    // Pagination and search parameters are optional and scoped to the workspace.
    for path in ["/api/v1/users","/api/v1/requests","/api/v1/volunteer/entries","/api/v1/positions","/api/v1/applications","/api/v1/interviews","/api/v1/audit-events","/api/v1/terms/compliance","/api/v1/bulk-changes"] {
        let parameters=document["paths"][path]["get"]["parameters"].as_array_mut().expect("workspace parameter was installed");
        for (name,description) in [("page","One-based page number"),("page_size","Page size (maximum 100)")] {
            parameters.push(json!({"name":name,"in":"query","required":false,"description":description,"schema":{"type":"integer","minimum":1}}));
        }
    }
    for (path,parameters) in [
        ("/api/v1/users",vec![("q","Search text"),("sort","Sortable column or profile field"),("order","asc or desc")]),
        ("/api/v1/requests",vec![("q","Search text"),("status","Request status"),("view","Inbox view")]),
        ("/api/v1/applications",vec![("sort","Application sort column"),("order","asc or desc"),("status","Application status"),("in_progress","true to show active applications")]),
        ("/api/v1/volunteer/entries",vec![("sort","Volunteer entry sort column"),("order","asc or desc"),("event_id","Event UUID"),("mine","true for only my entries")]),
        ("/api/v1/audit-events",vec![("sort","Audit sort column"),("order","asc or desc")]),
        ("/api/v1/terms/compliance",vec![("sort","Compliance sort column"),("order","asc or desc"),("history","Include all signed versions; HR and higher only")]),
        ("/api/v1/bulk-changes",vec![("sort","Bulk history sort column"),("order","asc or desc")]),
    ] {
        let target=document["paths"][path]["get"]["parameters"].as_array_mut().unwrap();
        for (name,description) in parameters {
            let schema=match name {"event_id"=>json!({"type":"string","format":"uuid"}),"mine"|"in_progress"|"history"=>json!({"type":"boolean"}),_=>json!({"type":"string"})};
            target.push(json!({"name":name,"in":"query","required":false,"description":description,"schema":schema}));
        }
    }
    // Empty-body transitions are callable directly from Swagger without having
    // to invent a JSON object; they still require a session and CSRF token.
    for (path,method) in [
        ("/api/v1/applications/{id}/submit","post"),
        ("/api/v1/volunteer/entries/{id}/submit","post"),
        ("/api/v1/volunteer/entries/{id}/withdraw","post"),
        ("/api/v1/volunteer/entries/{id}/approval-qr","post"),
        ("/api/v1/notifications/{id}/read","post"),
        ("/api/v1/requests/{id}/remind","post"),
        ("/api/v1/auth/logout","post"),
        ("/api/v1/users/{id}/service-years/{year}","delete"),
        ("/api/v1/permission-grants/{id}","delete"),
        ("/api/v1/saved-lists/{id}","delete"),
        ("/api/v1/saved-lists/{id}/run","post"),
    ] {
        if let Some(operation)=document["paths"][path][method].as_object_mut() { operation.remove("requestBody"); }
    }
    document["components"]["schemas"]["ApiError"]=json!({"type":"object","required":["type","title","status","detail"],"properties":{"type":{"type":"string"},"title":{"type":"string"},"status":{"type":"integer"},"detail":{"type":"string"}}});
    if let Some(paths)=document["paths"].as_object_mut() {
        for (path,item) in paths {
            if !path.starts_with("/api/v1/") {continue;}
            if let Some(methods)=item.as_object_mut() {for operation in methods.values_mut() {
                for status in ["400","401","403"] {
                    operation["responses"][status]["content"]=json!({"application/json":{"schema":{"$ref":"#/components/schemas/ApiError"}},"text/plain":{"schema":{"type":"string"}}});
                }
                for (status,description) in [("404","Record not found or not visible"),("409","The operation conflicts with current state"),("500","Unexpected server error")] {
                    operation["responses"][status]=json!({"description":description,"content":{"application/json":{"schema":{"$ref":"#/components/schemas/ApiError"}}}});
                }
                operation["responses"]["422"]=json!({"description":"JSON shape or field type is invalid","content":{"text/plain":{"schema":{"type":"string"}}}});
            }}
        }
    }
}
