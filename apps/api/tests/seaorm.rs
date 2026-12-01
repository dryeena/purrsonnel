//! The application uses SeaORM. SQLx here only creates disposable PostgreSQL databases.
use purrsonnel_api::{entities::skills,migrations,repositories::directory};
use sea_orm::{ActiveModelTrait,ConnectionTrait,DbBackend,EntityTrait,QueryTrait,Set,TransactionTrait};
use sea_orm_migration::MigratorTrait;
use sqlx::PgPool;
use uuid::Uuid;

#[test]
fn directory_queries_bind_search_and_keep_scope_before_pagination(){
 let actor=Uuid::new_v4();let query=directory::select(actor,Uuid::new_v4(),&directory::Filter{q:Some("%' OR true --".into()),department:Some(Uuid::new_v4()),sort:Some("status; DROP TABLE users".into()),..Default::default()});
 let statement=query.build(DbBackend::Postgres);
 assert!(statement.sql.contains("visible_workspace_person"));assert!(statement.sql.contains("user_departments"));assert!(statement.sql.contains("display_name"));
 assert!(!statement.sql.contains("DROP TABLE"));assert!(!statement.sql.contains("OR true --"));assert!(statement.values.is_some());
}
#[test]
fn directory_pending_terms_uses_correlated_applicability_and_signature_queries(){
 let query=directory::select(Uuid::new_v4(),Uuid::new_v4(),&directory::Filter{pending_terms:Some(true),..Default::default()}).build(DbBackend::Postgres);
 for expected in ["term_versions","term_signatures","applicable_workspace_term","EXISTS"]{assert!(query.sql.contains(expected),"{expected}");}
}
#[test]
fn seaorm_errors_do_not_expose_query_values_to_api_clients(){
 let error=purrsonnel_api::error::ApiError::from(sea_orm::DbErr::Custom("secret personnel values".into()));
 assert_eq!(error.0,axum::http::StatusCode::INTERNAL_SERVER_ERROR);assert!(!error.1.contains("secret"));
 assert_eq!(purrsonnel_api::error::ApiError::from(sea_orm::DbErr::RecordNotFound("missing".into())).0,axum::http::StatusCode::NOT_FOUND);
}
#[sqlx::test(migrations=false)]
async fn seaorm_migrations_bootstrap_once_and_register_all_versions(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db);
 migrations::up(&orm).await.unwrap();migrations::up(&orm).await.unwrap();
 assert_eq!(migrations::Migrator::get_applied_migrations(&orm).await.unwrap().len(),17);
 let columns=orm.query_all(sea_orm::Statement::from_string(DbBackend::Postgres,"SELECT column_name FROM information_schema.columns WHERE table_name='term_versions'")).await.unwrap();
 assert!(columns.iter().any(|row|row.try_get::<String>("","column_name").unwrap()=="form_schema_json"));
 let profile_columns=orm.query_all(sea_orm::Statement::from_string(DbBackend::Postgres,"SELECT column_name FROM information_schema.columns WHERE table_name='profile_field_definitions'")).await.unwrap();
 assert!(profile_columns.iter().any(|row|row.try_get::<String>("","column_name").unwrap()=="show_on_people_page"));
 let schedule_columns=orm.query_all(sea_orm::Statement::from_string(DbBackend::Postgres,"SELECT column_name FROM information_schema.columns WHERE table_name='event_shifts'")).await.unwrap();
 assert!(schedule_columns.iter().any(|row|row.try_get::<String>("","column_name").unwrap()=="slots"));
 assert_eq!(skills::Entity::find().all(&orm).await.unwrap().len(),0);
}
#[sqlx::test(migrations=false)]
async fn active_models_preserve_database_defaults_and_transaction_rollback(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db);migrations::up(&orm).await.unwrap();
 let tx=orm.begin().await.unwrap();let skill=skills::ActiveModel{name:Set("Temporary skill".into()),..Default::default()}.insert(&tx).await.unwrap();assert!(!skill.id.is_nil());
 tx.rollback().await.unwrap();assert!(skills::Entity::find_by_id(skill.id).one(&orm).await.unwrap().is_none());
}
#[sqlx::test(migrations=false)]
async fn workspace_migration_preserves_existing_people_and_assigns_membership(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::Migrator::up(&orm,Some(9)).await.unwrap();
 let id:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Existing person','active') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO permission_grants(user_id,permission,scope_type) VALUES($1,'people.bulk_update','global')").bind(id).execute(&db).await.unwrap();
 migrations::up(&orm).await.unwrap();
 let rows:Vec<(Uuid,String)>=sqlx::query_as("SELECT u.id,w.name FROM users u JOIN workspace_memberships m ON m.user_id=u.id JOIN workspaces w ON w.id=m.workspace_id WHERE u.id=$1").bind(id).fetch_all(&db).await.unwrap();
 assert_eq!(rows,vec![(id,"FWA".to_owned())]);
 let role: String = sqlx::query_scalar("SELECT role FROM workspace_memberships WHERE user_id=$1").bind(id).fetch_one(&db).await.unwrap();
 assert_eq!(role, "member", "a bulk-update grant must not promote a person to HR");
 let workspace:Uuid=sqlx::query_scalar("SELECT workspace_id FROM workspace_memberships WHERE user_id=$1").bind(id).fetch_one(&db).await.unwrap();
 let department_workspace:Uuid=sqlx::query_scalar("INSERT INTO departments(name,slug) VALUES('Existing Team','existing-team') RETURNING workspace_id").fetch_one(&db).await.unwrap();
 assert_eq!(workspace,department_workspace);
}
#[sqlx::test(migrations=false)]
async fn development_seed_assigns_shared_people_to_the_initial_workspace(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 sqlx::query("SELECT seed_development()").execute(&db).await.unwrap();
 purrsonnel_api::repositories::startup::seed_workspace_memberships(&orm).await.unwrap();
 purrsonnel_api::repositories::startup::seed_workspace_memberships(&orm).await.unwrap();
 let people:i64=sqlx::query_scalar("SELECT count(*) FROM users WHERE dev_identity").fetch_one(&db).await.unwrap();
 let memberships:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships").fetch_one(&db).await.unwrap();
 assert!(people>0);assert_eq!(memberships,people);
 let hr_role: String = sqlx::query_scalar("SELECT m.role FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE u.email='dev.hr@purrsonnel.local'").fetch_one(&db).await.unwrap();
 assert_eq!(hr_role, "hr");
 let sys_count: i64 = sqlx::query_scalar("SELECT count(*) FROM system_administrators s JOIN users u ON u.id=s.user_id WHERE u.email='dev.sys@purrsonnel.local'").fetch_one(&db).await.unwrap();
 assert_eq!(sys_count, 1);
 let other:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&db).await.unwrap();
 let exclusive:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,email,status,dev_identity) VALUES('Other only','other-only@example.invalid','active',true) RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id) VALUES($1,$2)").bind(other).bind(exclusive).execute(&db).await.unwrap();
 purrsonnel_api::repositories::startup::seed_workspace_memberships(&orm).await.unwrap();
 let membership_count:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships WHERE user_id=$1").bind(exclusive).fetch_one(&db).await.unwrap();
 assert_eq!(membership_count,1,"restart must not add an exclusive person to FWA");
}
#[sqlx::test(migrations=false)]
async fn workspace_relationships_reject_cross_workspace_department_and_event_links(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());migrations::up(&orm).await.unwrap();
 let other:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Second') RETURNING id").fetch_one(&db).await.unwrap();
 let user:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Shared person','active') RETURNING id").fetch_one(&db).await.unwrap();
 let first:Uuid=sqlx::query_scalar("INSERT INTO departments(name,slug) VALUES('Welcome','welcome') RETURNING id").fetch_one(&db).await.unwrap();
 let second:Uuid=sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'Welcome','welcome') RETURNING id").bind(other).fetch_one(&db).await.unwrap();
 assert!(sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,primary_department_id) VALUES($1,$2,$3)").bind(other).bind(user).bind(first).execute(&db).await.is_err());
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,primary_department_id) VALUES($1,$2,$3)").bind(other).bind(user).bind(second).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO user_departments(user_id,department_id,is_primary) VALUES($1,$2,true)").bind(user).bind(first).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO user_departments(user_id,department_id,workspace_id,is_primary) VALUES($1,$2,$3,true)").bind(user).bind(second).bind(other).execute(&db).await.unwrap();
 assert!(sqlx::query("INSERT INTO user_departments(user_id,department_id,workspace_id) VALUES($1,$2,$3)").bind(user).bind(first).bind(other).execute(&db).await.is_err());
 let event:Uuid=sqlx::query_scalar("INSERT INTO event_editions(name,year) VALUES('Event',2027) RETURNING id").fetch_one(&db).await.unwrap();
 assert!(sqlx::query("INSERT INTO event_shifts(workspace_id,event_edition_id,department_id,title,starts_at,ends_at,slots,created_by_user_id) VALUES($1,$2,$3,'Shift',now(),now()+interval '1 hour',1,$4)").bind(other).bind(event).bind(second).bind(user).execute(&db).await.is_err());
 assert!(sqlx::query("INSERT INTO volunteer_entries(workspace_id,volunteer_user_id,event_edition_id,department_id,work_date,minutes_worked,work_description) VALUES($1,$2,$3,$4,current_date,30,'Work')").bind(other).bind(user).bind(event).bind(second).execute(&db).await.is_err());
 let manager:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Manager','active') RETURNING id").fetch_one(&db).await.unwrap();
 assert!(sqlx::query("INSERT INTO manager_relationships(workspace_id,manager_user_id,direct_user_id,department_id) VALUES($1,$2,$3,$4)").bind(other).bind(manager).bind(user).bind(first).execute(&db).await.is_err());
}
#[sqlx::test(migrations=false)]
async fn hr_migration_reuses_existing_hr_level_and_preserves_custom_thresholds(db:PgPool) {
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::Migrator::up(&orm,Some(13)).await.unwrap();
 let workspace=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'existing-hr','HR',39) RETURNING id").bind(workspace).fetch_one(&db).await.unwrap();
 let hr:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('HR','active') RETURNING id").fetch_one(&db).await.unwrap();
 let staff:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Staff','active') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role,personnel_level_id) VALUES($1,$2,'hr',$4),($1,$3,'member',NULL)").bind(workspace).bind(hr).bind(staff).bind(level).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'people.bulk_update',45)").bind(workspace).execute(&db).await.unwrap();
 migrations::up(&orm).await.unwrap();
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM personnel_levels WHERE workspace_id=$1 AND label='HR'").bind(workspace).fetch_one(&db).await.unwrap();assert_eq!(count,1);
 let rank:i32=sqlx::query_scalar("SELECT minimum_rank FROM workspace_permission_thresholds WHERE workspace_id=$1 AND permission='people.bulk_update'").bind(workspace).fetch_one(&db).await.unwrap();assert_eq!(rank,45);
 let rank:i32=sqlx::query_scalar("SELECT minimum_rank FROM workspace_permission_thresholds WHERE workspace_id=$1 AND permission='terms.manage'").bind(workspace).fetch_one(&db).await.unwrap();assert_eq!(rank,39);
 sqlx::query("SELECT set_workspace_role($1,$2,$3,'hr')").bind(hr).bind(workspace).bind(staff).execute(&db).await.unwrap();
 let actual:Uuid=sqlx::query_scalar("SELECT personnel_level_id FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2").bind(workspace).bind(staff).fetch_one(&db).await.unwrap();assert_eq!(actual,level);
}

