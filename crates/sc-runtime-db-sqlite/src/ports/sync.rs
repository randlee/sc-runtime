use super::*;
use crate::{SharedDb, transaction::Command};
use sc_storage::sync::{Reader, Transactional, Tx, Writer};
pub use sc_storage::sync::{SqlReader, SqlWriter};

macro_rules! producer {
    (($($owned:ident),*) $body:block) => {
        $body
    };
}
storage_ports!(; []; [];
    call_blocking, finish_blocking, submit, sync_query, sync_insert, sync_execute;
    R, F; [FnMut(&mut Self::Tx) -> Result<R, E> + Send]);
impl SqliteTx {
    fn open(db: &SharedDb) -> Result<Self, E> {
        Ok(Self {
            driver: Driver::open_blocking(db)?,
            pending: false,
        })
    }
}
impl SharedDb {
    fn sync_query(&self, sql: String, values: Vec<V>) -> Result<Vec<Vec<V>>, E> {
        self.read_pool
            .submit_blocking(self.read_pool.request_deadline(), move |c, _| {
                Ok(ReadOp::raw(sql, values).execute(c))
            })
            .map_err(E::from)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_query_reports_an_authorizer_denial_as_invalid() {
        let db =
            SharedDb::open_in_memory_with_observability(crate::test_util::observability()).unwrap();
        let error = db
            .sync_query("PRAGMA query_only=0".into(), vec![])
            .unwrap_err();
        assert_eq!(error.code().wire(), "STO.INVALID");
    }

    #[test]
    fn open_reports_closed_bridge_and_dropped_ready_as_closed() {
        for accept_one in [false, true] {
            let db = SharedDb::open_in_memory_with_observability(crate::test_util::observability())
                .unwrap();
            crate::transaction::Bridge::install_closed_for_test(&db, accept_one);
            let error = SqliteTx::open(&db).err().expect("closed bridge");
            assert_eq!(error.code(), sc_storage::codes::CLOSED);
            assert_eq!(
                crate::error::diagnostic(&error),
                crate::constants::CODE_CHANNEL_CLOSED
            );
        }
    }
}

#[cfg(test)]
mod sql_trait_identity {
    #[test]
    fn sqlite_exports_the_storage_traits() {
        fn reader<T: super::SqlReader>() {
            fn original<T: sc_storage::sync::SqlReader>() {}
            original::<T>();
        }
        fn writer<T: super::SqlWriter>() {
            fn original<T: sc_storage::sync::SqlWriter>() {}
            original::<T>();
        }
        reader::<super::SqliteTx>();
        writer::<super::SqliteTx>();
    }
}
