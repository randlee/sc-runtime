//! Several reads inside one `BEGIN DEFERRED` snapshot on one pooled reader
//! connection. Readers do not wait on the writer under WAL, so the closure
//! sees one consistent view without queueing behind a writer transaction.
use crate::{SharedDb, error::writer_error, ports::sync::SqlReader, writer::ops::ReadOp};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use sc_storage::{StorageError, StorageValue};
use std::time::Duration;

/// Private handle to one read snapshot, lent to the closure as `&mut dyn
/// SqlReader`. Every statement runs on the same pooled reader connection in
/// the same transaction, so all observe the database as of the first one.
/// Any SQLite syntax is accepted (`INDEXED BY`, `unixepoch()`, `EXISTS`,
/// `UNION ALL`); a statement SQLite reports as not read-only is refused.
struct Snapshot<'c> {
    connection: &'c Connection,
}

impl SqlReader for Snapshot<'_> {
    fn query(
        &mut self,
        sql: &str,
        params: &[StorageValue],
    ) -> Result<Vec<Vec<StorageValue>>, StorageError> {
        ReadOp::checked(sql, params, true)?
            .execute(self.connection)
            .map_err(|error| {
                // The reader authorizer (sql/raw_guard.rs) denies transaction,
                // savepoint, attach, detach and pragma writes at prepare time.
                let denied = std::error::Error::source(&error)
                    .and_then(|source| source.downcast_ref::<rusqlite::Error>())
                    .and_then(rusqlite::Error::sqlite_error_code)
                    == Some(rusqlite::ErrorCode::AuthorizationForStatementDenied);
                if denied {
                    StorageError::invalid(
                        "snapshot reads refuse transaction, savepoint, attach, detach and pragma-write statements",
                    )
                } else {
                    error
                }
            })
    }
}

/// Runs `work` in one deferred read transaction. A closure error (or panic)
/// drops the transaction, which rolls it back.
fn run_snapshot<T>(
    connection: &Connection,
    work: impl FnOnce(&mut dyn SqlReader) -> Result<T, StorageError>,
) -> Result<T, StorageError> {
    let snapshot = Transaction::new_unchecked(connection, TransactionBehavior::Deferred)
        .map_err(writer_error)?;
    let value = work(&mut Snapshot { connection })?;
    snapshot.commit().map_err(writer_error)?;
    Ok(value)
}

impl SharedDb {
    /// Runs `work` on one pooled reader inside `BEGIN DEFERRED ... COMMIT`.
    /// The closure is synchronous and runs on the reader-pool thread. The
    /// first statement pins the snapshot; writer commits made afterwards are
    /// invisible to the rest of the closure. `deadline` bounds waiting for and
    /// running on a reader, as for the crate's other reads.
    ///
    /// `SqlReader::query` refuses statements SQLite reports as writes, and an
    /// authorizer refuses `BEGIN`, `COMMIT`, `ROLLBACK`, savepoints, `ATTACH`,
    /// `DETACH` and pragma writes (with `STO.INVALID`), so the closure cannot
    /// end the transaction or change the pooled reader's state. The closure
    /// holds one reader slot for its whole duration.
    ///
    /// The closure parameter is `crate::sync::SqlReader`; import it from
    /// there, not the async `SqlReader` at the crate root.
    ///
    /// # Errors
    /// Returns the closure's error (the transaction is rolled back), the
    /// SQLite failure of begin or commit, or a deadline error.
    pub fn read_snapshot<T>(
        &self,
        deadline: Duration,
        work: impl FnOnce(&mut dyn SqlReader) -> Result<T, StorageError> + Send + 'static,
    ) -> Result<T, StorageError>
    where
        T: Send + 'static,
    {
        self.read_pool
            .submit_blocking(deadline, move |c, _| Ok(run_snapshot(c, work)))
            .map_err(StorageError::from)?
    }

    /// Async form of [`SharedDb::read_snapshot`]: awaits the reader pool and
    /// runs the same synchronous closure on its thread. Requires both the
    /// `async` and `sync` cargo features, because the closure uses the sync
    /// `SqlReader` trait: the parameter is `crate::sync::SqlReader`, which
    /// must be imported from `sync`, not from the crate root (that name is the
    /// async trait).
    ///
    /// # Errors
    /// As [`SharedDb::read_snapshot`].
    #[cfg(feature = "async")]
    pub async fn read_snapshot_async<T>(
        &self,
        deadline: Duration,
        work: impl FnOnce(&mut dyn SqlReader) -> Result<T, StorageError> + Send + 'static,
    ) -> Result<T, StorageError>
    where
        T: Send + 'static,
    {
        self.read_with_deadline_async(deadline, move |c| run_snapshot(c, work))
            .await
    }
}

#[cfg(all(test, feature = "async"))]
mod tests {
    use super::*;
    use sc_storage::StorageValue as V;
    use std::sync::mpsc;

    const D: Duration = Duration::from_secs(30);

