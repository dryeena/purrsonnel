pub mod people;
pub mod people_workspace_edit;
pub mod workspace_profile;
pub mod workspace_skills;
pub mod workspace_permissions;
pub mod workspace_teams;
pub mod workspace_lists;
pub mod workspace_hiring;
pub mod hiring_approvals;
pub mod workspace_volunteers;
pub mod workspace_people_years;
pub mod organization;
pub mod terms;
pub mod volunteers;
pub mod hiring;
pub mod lists;
pub mod dashboard;
pub mod configuration;
pub mod lifecycle;
pub mod notifications;
pub mod detail;
pub mod requests;
pub mod push;
pub mod alert_preferences;
pub mod request_follow_up;
pub mod schedules;
pub mod workspaces;
use crate::error::Result;
use serde_json::Value;
use sea_orm::DatabaseTransaction;
use uuid::Uuid;
pub async fn audit(tx:&mut DatabaseTransaction,actor:Uuid,action:&str,kind:&str,id:Uuid,before:Value,after:Value)->Result<()> {
 crate::repositories::audit::audit_insert_audit_events(&*tx, (actor).to_owned(), (action).to_owned(), (kind).to_owned(), (id).to_owned(), (before).to_owned(), (after).to_owned()).await?;Ok(())
}
/// Record a user-owned action in the workspace where it was initiated.
pub async fn audit_workspace(
    tx: &DatabaseTransaction,
    actor: &crate::auth::WorkspacePrincipal,
    action: &str,
    kind: &str,
    id: Uuid,
    after: Value,
) -> Result<()> {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    tx.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,after_json) VALUES($1,$2,$3,$4,$5,$6)",
        vec![actor.workspace_id.into(), actor.id.into(), action.to_owned().into(), kind.to_owned().into(), id.into(), after.into()],
    )).await?;
    Ok(())
}
#[derive(serde::Deserialize,Default)]
pub struct Page {pub page:Option<i64>,pub page_size:Option<i64>}
impl Page {pub fn limit(&self)->i64{self.page_size.unwrap_or(25).clamp(1,100)}pub fn offset(&self)->i64{(self.page.unwrap_or(1).clamp(1,100000)-1)*self.limit()}}
