include!("../common.rs");
include!("../store_map.rs");

use std::path::PathBuf;
use std::sync::Arc;

use schema::WidgetRow;
pub use store_adaptor::apply_sqlite_schema;
use tokio::sync::Mutex;

/// SQLite plus {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }}. Service depends on the adaptor, not on the store crates.
///
/// Deletion is remote-first without a cross-database transaction. If SQLite
/// fails, its row remains available for a retry; a missing remote row is safe.
#[derive(Debug, Clone)]
pub struct Stores {
    sqlite: store_adaptor::SqliteStore,
    remote: store_adaptor::{{ db | remove: "sqlite-" | replace: "mysql", "Mysql" | replace: "postgres", "Postgres" }}Store,
    flags: store_adaptor::TableFlags,
    sync_delete: Arc<Mutex<()>>,
}

impl Stores {
    /// Shares the application's SQLite database with its scheduler.
    pub fn sqlite_database(&self) -> sc_runtime_db_sqlite::SharedDb {
        self.sqlite.database()
    }

    /// Opens SQLite at `sqlite` and {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} at `remote`.
    ///
    /// `sqlite` is a filesystem path. `remote` is a {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL. Each value
    /// becomes its own `OpenConfig { url }`. This function does not read a
    /// `{{ db | remove: "sqlite-" }}://` prefix to choose an engine, and it does not open SQLite
    /// with the remote URL.
    ///
    /// # Errors
    ///
    /// Returns [`StoreOpenError`] when membership rejects `widgets` or either
    /// database cannot be opened.
    pub async fn open(sqlite: PathBuf, remote: String) -> Result<Self, StoreOpenError> {
        let flags = store_adaptor::layout_flags().map_err(membership_error)?;
        flags
            .ensure_shared_table("widgets")
            .map_err(membership_error)?;
        let sqlite = store_adaptor::open_sqlite(&schema::OpenConfig::sqlite(sqlite))
            .await
            .map_err(open_error)?;
        let remote = store_adaptor::open_{{ db | remove: "sqlite-" }}(&schema::OpenConfig::{{ db | remove: "sqlite-" }}(remote))
            .await
            .map_err(open_error)?;
        Ok(Self {
            sqlite,
            remote,
            flags,
            sync_delete: Arc::new(Mutex::new(())),
        })
    }

    async fn check_connectivity(&self) -> Result<(), OpError> {
        store_adaptor::probe_sqlite(&self.sqlite)
            .await
            .map_err(store_query)?;
        store_adaptor::probe_{{ db | remove: "sqlite-" }}(&self.remote)
            .await
            .map_err(store_query)
    }