    fn db() -> (tempfile::TempDir, SharedDb) {
        let (dir, path) = crate::test_rows::file();
        let db = crate::test_rows::open(path).unwrap();
        db.apply_schema(
            "CREATE TABLE probe (n INTEGER); CREATE INDEX probe_n ON probe(n); \
             INSERT INTO probe VALUES (1);",
        )
        .unwrap();
        (dir, db)
    }

    /// One reader connection, so every call lands on the same connection.
    fn db_one_reader() -> (tempfile::TempDir, SharedDb) {
        let (dir, path) = crate::test_rows::file();
        let mut config = crate::SharedReadPoolConfig::default();
        config.pool.pool_size = std::num::NonZeroUsize::MIN;
        config.pool.max_quarantined = std::num::NonZeroUsize::MIN;
        config.pool.tool_class_max_in_flight = 0;
        let db = SharedDb::new(path, crate::test_rows::observability(), config).unwrap();
        db.apply_schema("CREATE TABLE probe (n INTEGER); INSERT INTO probe VALUES (1);")
            .unwrap();
        (dir, db)
    }

    fn query_only(r: &mut dyn SqlReader) -> Result<Vec<Vec<V>>, StorageError> {
        r.query("PRAGMA query_only", &[])
    }

    fn count(read: &mut dyn SqlReader) -> Result<i64, StorageError> {
        match read.query("SELECT count(*) FROM probe", &[])?.as_slice() {
            [row] => match row.as_slice() {
                [V::Integer(n)] => Ok(*n),
                other => panic!("unexpected row {other:?}"),
            },
            other => panic!("unexpected rows {other:?}"),
        }
    }