#[sqlx::test(migrations=false)]
async fn hr_rank_migration_preserves_previously_removed_permissions(db:PgPool) {
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::Migrator::up(&orm,Some(13)).await.unwrap();
 let workspace=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let hr:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('HR','active') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr')").bind(workspace).bind(hr).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,after_json) VALUES($1,$2,'permission.threshold_updated','permission_threshold',$3)").bind(workspace).bind(hr).bind(serde_json::json!({"permission":"people.bulk_update","minimum_rank":null})).execute(&db).await.unwrap();
 migrations::up(&orm).await.unwrap();
 let allowed:bool=sqlx::query_scalar("SELECT has_workspace_permission($1,$2,'people.bulk_update',NULL)").bind(hr).bind(workspace).fetch_one(&db).await.unwrap();assert!(!allowed);
 let disabled:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM workspace_permission_disabled WHERE workspace_id=$1 AND permission='people.bulk_update')").bind(workspace).fetch_one(&db).await.unwrap();assert!(disabled);
}

#[sqlx::test(migrations=false)]
async fn individual_grants_do_not_bypass_workspace_rank(db: PgPool) {
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 let workspace=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let low:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'junior','Junior',10) RETURNING id").bind(workspace).fetch_one(&db).await.unwrap();
 let user:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Person','active') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id) VALUES($1,$2,$3)").bind(workspace).bind(user).bind(low).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'people.edit',20)").bind(workspace).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO permission_grants(workspace_id,user_id,permission,scope_type) VALUES($1,$2,'people.edit','global')").bind(workspace).bind(user).execute(&db).await.unwrap();
 let allowed=||sqlx::query_scalar::<_,bool>("SELECT has_workspace_permission($1,$2,'people.edit',NULL)").bind(user).bind(workspace).fetch_one(&db);
 assert!(!allowed().await.unwrap());
 sqlx::query("UPDATE workspace_permission_thresholds SET minimum_rank=10 WHERE workspace_id=$1 AND permission='people.edit'").bind(workspace).execute(&db).await.unwrap();
 assert!(allowed().await.unwrap());
}

