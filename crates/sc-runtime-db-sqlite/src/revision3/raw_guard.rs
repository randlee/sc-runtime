//! Raw-use authorization is active during prepare/use; the hook is cleared before writer reuse.
use rusqlite::{
    Connection,
    hooks::{AuthAction, AuthContext, Authorization},
};
use std::cell::Cell;
thread_local! { static RAW: Cell<bool> = const { Cell::new(false) }; }
pub(crate) fn scope<T>(
    connection: &mut Connection,
    operation: impl FnOnce(&mut Connection) -> Result<T, sc_storage::StorageError>,
) -> Result<T, sc_storage::StorageError> {
    connection
        .authorizer(Some(|context: AuthContext<'_>| match context.action {
            AuthAction::Transaction { .. }
            | AuthAction::Savepoint { .. }
            | AuthAction::Pragma { .. }
            | AuthAction::Attach { .. }
            | AuthAction::Detach { .. }
                if RAW.get() =>
            {
                Authorization::Deny
            }
            _ => Authorization::Allow,
        }))
        .map_err(crate::error::writer_error)?;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| operation(connection)))
        .unwrap_or_else(|_| Err(crate::transaction::closed()));
    connection
        .authorizer(None::<fn(AuthContext<'_>) -> Authorization>)
        .map_err(crate::error::writer_error)?;
    result
}
pub(crate) struct Guard(bool);
impl Guard {
    pub(crate) fn enter() -> Self {
        Self(RAW.replace(true))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        RAW.set(self.0);
    }
}

#[cfg(test)]
mod tests {
    use crate::SharedDb;
    use sc_storage::{StorageError, StorageValue as V, conformance::Item};
    #[test]
    fn authorizer_is_cleared_after_success_error_and_recovered_panic() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        for outcome in 0..3 {
            let result = super::scope(&mut connection, |_| match outcome {
                0 => Ok(()),
                1 => Err(crate::transaction::closed()),
                _ => panic!("controlled raw-scope unwind"),
            });
            assert_eq!(result.is_ok(), outcome == 0);
            // With an active raw-use flag this succeeds only if the hook was removed.
            let _raw = super::Guard::enter();
            connection
                .execute_batch("PRAGMA recursive_triggers=ON")
                .unwrap();
        }
    }
    const ESCAPES: &[&str] = &[
        "PRAGMA recursive_triggers=ON",
        "ATTACH DATABASE ':memory:' AS escaped",
        "DETACH DATABASE retained",
    ];
    fn database() -> SharedDb {
        let db =
            SharedDb::open_in_memory_with_observability(crate::test_util::observability()).unwrap();
        db.apply_schema("CREATE TABLE conformance_items(id INTEGER PRIMARY KEY,label TEXT NOT NULL,score INTEGER,ratio REAL NOT NULL)").unwrap();
        db.writer_queue.with_connection(|c| {
            c.execute_batch("ATTACH DATABASE ':memory:' AS retained")
                .unwrap()
        });
        db
    }
    fn state(db: &SharedDb) -> (i64, Vec<String>) {
        db.writer_queue.with_connection(|c| {
            let triggers = c
                .pragma_query_value(None, "recursive_triggers", |r| r.get(0))
                .unwrap();
            let mut q = c.prepare("PRAGMA database_list").unwrap();
            let names = q
                .query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            (triggers, names)
        })
    }
    fn item(id: i64) -> Item {
        Item {
            id,
            label: "state guard".into(),
            score: None,
            ratio: 1.5,
        }
    }
    #[cfg(feature = "async")]
    #[tokio::test]
    async fn async_raw_state_changes_are_refused_rolled_back_and_writer_reusable() {
        use crate::{SqlReader, SqlWriter};
        use sc_storage::{Reader, Transactional, Tx, Writer};
        for sql in ESCAPES {
            let db = database();
            let before = state(&db);
            let result: Result<(), StorageError> = Transactional::transaction(&db, |tx| {
                Box::pin(async move {
                    Tx::insert(tx, &item(1)).await?;
                    assert!(
                        SqlReader::query(tx, sql, &[]).await.is_err(),
                        "query accepted state command: {sql}"
                    );
                    SqlWriter::execute(tx, sql, &[]).await?;
                    Ok(())
                })
            })
            .await;
            assert!(
                result.is_err(),
                "raw connection-state statement was accepted: {sql}"
            );
            assert_eq!(state(&db), before, "state escaped rollback: {sql}");
            assert!(
                Reader::<Item>::get(&db, &[V::Integer(1)])
                    .await
                    .unwrap()
                    .is_none()
            );
            Writer::<Item>::upsert(&db, &item(2)).await.unwrap();
            assert_eq!(
                Reader::<Item>::get(&db, &[V::Integer(2)]).await.unwrap(),
                Some(item(2))
            );
        }
    }
    #[cfg(feature = "sync")]
    #[test]
    fn sync_raw_state_changes_are_refused_rolled_back_and_writer_reusable() {
        use crate::sync::{SqlReader, SqlWriter};
        use sc_storage::sync::{Reader, Transactional, Tx, Writer};
        for sql in ESCAPES {
            let db = database();
            let before = state(&db);
            let result: Result<(), StorageError> = Transactional::transaction(&db, |tx| {
                Tx::insert(tx, &item(1))?;
                assert!(
                    SqlReader::query(tx, sql, &[]).is_err(),
                    "query accepted state command: {sql}"
                );
                SqlWriter::execute(tx, sql, &[])?;
                Ok(())
            });
            assert!(
                result.is_err(),
                "raw connection-state statement was accepted: {sql}"
            );
            assert_eq!(state(&db), before, "state escaped rollback: {sql}");
            assert!(
                Reader::<Item>::get(&db, &[V::Integer(1)])
                    .unwrap()
                    .is_none()
            );
            Writer::<Item>::upsert(&db, &item(2)).unwrap();
            assert_eq!(
                Reader::<Item>::get(&db, &[V::Integer(2)]).unwrap(),
                Some(item(2))
            );
        }
    }
}