    #[tokio::test]
    async fn reader_connection_is_query_only() {
        let (_dir, db) = db();
        let pragma = db
            .read_snapshot_async(D, |r| r.query("PRAGMA query_only", &[]))
            .await
            .unwrap();
        assert_eq!(pragma, vec![vec![V::Integer(1)]]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn snapshot_read_returns_while_another_connection_holds_begin_immediate() {
        let (_dir, db) = db();
        let queue = db.writer_queue.clone();
        let (held, held_seen) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let holder = std::thread::spawn(move || {
            queue.with_connection(|c| {
                c.execute_batch("BEGIN IMMEDIATE; INSERT INTO probe VALUES (2);")
                    .unwrap();
                held.send(()).unwrap();
                hexide_testing::recv_guarded(&released, &"release writer");
                c.execute_batch("ROLLBACK").unwrap();
            })
        });
        hexide_testing::recv_guarded(&held_seen, &"writer holds transaction");
        let seen = db.read_snapshot_async(D, count).await.unwrap();
        assert_eq!(seen, 1, "uncommitted write is invisible and nothing waits");
        release.send(()).unwrap();
        holder.join().unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn write_between_two_statements_is_invisible_to_the_second() {
        let (_dir, db) = db();
        let (first_done, first_seen) = mpsc::channel();
        let (write_done, write_seen) = mpsc::channel();
        let reader = db.clone();
        let read = tokio::spawn(async move {
            reader
                .read_snapshot_async(D, move |r| {
                    let before = count(r)?;
                    first_done.send(()).unwrap();
                    hexide_testing::recv_guarded(&write_seen, &"writer commit");
                    Ok((before, count(r)?))
                })
                .await
        });
        hexide_testing::recv_guarded(&first_seen, &"first statement done");
        db.apply_schema("INSERT INTO probe VALUES (2)").unwrap();
        write_done.send(()).unwrap();
        assert_eq!(read.await.unwrap().unwrap(), (1, 1));
        let after = db.read_snapshot_async(D, count).await.unwrap();
        assert_eq!(after, 2, "a new snapshot sees the commit");
    }

    #[tokio::test]
    async fn second_statement_is_chosen_from_the_first_result() {
        let (_dir, db) = db();
        db.apply_schema("CREATE TABLE head (indexed INTEGER); INSERT INTO head VALUES (1);")
            .unwrap();
        async fn pick(db: &SharedDb) -> Result<Vec<Vec<V>>, StorageError> {
            db.read_snapshot_async(D, |r| {
                let head = r.query("SELECT indexed FROM head", &[])?;
                let sql = match head[0][0] {
                    V::Integer(1) => {
                        "SELECT n FROM probe INDEXED BY probe_n WHERE n = ?1 \
                         UNION ALL SELECT unixepoch() * 0 WHERE EXISTS (SELECT 1 FROM probe)"
                    }
                    _ => "SELECT -1 + 0 * ?1",
                };
                r.query(sql, &[V::Integer(1)])
            })
            .await
        }
        assert_eq!(
            pick(&db).await.unwrap(),
            vec![vec![V::Integer(1)], vec![V::Integer(0)]]
        );
        db.apply_schema("UPDATE head SET indexed = 0").unwrap();
        assert_eq!(pick(&db).await.unwrap(), vec![vec![V::Integer(-1)]]);
    }

    #[tokio::test]
    async fn closure_error_rolls_back_and_the_readers_stay_usable() {
        let (_dir, db) = db();
        for _ in 0..16 {
            let error = db
                .read_snapshot_async(D, |r| {
                    count(r)?;
                    Err::<(), _>(StorageError::invalid("closure refused"))
                })
                .await
                .unwrap_err();
            assert_eq!(error.code(), "STO.INVALID");
            // A transaction left open would fail the next BEGIN on that reader.
            assert_eq!(db.read_snapshot_async(D, count).await.unwrap(), 1);
        }
    }

    #[tokio::test]
    async fn write_statement_is_refused_and_leaves_nothing_behind() {
        let (_dir, db) = db();
        let error = db
            .read_snapshot_async(D, |r| {
                count(r)?;
                r.query("INSERT INTO probe VALUES (9)", &[])
            })
            .await
            .unwrap_err();
        assert_eq!(error.code(), "STO.INVALID");
        assert_eq!(db.read_snapshot_async(D, count).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn ending_the_transaction_from_inside_the_closure_fails_the_call() {
        let (_dir, db) = db();
        let result = db.read_snapshot_async(D, |r| r.query("COMMIT", &[])).await;
        assert!(result.is_err(), "the snapshot cannot be ended early");
        assert_eq!(db.read_snapshot_async(D, count).await.unwrap(), 1);
    }

    #[test]
    fn sync_single_statement_call_works() {
        let (_dir, db) = db();
        let rows = db
            .read_snapshot(D, |r| {
                r.query("SELECT max(n) + ?1 FROM probe", &[V::Integer(10)])
            })
            .unwrap();
        assert_eq!(rows, vec![vec![V::Integer(11)]]);
    }

    #[test]
    fn one_begin_deferred_is_open_across_the_statements_and_closed_after_the_call() {
        let (_dir, db) = db_one_reader();
        db.read_pool
            .submit_blocking(D, |c, _| {
                assert!(c.is_autocommit(), "no transaction before the call");
                let value = run_snapshot(c, |r| {
                    assert!(!c.is_autocommit(), "transaction open before statements");
                    count(r)?;
                    count(r)?;
                    assert!(!c.is_autocommit(), "same transaction after two statements");
                    Ok(())
                });
                assert!(c.is_autocommit(), "committed and closed after the call");
                Ok(value)
            })
            .unwrap()
            .unwrap();
    }

    #[test]
    fn transaction_control_statements_are_refused_and_the_call_fails() {
        let (_dir, db) = db_one_reader();
        for ending in ["COMMIT", "ROLLBACK"] {
            let result = db.read_snapshot(D, move |r| {
                count(r)?;
                let refused = r.query(ending, &[]).expect_err("transaction end refused");
                assert_eq!(refused.code(), "STO.INVALID");
                // Re-opening a snapshot mid-closure is refused as well.
                let begin = r.query("BEGIN", &[]).expect_err("BEGIN refused");
                assert_eq!(begin.code(), "STO.INVALID");
                count(r)
            });
            assert_eq!(result.unwrap(), 1, "{ending} did not end the snapshot");
        }
        // An error the closure swallows cannot turn ending + BEGIN into Ok.
        let swallowed = db.read_snapshot(D, |r| {
            let _ = r.query("COMMIT", &[]);
            let _ = r.query("BEGIN", &[]);
            count(r)
        });
        assert_eq!(swallowed.unwrap(), 1);
    }

    #[test]
    fn pragma_write_and_attach_are_refused_and_reader_stays_query_only() {
        let (_dir, db) = db_one_reader();
        // Twice: a denied statement is never cached as an allowed one.
        for _ in 0..2 {
            for sql in [
                "PRAGMA query_only = 0",
                "ATTACH ':memory:' AS z",
                "DETACH z",
                "SAVEPOINT s",
            ] {
                let error = db
                    .read_snapshot(D, move |r| r.query(sql, &[]))
                    .expect_err(sql);
                assert_eq!(error.code(), "STO.INVALID", "{sql}");
            }
            let rows = db.read_snapshot(D, query_only).unwrap();
            assert_eq!(
                rows,
                vec![vec![V::Integer(1)]],
                "same reader, still query-only"
            );
        }
    }

    #[test]
    fn closure_panic_returns_unavailable_and_the_reader_stays_usable() {
        // Sync coverage runs in the sync+async build; there is no sync-only fixture.
        let (_dir, db) = db_one_reader();
        let error = db
            .read_snapshot(D, |r| -> Result<(), StorageError> {
                count(r)?;
                panic!("closure panic");
            })
            .unwrap_err();
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Unavailable);
        assert_eq!(db.read_snapshot(D, count).unwrap(), 1);
        let rows = db.read_snapshot(D, query_only).unwrap();
        assert_eq!(rows, vec![vec![V::Integer(1)]]);
    }
}