#[sqlx::test(migrations=false)]
async fn workspace_permissions_do_not_cross_membership_or_workspace_boundaries(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());migrations::up(&orm).await.unwrap();
 let first=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let second:Uuid=sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Second') RETURNING id").fetch_one(&db).await.unwrap();
 let level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(slug,label,rank) VALUES('test','Test',20) RETURNING id").fetch_one(&db).await.unwrap();
 let second_level:Uuid=sqlx::query_scalar("INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES($1,'test','Test',20) RETURNING id").bind(second).fetch_one(&db).await.unwrap();
 let user:Uuid=sqlx::query_scalar("INSERT INTO users(display_name,status,personnel_level_id) VALUES('Shared','active',$1) RETURNING id").bind(level).fetch_one(&db).await.unwrap();
 assert!(sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id) VALUES($1,$2,$3)").bind(second).bind(user).bind(level).execute(&db).await.is_err());
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id) VALUES($1,$2,$3),($4,$2,$5)").bind(first).bind(user).bind(level).bind(second).bind(second_level).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'people.edit',20)").bind(first).execute(&db).await.unwrap();
 let check=|ws|sqlx::query_scalar::<_,bool>("SELECT has_workspace_permission($1,$2,'people.edit',NULL)").bind(user).bind(ws).fetch_one(&db);
 assert!(check(first).await.unwrap());assert!(!check(second).await.unwrap());
 sqlx::query("INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank) VALUES($1,'people.edit',20)").bind(second).execute(&db).await.unwrap();
 assert!(check(second).await.unwrap());
 sqlx::query("UPDATE workspace_memberships SET status='inactive' WHERE workspace_id=$1 AND user_id=$2").bind(second).bind(user).execute(&db).await.unwrap();
 assert!(!check(second).await.unwrap());
 assert!(check(first).await.unwrap());
 sqlx::query("DELETE FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2").bind(second).bind(user).execute(&db).await.unwrap();
 assert!(!check(second).await.unwrap());
}
#[sqlx::test(migrations=false)]
async fn workspace_hr_and_system_administrator_access_are_separate(db: PgPool) {
 let orm = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 let first = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let second: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Second') RETURNING id").fetch_one(&db).await.unwrap();
 let hr: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('HR','active') RETURNING id").fetch_one(&db).await.unwrap();
 let sys: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('System administrator','active') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($3,$2,'member')").bind(first).bind(hr).bind(second).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO system_administrators(user_id) VALUES($1)").bind(sys).execute(&db).await.unwrap();
 let check = |user, workspace| sqlx::query_scalar::<_, bool>("SELECT has_workspace_permission($1,$2,'workspace.roles.manage',NULL)").bind(user).bind(workspace).fetch_one(&db);
 assert!(check(hr, first).await.unwrap());
 sqlx::query("INSERT INTO permission_grants(user_id,permission,scope_type,workspace_id) VALUES($1,'workspace.roles.manage','global',$2)").bind(hr).bind(second).execute(&db).await.unwrap();
 assert!(!check(hr, second).await.unwrap());
 assert!(check(sys, first).await.unwrap());
 assert!(check(sys, second).await.unwrap());
 let change = |actor, workspace, role| sqlx::query("SELECT set_workspace_role($1,$2,$3,$4)").bind(actor).bind(workspace).bind(hr).bind(role).execute(&db);
 assert!(change(hr, second, "hr").await.is_err());
 assert!(change(hr, first, "sys").await.is_err());
 change(sys, second, "hr").await.unwrap();
 assert!(check(hr, second).await.unwrap());
 let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action='workspace.role_changed' AND resource_id=$1").bind(hr).fetch_one(&db).await.unwrap();
 assert_eq!(audit_count, 1);
 sqlx::query("UPDATE users SET status='inactive' WHERE id=$1").bind(sys).execute(&db).await.unwrap();
 assert!(!check(sys, first).await.unwrap());
}

