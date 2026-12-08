use crate::reader_pool::{ReaderLanesMetricsSnapshot, ReaderPool};
mod native {
    use super::*;
    pub(super) struct SharedDb {
        pub(super) read_pool: ReaderPool,
    }
    include!("copied/reader_metrics_access.rs");
}
impl crate::SharedDb {
    /// Samples the shared reader lane without retaining a SQLite connection.
    pub fn reader_lane_metrics(&self) -> ReaderLanesMetricsSnapshot {
        native::SharedDb {
            read_pool: self.read_pool.clone(),
        }
        .reader_lane_metrics()
    }
}

#[cfg(feature = "async")]
#[cfg(test)]
mod tests {
    use crate::SharedDb;
    use crate::observability::NullSqliteObservability;
    use hexide_testing::{HANG_GUARD, await_guarded, recv_guarded};
    use std::sync::{Arc, mpsc};

    #[tokio::test]
    async fn snapshot_observes_a_real_held_reader() {
        let db =
            SharedDb::open_in_memory_with_observability(Arc::new(NullSqliteObservability)).unwrap();
        let reader = db.clone();
        let (entered, started) = tokio::sync::oneshot::channel();
        let (release, held) = mpsc::channel();
        let read = tokio::spawn(async move {
            reader
                .read_with_deadline_async(HANG_GUARD, move |connection| {
                    entered.send(()).unwrap();
                    recv_guarded(&held, &"release held metrics reader");
                    connection
                        .query_row("SELECT 7", [], |row| row.get::<_, i64>(0))
                        .map_err(crate::error::writer_error)
                })
                .await
        });
        await_guarded(started, &"reader entered native operation")
            .await
            .unwrap();
        let metrics = db.reader_lane_metrics();
        assert_eq!(metrics.iter().count(), 1);
        let shared = metrics.lane("shared").unwrap();
        assert_eq!(shared.lane, "shared");
        assert_eq!(shared.in_flight, 1);
        assert_eq!(shared.queue_depth, 0);
        assert_eq!(shared.pool_size, 8);
        assert_eq!(shared.last_checkpoint_succeeded, None);
        release.send(()).unwrap();
        assert_eq!(
            await_guarded(read, &"held reader completion")
                .await
                .unwrap()
                .unwrap(),
            7
        );
    }
}
