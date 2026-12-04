use crate::{error::map_error, mysql::Driver, pool::MySqlDatabase};
use sc_storage::{
    SchemaDriver, SchemaSpec, StorageEngine, StorageError, StorageErrorKind, Transaction,
    TransactionMode, UpgradeStep,
};
use sqlx::{MySqlConnection, Row};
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
fn incomplete(error: impl std::error::Error + Send + Sync + 'static) -> StorageError {
    StorageError::new(StorageErrorKind::Other, "DBSX.SCHEMA_STEP_INCOMPLETE", error.to_string(), true, "Statements of the failed step may have been applied; correct the cause and retry from the first statement.").with_source(error)
}
async fn lock_name(conn: &mut MySqlConnection, owner: &str) -> Result<String, StorageError> {
    sqlx::query_scalar(
        "SELECT CONCAT('sc_schema_', LEFT(SHA2(CONCAT(DATABASE(), CHAR(0), ?), 256), 48))",
    )
    .bind(owner)
    .fetch_one(conn)
    .await
    .map_err(map_error)
}
async fn lock(conn: &mut MySqlConnection, name: &str, wait: Duration) -> Result<(), StorageError> {
    let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, ?)")
        .bind(name)
        .bind(wait.as_secs_f64())
        .fetch_one(conn)
        .await
        .map_err(map_error)?;
    match acquired {
        Some(1) => Ok(()),
        Some(0) => Err(StorageError::new(
            StorageErrorKind::Timeout,
            "DBSX.SCHEMA_LOCK_TIMEOUT",
            "schema lock wait expired",
            true,
            "Retry after the other registration completes.",
        )),
        _ => Err(mismatch("database could not acquire schema lock")),
    }
}
async fn unlock(conn: &mut MySqlConnection, name: &str) -> Result<(), StorageError> {
    let released: Option<i64> = sqlx::query_scalar("SELECT RELEASE_LOCK(?)")
        .bind(name)
        .fetch_one(conn)
        .await
        .map_err(map_error)?;
    if released == Some(1) {
        Ok(())
    } else {
        Err(mismatch("database could not release schema lock"))
    }
}
async fn setup(conn: &mut MySqlConnection, wait: Duration) -> Result<(), StorageError> {
    let name = lock_name(conn, "table").await?;
    lock(conn, &name, wait).await?;
    let result = sqlx::query("CREATE TABLE IF NOT EXISTS schema_versions (owner VARCHAR(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin PRIMARY KEY, schema_version TEXT NOT NULL)").execute(&mut *conn).await.map_err(map_error);
    let release = unlock(conn, &name).await;
    result?;
    release
}
async fn version(conn: &mut MySqlConnection, owner: &str) -> Result<Option<String>, StorageError> {
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'schema_versions'").fetch_one(&mut *conn).await.map_err(map_error)?;
    if exists == 0 {
        return Ok(None);
    }
    sqlx::query("SELECT schema_version FROM schema_versions WHERE owner = ?")
        .bind(owner)
        .fetch_optional(&mut *conn)
        .await
        .map_err(map_error)?
        .map(|row| row.try_get(0).map_err(map_error))
        .transpose()
}
async fn statements(conn: &mut MySqlConnection, sql: &[String]) -> Result<(), StorageError> {
    for statement in sql {
        // SchemaSpec carries application-authored SQL; it is not a row-value query.
        sqlx::raw_sql(sqlx::AssertSqlSafe(statement.as_str()))
            .execute(&mut *conn)
            .await
            .map_err(incomplete)?;
    }
    Ok(())
}
impl SchemaDriver for MySqlDatabase {
    fn engine(&self) -> StorageEngine {
        StorageEngine::MySql
    }
    async fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
        let mut conn = self.pool.acquire().await.map_err(map_error)?;
        version(&mut conn, owner).await
    }
    async fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        let mut conn = self.pool.acquire().await.map_err(map_error)?;
        // A cancelled future must close the session rather than return named locks to the pool.
        conn.close_on_drop();
        let name = lock_name(&mut conn, &format!("owner:{}", spec.owner())).await?;
        lock(&mut conn, &name, self.schema_lock_wait).await?;
        let result = async {
            if version(&mut conn, spec.owner()).await?.is_some() {
                return Ok(false);
            }
            setup(&mut conn, self.schema_lock_wait).await?;
            let sql = spec
                .create_statements(StorageEngine::MySql)
                .ok_or_else(|| mismatch("missing MySQL create statements"))?;
            statements(&mut conn, sql).await?;
            sqlx::query("INSERT INTO schema_versions (owner, schema_version) VALUES (?, ?)")
                .bind(spec.owner())
                .bind(spec.target_version())
                .execute(&mut *conn)
                .await
                .map_err(incomplete)?;
            Ok(true)
        }
        .await;
        let release = unlock(&mut conn, &name).await;
        let changed = result?;
        release?;
        Ok(changed)
    }
    async fn run_upgrade_step(
        &self,
        owner: &str,
        step: &UpgradeStep,
    ) -> Result<bool, StorageError> {
        let mut conn = self.pool.acquire().await.map_err(map_error)?;
        conn.close_on_drop();
        let name = lock_name(&mut conn, &format!("owner:{owner}")).await?;
        lock(&mut conn, &name, self.schema_lock_wait).await?;
        let result = async {
            let current = version(&mut conn, owner).await?;
            if current.as_deref() != Some(step.from_version()) { return Ok(false); }
            let sql = step.statements(StorageEngine::MySql).ok_or_else(|| mismatch("missing MySQL upgrade statements"))?;
            statements(&mut conn, sql).await?;
            let mut tx = sqlx::Connection::begin(&mut *conn).await.map_err(map_error)?;
            if let Some(data) = step.data_step() {
                let mut driver = Driver { connection: &mut tx };
                let mut handle = Transaction::new(&mut driver, TransactionMode::ReadWrite);
                let result = data(&mut handle).await;
                handle.finish(result).map_err(incomplete)?;
            }
            let changed = sqlx::query("UPDATE schema_versions SET schema_version = ? WHERE owner = ? AND schema_version = ?").bind(step.to_version()).bind(owner).bind(step.from_version()).execute(&mut *tx).await.map_err(incomplete)?;
            if changed.rows_affected() != 1 { return Err(mismatch("schema version compare-and-set failed")); }
            tx.commit().await.map(|()| true).map_err(incomplete)
        }.await;
        let release = unlock(&mut conn, &name).await;
        let changed = result?;
        release?;
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MySqlOpenOptions;
    use tokio::sync::oneshot;
    #[tokio::test]
    #[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
    async fn held_owner_lock_returns_timeout() {
        let url = std::env::var("SC_SQLX_MYSQL_URL").expect("live URL");
        let db = MySqlDatabase::open(
            &url,
            MySqlOpenOptions {
                schema_lock_wait: Duration::from_millis(50),
                ..Default::default()
            },
        )
        .await
        .expect("open database");
        let owner = format!("schema-lock-mysql-{}", std::process::id());
        let holder_db = db.clone();
        let holder_owner = owner.clone();
        let (ready_tx, ready_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let holder = tokio::spawn(async move {
            let mut conn = holder_db.pool.acquire().await.expect("holder connection");
            conn.close_on_drop();
            let name = lock_name(&mut conn, &format!("owner:{holder_owner}"))
                .await
                .expect("lock name");
            lock(&mut conn, &name, Duration::from_secs(10))
                .await
                .expect("hold owner lock");
            ready_tx.send(()).expect("signal acquired");
            tokio::time::timeout(Duration::from_secs(60), release_rx)
                .await
                .expect("release guard")
                .expect("release signal");
            unlock(&mut conn, &name).await.expect("release lock");
        });
        tokio::time::timeout(Duration::from_secs(60), ready_rx)
            .await
            .expect("ready guard")
            .expect("ready signal");
        let spec = SchemaSpec::new(owner, "1").add_create_statement(
            StorageEngine::MySql,
            "CREATE TABLE lock_test_mysql (id BIGINT)",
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
    #[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
    async fn held_table_lock_returns_timeout() {
        let url = std::env::var("SC_SQLX_MYSQL_URL").expect("live URL");
        let db = MySqlDatabase::open(
            &url,
            MySqlOpenOptions {
                schema_lock_wait: Duration::from_millis(50),
                ..Default::default()
            },
        )
        .await
        .expect("open database");
        let owner = format!("table-lock-mysql-{}", std::process::id());
        let holder_db = db.clone();
        let (ready_tx, ready_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let holder = tokio::spawn(async move {
            let mut conn = holder_db.pool.acquire().await.expect("holder connection");
            conn.close_on_drop();
            let name = lock_name(&mut conn, "table").await.expect("lock name");
            lock(&mut conn, &name, Duration::from_secs(10))
                .await
                .expect("hold table lock");
            ready_tx.send(()).expect("signal acquired");
            tokio::time::timeout(Duration::from_secs(60), release_rx)
                .await
                .expect("release guard")
                .expect("release signal");
            unlock(&mut conn, &name).await.expect("release lock");
        });
        tokio::time::timeout(Duration::from_secs(60), ready_rx)
            .await
            .expect("ready guard")
            .expect("ready signal");
        let spec = SchemaSpec::new(owner, "1").add_create_statement(
            StorageEngine::MySql,
            "CREATE TABLE lock_test_mysql (id BIGINT)",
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
