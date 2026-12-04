use crate::{error::map_error, pool::PostgresDatabase, postgres::Driver};
use sc_storage::{
    SchemaDriver, SchemaSpec, StorageEngine, StorageError, StorageErrorKind, Transaction,
    TransactionMode, UpgradeStep,
};
use sqlx::{PgConnection, Row};
use std::time::Duration;

fn mismatch(message: &str) -> StorageError {
    StorageError::new(
        StorageErrorKind::SchemaMismatch,
        "DBSX.SCHEMA_MISMATCH",
        message,
        false,
        "Review the schema version and migration path.",
    )
}
fn lock_error(error: sqlx::Error) -> StorageError {
    if matches!(&error, sqlx::Error::Database(e) if e.code().as_deref() == Some("55P03")) {
        StorageError::new(
            StorageErrorKind::Timeout,
            "DBSX.SCHEMA_LOCK_TIMEOUT",
            "schema lock wait expired",
            true,
            "Retry after the other registration completes.",
        )
        .with_source(error)
    } else {
        map_error(error)
    }
}
async fn locks(conn: &mut PgConnection, owner: &str, wait: Duration) -> Result<(), StorageError> {
    let millis = wait.as_millis().max(1).min(i32::MAX as u128);
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(format!("{millis}ms"))
        .execute(&mut *conn)
        .await
        .map_err(map_error)?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 431723))")
        .bind(owner)
        .execute(&mut *conn)
        .await
        .map_err(lock_error)?;
    sqlx::query("SELECT pg_advisory_xact_lock(431723, 1)")
        .execute(&mut *conn)
        .await
        .map_err(lock_error)?;
    sqlx::query("SELECT set_config('lock_timeout', '0', true)")
        .execute(&mut *conn)
        .await
        .map_err(map_error)?;
    Ok(())
}
async fn version(conn: &mut PgConnection, owner: &str) -> Result<Option<String>, StorageError> {
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('schema_versions') IS NOT NULL")
        .fetch_one(&mut *conn)
        .await
        .map_err(map_error)?;
    if !exists {
        return Ok(None);
    }
    sqlx::query("SELECT schema_version FROM schema_versions WHERE owner = $1")
        .bind(owner)
        .fetch_optional(&mut *conn)
        .await
        .map_err(map_error)?
        .map(|row| row.try_get(0).map_err(map_error))
        .transpose()
}
async fn statements(conn: &mut PgConnection, sql: &[String]) -> Result<(), StorageError> {
    for statement in sql {
        // SchemaSpec is supplied by the application as SQL, not constructed from row values.
        sqlx::raw_sql(sqlx::AssertSqlSafe(statement.as_str()))
            .execute(&mut *conn)
            .await
            .map_err(map_error)?;
    }
    Ok(())
}
impl SchemaDriver for PostgresDatabase {
    fn engine(&self) -> StorageEngine {
        StorageEngine::Postgres
    }
    async fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
        let mut conn = self.pool.acquire().await.map_err(map_error)?;
        version(&mut conn, owner).await
    }
    async fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        let mut tx = self.pool.begin().await.map_err(map_error)?;
        locks(&mut tx, spec.owner(), self.schema_lock_wait).await?;
        if version(&mut tx, spec.owner()).await?.is_some() {
            return Ok(false);
        }
        sqlx::query("CREATE TABLE IF NOT EXISTS schema_versions (owner TEXT PRIMARY KEY, schema_version TEXT NOT NULL)")
            .execute(&mut *tx).await.map_err(map_error)?;
        let sql = spec
            .create_statements(StorageEngine::Postgres)
            .ok_or_else(|| mismatch("missing PostgreSQL create statements"))?;
        statements(&mut tx, sql).await?;
        sqlx::query("INSERT INTO schema_versions (owner, schema_version) VALUES ($1, $2)")
            .bind(spec.owner())
            .bind(spec.target_version())
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
        tx.commit().await.map(|()| true).map_err(map_error)
    }
    async fn run_upgrade_step(
        &self,
        owner: &str,
        step: &UpgradeStep,
    ) -> Result<bool, StorageError> {
        let mut tx = self.pool.begin().await.map_err(map_error)?;
        locks(&mut tx, owner, self.schema_lock_wait).await?;
        let current = version(&mut tx, owner).await?;
        if current.as_deref() != Some(step.from_version()) {
            return Ok(false);
        }
        let sql = step
            .statements(StorageEngine::Postgres)
            .ok_or_else(|| mismatch("missing PostgreSQL upgrade statements"))?;
        statements(&mut tx, sql).await?;
        if let Some(data) = step.data_step() {
            let mut driver = Driver {
                connection: &mut tx,
            };
            let mut handle = Transaction::new(&mut driver, TransactionMode::ReadWrite);
            let result = data(&mut handle).await;
            handle.finish(result)?;
        }
        let result = sqlx::query("UPDATE schema_versions SET schema_version = $1 WHERE owner = $2 AND schema_version = $3").bind(step.to_version()).bind(owner).bind(step.from_version()).execute(&mut *tx).await.map_err(map_error)?;
        if result.rows_affected() != 1 {
            return Err(mismatch("schema version compare-and-set failed"));
        }
        tx.commit().await.map(|()| true).map_err(map_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PostgresOpenOptions;
    use tokio::sync::oneshot;
    #[tokio::test]
    #[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
    async fn held_owner_lock_returns_timeout() {
        let url = std::env::var("SC_SQLX_POSTGRES_URL").expect("live URL");
        let db = PostgresDatabase::open(
            &url,
            PostgresOpenOptions {
                schema_lock_wait: Duration::from_millis(50),
                ..Default::default()
            },
        )
        .await
        .expect("open database");
        let owner = format!("schema-lock-pg-{}", std::process::id());
        let holder_db = db.clone();
        let holder_owner = owner.clone();
        let (ready_tx, ready_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let holder = tokio::spawn(async move {
            let mut tx = holder_db.pool.begin().await.expect("holder transaction");
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 431723))")
                .bind(holder_owner)
                .execute(&mut *tx)
                .await
                .expect("hold owner lock");
            ready_tx.send(()).expect("signal acquired");
            tokio::time::timeout(Duration::from_secs(60), release_rx)
                .await
                .expect("release guard")
                .expect("release signal");
            tx.commit().await.expect("release lock");
        });
        tokio::time::timeout(Duration::from_secs(60), ready_rx)
            .await
            .expect("ready guard")
            .expect("ready signal");
        let spec = SchemaSpec::new(owner, "1").add_create_statement(
            StorageEngine::Postgres,
            "CREATE TABLE lock_test_pg (id BIGINT)",
        );
        let error = tokio::time::timeout(
            Duration::from_secs(60),
            sc_storage::register_schema(&db, &spec),
        )
        .await
        .expect("registration guard")
        .expect_err("held lock must time out");
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        release_tx.send(()).expect("release holder");
        tokio::time::timeout(Duration::from_secs(60), holder)
            .await
            .expect("join guard")
            .expect("holder task");
    }
    #[tokio::test]
    #[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
    async fn held_table_lock_returns_timeout() {
        let url = std::env::var("SC_SQLX_POSTGRES_URL").expect("live URL");
        let db = PostgresDatabase::open(
            &url,
            PostgresOpenOptions {
                schema_lock_wait: Duration::from_millis(50),
                ..Default::default()
            },
        )
        .await
        .expect("open database");
        let owner = format!("table-lock-pg-{}", std::process::id());
        let holder_db = db.clone();
        let (ready_tx, ready_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let holder = tokio::spawn(async move {
            let mut tx = holder_db.pool.begin().await.expect("holder transaction");
            sqlx::query("SELECT pg_advisory_xact_lock(431723, 1)")
                .execute(&mut *tx)
                .await
                .expect("hold table lock");
            ready_tx.send(()).expect("signal acquired");
            tokio::time::timeout(Duration::from_secs(60), release_rx)
                .await
                .expect("release guard")
                .expect("release signal");
            tx.commit().await.expect("release lock");
        });
        tokio::time::timeout(Duration::from_secs(60), ready_rx)
            .await
            .expect("ready guard")
            .expect("ready signal");
        let spec = SchemaSpec::new(owner, "1").add_create_statement(
            StorageEngine::Postgres,
            "CREATE TABLE lock_test_pg (id BIGINT)",
        );
        let error = tokio::time::timeout(
            Duration::from_secs(60),
            sc_storage::register_schema(&db, &spec),
        )
        .await
        .expect("registration guard")
        .expect_err("held lock must time out");
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        release_tx.send(()).expect("release holder");
        tokio::time::timeout(Duration::from_secs(60), holder)
            .await
            .expect("join guard")
            .expect("holder task");
    }
}