#[sqlx::test(migrations=false)]
async fn sharing_person_reuses_identity_without_copying_workspace_roles_or_departments(db: PgPool) {
 let orm = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 let source = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let target: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&db).await.unwrap();
 let hr: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('HR','active') RETURNING id").fetch_one(&db).await.unwrap();
 let person: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Person','active') RETURNING id").fetch_one(&db).await.unwrap();
 let dept: Uuid = sqlx::query_scalar("INSERT INTO departments(name,slug) VALUES('Registration','registration') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($3,$2,'member')").bind(source).bind(hr).bind(target).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role,primary_department_id,volunteer_eligible) VALUES($1,$2,'hr',$3,true)").bind(source).bind(person).bind(dept).execute(&db).await.unwrap();
 let share = || sqlx::query_scalar::<_, bool>("SELECT share_workspace_person($1,$2,$3,$4)").bind(hr).bind(source).bind(target).bind(person).fetch_one(&db);
 assert!(share().await.is_err());
 sqlx::query("UPDATE workspace_memberships SET role='hr' WHERE workspace_id=$1 AND user_id=$2").bind(target).bind(hr).execute(&db).await.unwrap();
 assert!(share().await.unwrap());
 assert!(!share().await.unwrap());
 let target_data: (String, Option<Uuid>, bool) = sqlx::query_as("SELECT role,primary_department_id,volunteer_eligible FROM workspace_memberships WHERE workspace_id=$1 AND user_id=$2").bind(target).bind(person).fetch_one(&db).await.unwrap();
 assert_eq!(target_data, ("member".into(), None, false));
 assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users WHERE id=$1").bind(person).fetch_one(&db).await.unwrap(), 1);
 assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit_events WHERE action='workspace.person_shared' AND resource_id=$1").bind(person).fetch_one(&db).await.unwrap(), 1);
}

