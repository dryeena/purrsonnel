use sea_orm::{ConnectionTrait, DbBackend, DbErr, ExecResult, Statement};
use uuid::Uuid;

/// Keep the original workspace in sync while legacy people and hiring handlers
/// still write their employment fields to the shared identity record.
pub async fn sync_legacy_membership<C: ConnectionTrait>(
    db: &C,
    person: Uuid,
) -> Result<ExecResult, DbErr> {
    db.execute(Statement::from_sql_and_values(
        DbBackend::Postgres,
        r#"
        INSERT INTO workspace_memberships
            (workspace_id,user_id,personnel_level_id,primary_department_id,volunteer_eligible,status)
        SELECT '00000000-0000-4000-8000-000000000001',id,personnel_level_id,primary_department_id,
               volunteer_eligible AND personnel_level_id IS NULL,status
        FROM users WHERE id=$1
        ON CONFLICT(workspace_id,user_id) DO UPDATE SET
            personnel_level_id=EXCLUDED.personnel_level_id,
            primary_department_id=EXCLUDED.primary_department_id,
            volunteer_eligible=EXCLUDED.volunteer_eligible,
            status=EXCLUDED.status
        "#,
        vec![person.into()],
    )).await
}