    /// Copies the bounded shared widget table to the remote store.
    ///
    /// The application schedules this separately from widget creation. A sync
    /// failure is returned to the scheduler and does not change a local write.
    pub async fn sync_shared_widgets(&self) -> Result<(), OpError> {
        with_pairing_lock(
            &self.sync_delete,
            sync_shared_rows(&self.sqlite, &self.remote, &self.flags),
        )
        .await
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        insert_local_widget_row(&self.sqlite, name).await
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        match store_adaptor::get_widget(&self.sqlite, id)
            .await
            .map_err(store_query)?
        {
            Some(row) => Ok(Some(text_row(row)?)),
            None => Ok(None),
        }
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, OpError> {
        let removed = with_pairing_lock(
            &self.sync_delete,
            store_adaptor::delete_paired(
                store_adaptor::delete_{{ db | remove: "sqlite-" }}(&self.remote, id),
                store_adaptor::delete_sqlite(&self.sqlite, id),
            ),
        )
        .await
        .map_err(store_query)?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}

async fn insert_local_widget_row(
    sqlite: &store_adaptor::SqliteStore,
    name: &str,
) -> Result<RowText, OpError> {
    let row: WidgetRow = store_adaptor::insert_widget(sqlite, name)
        .await
        .map_err(store_query)?;
    text_row(row)
}

async fn sync_shared_rows<S, D>(
    sqlite: &S,
    remote: &D,
    flags: &store_adaptor::TableFlags,
) -> Result<(), OpError>
where
    S: schema::EngineStore,
    D: schema::EngineStore,
{
    store_adaptor::copy_shared_rows(
        sqlite,
        remote,
        &schema::TableName::widgets(),
        flags,
        &store_adaptor::CopyRollup,
    )
    .await
    .map_err(store_query)
}

async fn with_pairing_lock<F>(lock: &Mutex<()>, operation: F) -> F::Output
where
    F: std::future::Future,
{
    let _guard = lock.lock().await;
    operation.await
}


#[cfg(test)]
mod tests {
    use std::{
        future::{poll_fn, Future},
        task::Poll,
    };
    use tokio::sync::{oneshot, Mutex};

    use schema::{EngineStore, OpenConfig, RowRecord, StoreCode, StoreError, TableName};

    use super::{insert_local_widget_row, sync_shared_rows, with_pairing_lock};

    struct FailingRemote;

    impl EngineStore for FailingRemote {
        async fn open(_: &OpenConfig) -> Result<Self, StoreError> {
            Ok(Self)
        }

        async fn read_rows(&self, _: &TableName) -> Result<Vec<RowRecord>, StoreError> {
            Ok(Vec::new())
        }

        async fn write_rows(
            &self,
            _: &TableName,
            _: &[RowRecord],
        ) -> Result<(), StoreError> {
            Err(StoreError::new(
                StoreCode::Unavailable,
                "controlled remote copy failure",
            ))
        }
    }

    #[tokio::test]
    async fn local_create_succeeds_when_separate_sync_fails() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let sqlite = store_adaptor::open_sqlite(&OpenConfig::sqlite(
            directory.path().join("widgets.db"),
        ))
        .await
        .expect("open local store");
        let created = insert_local_widget_row(&sqlite, "local widget")
            .await
            .expect("local create");
        let flags = store_adaptor::layout_flags().expect("layout flags");
        let error = sync_shared_rows(&sqlite, &FailingRemote, &flags)
            .await
            .expect_err("scheduled sync");

        assert_eq!(error.code.as_str(), "STORE.UNAVAILABLE");
        let stored = store_adaptor::get_widget(&sqlite, created.id.as_str())
            .await
            .expect("read local row");
        assert!(stored.is_some());
    }

    struct GatedSource {
        rows: Mutex<Vec<RowRecord>>,
        snapshot_captured: Mutex<Option<oneshot::Sender<()>>>,
        release_snapshot: Mutex<Option<oneshot::Receiver<()>>>,
    }

    impl EngineStore for GatedSource {
        async fn open(_: &OpenConfig) -> Result<Self, StoreError> {
            Err(StoreError::new(
                StoreCode::Connection,
                "test source is preconfigured",
            ))
        }

        async fn read_rows(&self, _: &TableName) -> Result<Vec<RowRecord>, StoreError> {
            let snapshot = self.rows.lock().await.clone();
            let captured = self.snapshot_captured.lock().await.take();
            if let Some(captured) = captured {
                let _ = captured.send(());
            }
            let release = self.release_snapshot.lock().await.take();
            if let Some(release) = release {
                let _ = release.await;
            }
            Ok(snapshot)
        }

        async fn write_rows(
            &self,
            _: &TableName,
            rows: &[RowRecord],
        ) -> Result<(), StoreError> {
            *self.rows.lock().await = rows.to_vec();
            Ok(())
        }
    }

    #[derive(Default)]
    struct MemoryRemote {
        rows: Mutex<Vec<RowRecord>>,
    }

    impl EngineStore for MemoryRemote {
        async fn open(_: &OpenConfig) -> Result<Self, StoreError> {
            Ok(Self::default())
        }

        async fn read_rows(&self, _: &TableName) -> Result<Vec<RowRecord>, StoreError> {
            Ok(self.rows.lock().await.clone())
        }

        async fn write_rows(
            &self,
            _: &TableName,
            rows: &[RowRecord],
        ) -> Result<(), StoreError> {
            *self.rows.lock().await = rows.to_vec();
            Ok(())
        }
    }

    #[tokio::test]
    async fn delete_waits_for_snapshot_sync_and_removes_remote_row() {
        let row = RowRecord {
            table: TableName::new("widgets").expect("table"),
            payload: br#"{"id":"widget-1"}"#.to_vec(),
        };
        let (captured_tx, captured_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let source = std::sync::Arc::new(GatedSource {
            rows: Mutex::new(vec![row.clone()]),
            snapshot_captured: Mutex::new(Some(captured_tx)),
            release_snapshot: Mutex::new(Some(release_rx)),
        });
        let remote = std::sync::Arc::new(MemoryRemote {
            rows: Mutex::new(vec![row]),
        });
        let lock = std::sync::Arc::new(Mutex::new(()));
        let flags = store_adaptor::layout_flags().expect("layout flags");
        let sync_source = std::sync::Arc::clone(&source);
        let sync_remote = std::sync::Arc::clone(&remote);
        let sync_lock = std::sync::Arc::clone(&lock);
        let sync = tokio::spawn(async move {
            with_pairing_lock(
                &sync_lock,
                sync_shared_rows(sync_source.as_ref(), sync_remote.as_ref(), &flags),
            )
            .await
        });

        captured_rx.await.expect("sync captured source snapshot");
        let delete_source = std::sync::Arc::clone(&source);
        let delete_remote = std::sync::Arc::clone(&remote);
        let mut delete = Box::pin(with_pairing_lock(&lock, async move {
            store_adaptor::delete_paired(
                async {
                    delete_remote.rows.lock().await.clear();
                    Ok::<_, StoreError>(true)
                },
                async {
                    delete_source.rows.lock().await.clear();
                    Ok::<_, StoreError>(true)
                },
            )
            .await
        }));
        poll_fn(|cx| match delete.as_mut().poll(cx) {
            Poll::Pending => Poll::Ready(()),
            Poll::Ready(_) => panic!("delete entered before sync released the paired lock"),
        })
        .await;

        release_tx.send(()).expect("release sync snapshot");
        sync.await.expect("sync task").expect("sync rows");
        assert!(delete.await.expect("paired delete"));
        assert!(remote.rows.lock().await.is_empty());
    }
}