#[sqlx::test(migrations=false)]
async fn workspace_permissions_remain_isolated_for_one_thousand_people(db: PgPool) {
 let orm = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 let first = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let second: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO users(display_name,email,status) SELECT 'Test Person '||n,'workspace-test-'||n||'@example.invalid','active' FROM generate_series(1,1000) n").execute(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) SELECT CASE WHEN split_part(split_part(email,'@',1),'-',3)::int % 2 = 0 THEN $1 ELSE $2 END,id,'hr' FROM users WHERE email LIKE 'workspace-test-%@example.invalid'").bind(first).bind(second).execute(&db).await.unwrap();
 let counts: (i64, i64) = sqlx::query_as("SELECT count(*) FILTER (WHERE has_workspace_permission(m.user_id,m.workspace_id,'people.edit',NULL)),count(*) FILTER (WHERE has_workspace_permission(m.user_id,CASE WHEN m.workspace_id=$1 THEN $2 ELSE $1 END,'people.edit',NULL)) FROM workspace_memberships m").bind(first).bind(second).fetch_one(&db).await.unwrap();
 assert_eq!(counts, (1000, 0));
}

#[sqlx::test(migrations=false)]
async fn policy_audience_follows_workspace_membership_not_global_identity(db: PgPool) {
 let orm = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 let first = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let second: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&db).await.unwrap();
 let first_level: Uuid = sqlx::query_scalar("INSERT INTO personnel_levels(slug,label,rank) VALUES('staff','Staff',10) RETURNING id").fetch_one(&db).await.unwrap();
 let person: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status,personnel_level_id) VALUES('Person','active',$1) RETURNING id").bind(first_level).fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id) VALUES($1,$2,$3)").bind(first).bind(person).bind(first_level).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,volunteer_eligible) VALUES($1,$2,true)").bind(second).bind(person).execute(&db).await.unwrap();
 let policy: Uuid = sqlx::query_scalar("INSERT INTO terms(workspace_id,title,audience) VALUES($1,'Volunteer policy','volunteers') RETURNING id").bind(second).fetch_one(&db).await.unwrap();
 let check = |workspace| sqlx::query_scalar::<_, bool>("SELECT applicable_workspace_term($1,$2,$3)").bind(policy).bind(person).bind(workspace).fetch_one(&db);
 assert!(check(second).await.unwrap());
 assert!(!check(first).await.unwrap());
 sqlx::query("UPDATE workspace_memberships SET status='inactive' WHERE workspace_id=$1 AND user_id=$2").bind(second).bind(person).execute(&db).await.unwrap();
 assert!(!check(second).await.unwrap());
}

