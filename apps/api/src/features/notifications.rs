use axum::{extract::{State,Path,Query},Json};
use serde_json::{json,Value};
use uuid::Uuid;
use sea_orm::{ConnectionTrait,DbBackend,Statement};
use crate::{AppState,auth::WorkspacePrincipal,error::{ApiError,Result}};
use super::Page;
pub async fn list(State(s):State<AppState>,p:WorkspacePrincipal,Query(page):Query<Page>)->Result<Json<Value>>{
 let rows=s.db.query_all(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT to_jsonb(n) FROM notifications n WHERE recipient_user_id=$1 AND workspace_id=$2 ORDER BY created_at DESC,id LIMIT $3 OFFSET $4",vec![p.id.into(),p.workspace_id.into(),page.limit().into(),page.offset().into()])).await?;
 let items:Vec<Value>=rows.into_iter().map(|row|row.try_get_by_index(0)).collect::<std::result::Result<_,_>>()?;Ok(Json(json!(items)))
}
pub async fn read(State(s):State<AppState>,p:WorkspacePrincipal,Path(id):Path<Uuid>)->Result<Json<Value>>{
 let affected=s.db.execute(Statement::from_sql_and_values(DbBackend::Postgres,"UPDATE notifications SET read_at=COALESCE(read_at,now()) WHERE id=$1 AND recipient_user_id=$2 AND workspace_id=$3",vec![id.into(),p.id.into(),p.workspace_id.into()])).await?.rows_affected();
 if affected==0{return Err(ApiError::missing());}Ok(Json(json!({"ok":true})))
}
