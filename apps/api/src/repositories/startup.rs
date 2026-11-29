//! startup persistence. Callers own workflow transactions and permission checks.
#![allow(unused_imports)]
use sea_orm::{ConnectionTrait, DbBackend, DbErr, ExecResult, QueryResult, Statement, TryGetable, Value};
use sea_orm::sea_query::{Alias, Condition, Expr, Func, LockType, OnConflict, Order, Query, SimpleExpr};
use crate::entities::*;
mod postgres {
}

pub async fn main_select_policy<C: ConnectionTrait>(db: &C) -> Result<ExecResult, DbErr> {

    let mut query = Query::select();
    query.expr(SimpleExpr::from(Func::cust(Alias::new("pg_advisory_xact_lock")).args([Expr::value(512510i32)])));
    let statement = db.get_database_backend().build(&query);
    db.execute(statement).await
}

pub async fn main_select_policy_2<C: ConnectionTrait>(db: &C) -> Result<ExecResult, DbErr> {

    let mut query = Query::select();
    query.expr(SimpleExpr::from(Func::cust(Alias::new("seed_development")).args([])));
    let statement = db.get_database_backend().build(&query);
    db.execute(statement).await
}
pub async fn seed_workspace_memberships<C: ConnectionTrait>(db: &C) -> Result<ExecResult, DbErr> {
    // Only newly seeded identities receive initial roles. Restarting must not
    // restore an administrator whose access has subsequently been removed.
    let statement = Statement::from_string(DbBackend::Postgres, r#"
        WITH removed AS (
            DELETE FROM permission_grants WHERE permission <> 'settings.manage'
        ), added AS (
            INSERT INTO workspace_memberships
                (workspace_id, user_id, personnel_level_id, primary_department_id, volunteer_eligible, status, role)
            SELECT '00000000-0000-4000-8000-000000000001', u.id,
                   u.personnel_level_id, u.primary_department_id,
                   u.volunteer_eligible AND u.personnel_level_id IS NULL, u.status,
                   CASE WHEN u.email = 'dev.hr@purrsonnel.local'
                        THEN 'hr' ELSE 'member' END
            FROM users u WHERE u.dev_identity
              AND NOT EXISTS (SELECT 1 FROM workspace_memberships existing WHERE existing.user_id = u.id)
            ON CONFLICT DO NOTHING RETURNING user_id
        )
        INSERT INTO system_administrators (user_id)
        SELECT added.user_id FROM added
        WHERE EXISTS (
            SELECT 1 FROM permission_grants g
            WHERE g.user_id = added.user_id AND g.permission = 'settings.manage'
              AND g.scope_type = 'global'
        ) ON CONFLICT DO NOTHING
    "#.to_owned());
    db.execute(statement).await
}