#[sqlx::test(migrations=false)]
async fn development_load_fixture_is_repeatable_and_shares_exactly_forty_people(db: PgPool) {
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 sqlx::query("SELECT seed_development()").execute(&db).await.unwrap();
 purrsonnel_api::repositories::startup::seed_workspace_memberships(&orm).await.unwrap();
 for _ in 0..2 {sqlx::raw_sql(include_str!("../fixtures/fwa_nyff_load.sql")).execute(&db).await.unwrap();}
 let fwa=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let nyff:Uuid=sqlx::query_scalar("SELECT id FROM workspaces WHERE name='NYFF'").fetch_one(&db).await.unwrap();
 let fwa_count:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships WHERE workspace_id=$1").bind(fwa).fetch_one(&db).await.unwrap();
 let nyff_count:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships WHERE workspace_id=$1").bind(nyff).fetch_one(&db).await.unwrap();
 let shared:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships a JOIN workspace_memberships b ON b.user_id=a.user_id WHERE a.workspace_id=$1 AND b.workspace_id=$2").bind(fwa).bind(nyff).fetch_one(&db).await.unwrap();
 assert_eq!((fwa_count,nyff_count,shared),(500,50,40));
 let sys:i64=sqlx::query_scalar("SELECT count(*) FROM system_administrators").fetch_one(&db).await.unwrap();assert_eq!(sys,2);
 let shared_hr:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships a JOIN workspace_memberships b ON b.user_id=a.user_id WHERE a.workspace_id=$1 AND b.workspace_id=$2 AND a.role='hr' AND b.role='hr'").bind(fwa).bind(nyff).fetch_one(&db).await.unwrap();assert_eq!(shared_hr,1);
 sqlx::query("UPDATE workspace_permission_thresholds SET minimum_rank=30,source='custom' WHERE workspace_id=$1 AND permission='people.read'").bind(fwa).execute(&db).await.unwrap();
 for _ in 0..2 {sqlx::raw_sql(include_str!("../fixtures/demo_rank_permissions.sql")).execute(&db).await.unwrap();}
 let preserved:i32=sqlx::query_scalar("SELECT minimum_rank FROM workspace_permission_thresholds WHERE workspace_id=$1 AND permission='people.read'").bind(fwa).fetch_one(&db).await.unwrap();assert_eq!(preserved,30);
 let levels:i64=sqlx::query_scalar("SELECT count(*) FROM personnel_levels WHERE workspace_id=$1 AND rank IN (10,20,30)").bind(nyff).fetch_one(&db).await.unwrap();assert_eq!(levels,3);
 let configured:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_permission_thresholds WHERE workspace_id IN ($1,$2)").bind(fwa).bind(nyff).fetch_one(&db).await.unwrap();assert_eq!(configured,34);
 let settings_levels:i64=sqlx::query_scalar("SELECT count(*) FROM personnel_levels WHERE workspace_id IN ($1,$2) AND rank=50").bind(fwa).bind(nyff).fetch_one(&db).await.unwrap();assert_eq!(settings_levels,2);
 let delegated:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_permission_thresholds WHERE permission='settings.manage'").fetch_one(&db).await.unwrap();assert_eq!(delegated,0);
 let areas:i64=sqlx::query_scalar("SELECT count(*) FROM departments WHERE workspace_id=$1 AND name IN ('Gaming','Panels and Workshops','Vendor Hall')").bind(fwa).fetch_one(&db).await.unwrap();assert_eq!(areas,3);
 let overlap:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships WHERE volunteer_eligible AND personnel_level_id IS NOT NULL").fetch_one(&db).await.unwrap();assert_eq!(overlap,0);
 let separate:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships a JOIN workspace_memberships b ON b.user_id=a.user_id JOIN departments x ON x.id=a.primary_department_id JOIN departments y ON y.id=b.primary_department_id WHERE a.workspace_id=$1 AND b.workspace_id=$2 AND x.workspace_id=$1 AND y.workspace_id=$2").bind(fwa).bind(nyff).fetch_one(&db).await.unwrap();assert_eq!(separate,40);
}

