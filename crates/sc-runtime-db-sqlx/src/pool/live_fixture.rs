#![cfg(test)]
use super::*;
use sqlx::{Connection, Executor};
use std::future::Future;

pub(super) const FAILURE_GUARD: Duration = Duration::from_secs(1800);

async fn finish(mut task: tokio::task::JoinHandle<()>, cleanup: impl Future<Output = ()>) {
    let result = tokio::time::timeout(FAILURE_GUARD, &mut task).await;
    if result.is_err() {
        task.abort();
        let _ = tokio::time::timeout(FAILURE_GUARD, task)
            .await
            .expect("task cancellation hang guard");
    }
    // Body failure is propagated only after namespace and sessions are cleaned.
    tokio::time::timeout(FAILURE_GUARD, cleanup)
        .await
        .expect("namespace cleanup hang guard");
    result
        .expect("live probe hang guard")
        .expect("live probe task");
}

#[cfg(feature = "postgres")]
pub(super) async fn postgres<F, Fut>(operation: F)
where
    F: FnOnce(PostgresDatabase) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let url = std::env::var("SC_SQLX_POSTGRES_URL").expect("live database URL required");
    let (mut admin, name, db) = tokio::time::timeout(FAILURE_GUARD, async {
        let mut admin = sqlx::PgConnection::connect(&url).await.unwrap();
        let id: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
            .fetch_one(&mut admin)
            .await
            .unwrap();
        let name = format!("sc_pool_probe_{}", id.replace('-', ""));
        admin
            .execute(sqlx::query(sqlx::AssertSqlSafe(format!(
                "CREATE SCHEMA \"{name}\""
            ))))
            .await
            .unwrap();
        let db = PostgresDatabase::open(
            &url,
            PostgresOpenOptions {
                max_connections: 1,
                pool_deadline: FAILURE_GUARD,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let mut connection = db.pool.acquire().await.unwrap();
        connection
            .execute(sqlx::query(sqlx::AssertSqlSafe(format!(
                "SET search_path TO \"{name}\""
            ))))
            .await
            .unwrap();
        drop(connection);
        (admin, name, db)
    })
    .await
    .expect("Postgres namespace setup hang guard");
    let pool = db.pool.clone();
    finish(tokio::spawn(operation(db)), async move {
        pool.close().await;
        admin
            .execute(sqlx::query(sqlx::AssertSqlSafe(format!(
                "DROP SCHEMA \"{name}\" CASCADE"
            ))))
            .await
            .unwrap();
        admin.close().await.unwrap();
    })
    .await;
}

#[cfg(feature = "mysql")]
pub(super) async fn mysql<F, Fut>(operation: F)
where
    F: FnOnce(MySqlDatabase) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    use sqlx::ConnectOptions;
    let url = std::env::var("SC_SQLX_MYSQL_URL").expect("live database URL required");
    let (mut admin, name, db) = tokio::time::timeout(FAILURE_GUARD, async {
        let mut admin = sqlx::MySqlConnection::connect(&url).await.unwrap();
        let id: String = sqlx::query_scalar("SELECT UUID()")
            .fetch_one(&mut admin)
            .await
            .unwrap();
        let name = format!("sc_pool_probe_{}", id.replace('-', ""));
        admin
            .execute(sqlx::query(sqlx::AssertSqlSafe(format!(
                "CREATE DATABASE `{name}`"
            ))))
            .await
            .unwrap();
        let isolated = url
            .parse::<sqlx::mysql::MySqlConnectOptions>()
            .unwrap()
            .database(&name)
            .to_url_lossy();
        let db = MySqlDatabase::open(
            isolated.as_str(),
            MySqlOpenOptions {
                max_connections: 1,
                pool_deadline: FAILURE_GUARD,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        (admin, name, db)
    })
    .await
    .expect("MySQL namespace setup hang guard");
    let pool = db.pool.clone();
    finish(tokio::spawn(operation(db)), async move {
        pool.close().await;
        admin
            .execute(sqlx::query(sqlx::AssertSqlSafe(format!(
                "DROP DATABASE `{name}`"
            ))))
            .await
            .unwrap();
        admin.close().await.unwrap();
    })
    .await;
}