#[sqlx::test(migrations=false)]
async fn legacy_demo_load_is_repeatable_and_preserved_by_workspace_migration(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::Migrator::up(&orm,Some(9)).await.unwrap();
 sqlx::query("SELECT seed_development() ").execute(&db).await.unwrap();
 for _ in 0..2 { sqlx::raw_sql(include_str!("../fixtures/fwa_legacy_demo_load.sql")).execute(&db).await.unwrap(); }
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM users").fetch_one(&db).await.unwrap();assert_eq!(count,500);
 let staffed:i64=sqlx::query_scalar("SELECT count(*) FROM user_departments d JOIN users u ON u.id=d.user_id WHERE u.email LIKE 'load.fwa.%@example.invalid' AND d.ended_at IS NULL").fetch_one(&db).await.unwrap();assert_eq!(staffed,489);
 let areas:i64=sqlx::query_scalar("SELECT count(*) FROM departments WHERE name IN ('Gaming','Panels and Workshops','Vendor Hall')").fetch_one(&db).await.unwrap();assert_eq!(areas,3);
 migrations::up(&orm).await.unwrap();
 let mismatched:i64=sqlx::query_scalar("SELECT count(*) FROM position_postings p JOIN position_levels l ON l.id=p.position_level_id WHERE l.personnel_level_id IS NOT NULL AND p.personnel_level_id IS DISTINCT FROM l.personnel_level_id").fetch_one(&db).await.unwrap();assert_eq!(mismatched,0);
 sqlx::raw_sql(include_str!("../fixtures/fwa_nyff_load.sql")).execute(&db).await.unwrap();
 let fwa=Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let nyff:Uuid=sqlx::query_scalar("SELECT id FROM workspaces WHERE name='NYFF'").fetch_one(&db).await.unwrap();
 let fwa_count:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships WHERE workspace_id=$1").bind(fwa).fetch_one(&db).await.unwrap();
 let nyff_count:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships WHERE workspace_id=$1").bind(nyff).fetch_one(&db).await.unwrap();
 let shared:i64=sqlx::query_scalar("SELECT count(*) FROM workspace_memberships a JOIN workspace_memberships b ON a.user_id=b.user_id WHERE a.workspace_id=$1 AND b.workspace_id=$2").bind(fwa).bind(nyff).fetch_one(&db).await.unwrap();
 assert_eq!((fwa_count,nyff_count,shared),(500,50,40));
 let admins:i64=sqlx::query_scalar("SELECT count(*) FROM system_administrators").fetch_one(&db).await.unwrap();assert_eq!(admins,2);
}

#[sqlx::test(migrations=false)]
async fn policy_copy_requires_hr_in_both_workspaces_and_creates_a_fresh_draft(db: PgPool) {
 let orm = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 let source = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let target: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&db).await.unwrap();
 let hr: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('HR','active') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($3,$2,'member')").bind(source).bind(hr).bind(target).execute(&db).await.unwrap();
 let term: Uuid = sqlx::query_scalar("INSERT INTO terms(title,audience,created_by) VALUES('Policy','all',$1) RETURNING id").bind(hr).fetch_one(&db).await.unwrap();
 let version: Uuid = sqlx::query_scalar("INSERT INTO term_versions(term_id,version_number,body_markdown,body_sha256,published_at,published_by,form_schema_json) VALUES($1,1,'Body','hash',now(),$2,'[{\"key\":\"name\"}]') RETURNING id").bind(term).bind(hr).fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO term_signatures(term_version_id,user_id,typed_name,affirmation_text,document_sha256) VALUES($1,$2,'HR','I agree','hash')").bind(version).bind(hr).execute(&db).await.unwrap();
 let copy = || sqlx::query_scalar::<_, Uuid>("SELECT copy_workspace_policy($1,$2,$3,$4,$5)").bind(hr).bind(source).bind(target).bind(term).bind(version).fetch_one(&db);
 assert!(copy().await.is_err());
 assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM terms WHERE workspace_id=$1").bind(target).fetch_one(&db).await.unwrap(), 0);
 sqlx::query("UPDATE workspace_memberships SET role='hr' WHERE workspace_id=$1 AND user_id=$2").bind(target).bind(hr).execute(&db).await.unwrap();
 let copied = copy().await.unwrap();
 let row: (String, serde_json::Value, bool, i64) = sqlx::query_as("SELECT v.body_markdown,v.form_schema_json,v.published_at IS NULL,(SELECT count(*) FROM term_signatures s WHERE s.term_version_id=v.id) FROM term_versions v JOIN terms t ON t.id=v.term_id WHERE t.id=$1 AND t.workspace_id=$2").bind(copied).bind(target).fetch_one(&db).await.unwrap();
 assert_eq!(row.0, "Body");
 assert_eq!(row.1, serde_json::json!([{"key":"name"}]));
 assert!(row.2);
 assert_eq!(row.3, 0);
 assert_eq!(sqlx::query_scalar::<_, Uuid>("SELECT workspace_id FROM audit_events WHERE action='workspace.policy_copied' AND resource_id=$1").bind(copied).fetch_one(&db).await.unwrap(), target);
 assert!(sqlx::query_scalar::<_, Uuid>("SELECT copy_workspace_policy($1,$2,$3,$4,$5)").bind(hr).bind(target).bind(source).bind(term).bind(version).fetch_one(&db).await.is_err());
}

#[sqlx::test(migrations=false)]
async fn schedule_copy_maps_departments_and_only_carries_target_members(db: PgPool) {
 let orm = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db.clone());
 migrations::up(&orm).await.unwrap();
 let source = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
 let target: Uuid = sqlx::query_scalar("INSERT INTO workspaces(name) VALUES('Other') RETURNING id").fetch_one(&db).await.unwrap();
 let hr: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('HR','active') RETURNING id").fetch_one(&db).await.unwrap();
 let shared: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Shared','active') RETURNING id").fetch_one(&db).await.unwrap();
 let source_only: Uuid = sqlx::query_scalar("INSERT INTO users(display_name,status) VALUES('Source only','active') RETURNING id").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,role) VALUES($1,$2,'hr'),($3,$2,'member')").bind(source).bind(hr).bind(target).execute(&db).await.unwrap();
 sqlx::query("INSERT INTO workspace_memberships(workspace_id,user_id,volunteer_eligible) VALUES($1,$2,true)").bind(target).bind(shared).execute(&db).await.unwrap();
 let from_department: Uuid = sqlx::query_scalar("INSERT INTO departments(name,slug) VALUES('Source','source') RETURNING id").fetch_one(&db).await.unwrap();
 let to_department: Uuid = sqlx::query_scalar("INSERT INTO departments(workspace_id,name,slug) VALUES($1,'Target','target') RETURNING id").bind(target).fetch_one(&db).await.unwrap();
 let from_event: Uuid = sqlx::query_scalar("INSERT INTO event_editions(name,year) VALUES('Source',2027) RETURNING id").fetch_one(&db).await.unwrap();
 let to_event: Uuid = sqlx::query_scalar("INSERT INTO event_editions(workspace_id,name,year) VALUES($1,'Target',2027) RETURNING id").bind(target).fetch_one(&db).await.unwrap();
 let shift: Uuid = sqlx::query_scalar("INSERT INTO event_shifts(event_edition_id,department_id,title,starts_at,ends_at,slots,created_by_user_id) VALUES($1,$2,'Shift','2027-01-01 10:00Z','2027-01-01 11:00Z',3,$3) RETURNING id").bind(from_event).bind(from_department).bind(hr).fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO event_shift_assignments(shift_id,user_id) VALUES($1,$2),($1,$3)").bind(shift).bind(shared).bind(source_only).execute(&db).await.unwrap();
 let run = |map: serde_json::Value| sqlx::query_scalar::<_, serde_json::Value>("SELECT copy_workspace_schedule($1,$2,$3,$4,$5,$6,3600)").bind(hr).bind(source).bind(target).bind(from_event).bind(to_event).bind(map).fetch_one(&db);
 let mut map = serde_json::Map::new();
 map.insert(from_department.to_string(), to_department.to_string().into());
 assert!(run(map.clone().into()).await.is_err());
 sqlx::query("UPDATE workspace_memberships SET role='hr' WHERE workspace_id=$1 AND user_id=$2").bind(target).bind(hr).execute(&db).await.unwrap();
 assert!(run(serde_json::json!({})).await.is_err());
 let mut wrong_map = serde_json::Map::new();
 wrong_map.insert(from_department.to_string(), from_department.to_string().into());
 assert!(run(wrong_map.into()).await.is_err());
 assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM event_shifts WHERE workspace_id=$1").bind(target).fetch_one(&db).await.unwrap(), 0);
 let result = run(map.into()).await.unwrap();
 assert_eq!(result, serde_json::json!({"shifts":1,"assignments":1,"skipped_assignments":1}));
 let copied: (Uuid, bool, Uuid) = sqlx::query_as("SELECT s.department_id,s.starts_at='2027-01-01 11:00Z'::timestamptz,a.user_id FROM event_shifts s JOIN event_shift_assignments a ON a.shift_id=s.id WHERE s.workspace_id=$1 AND s.event_edition_id=$2").bind(target).bind(to_event).fetch_one(&db).await.unwrap();
 assert_eq!(copied, (to_department, true, shared));
}
#[sqlx::test(migrations="./migrations")]
async fn legacy_history_is_rejected_without_replaying_or_deleting_evidence(db:PgPool){
 let orm=sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(db);
 let error=migrations::up(&orm).await.unwrap_err();assert!(error.to_string().contains("Legacy SQLx"));
 assert!(skills::Entity::find().all(&orm).await.is_ok());
}
