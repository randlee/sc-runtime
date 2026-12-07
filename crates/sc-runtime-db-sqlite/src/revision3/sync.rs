use super::*;
use crate::{SharedDb, transaction::Command};
use sc_storage::sync::{Reader, Transactional, Tx, Writer};
/// Exclusive owned native transaction handle. Transactional makes at most five attempts.
pub struct SqliteTx {
    driver: Driver,
    pending: bool,
}
pub trait SqlReader {
    fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E>;
}
pub trait SqlWriter: SqlReader {
    fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E>;
}
impl SqliteTx {
    fn insert_encoded<T: StorageRow>(
        &mut self,
        sql: &str,
        values: &[V],
        key: Option<&[V]>,
    ) -> Result<Vec<V>, E> {
        if let Some(key) = key
            && self.get::<T>(key)?.is_some()
        {
            return Err(duplicate_key());
        }
        inserted::<T>(self.raw_query(sql, values)?)
    }

    fn open(db: &SharedDb) -> Result<Self, E> {
        Ok(Self {
            driver: Driver::open_blocking(db)?,
            pending: false,
        })
    }
    fn raw_query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E> {
        let op = ReadOp::raw(sql.into(), {
            params.iter().try_for_each(V::validate)?;
            params.to_vec()
        });
        self.pending = true;
        let result = self.driver.call_blocking(|reply| Command::Read(op, reply));
        self.pending = false;
        result
    }
    fn write(&mut self, op: WriteOp) -> Result<u64, E> {
        self.pending = true;
        let result = self.driver.call_blocking(|reply| Command::Write(op, reply));
        self.pending = false;
        result
    }
    fn raw_execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
        params.iter().try_for_each(V::validate)?;
        let values = params.to_vec();
        self.write(WriteOp::UserRaw {
            sql: sql.into(),
            params: values,
        })
    }
}
impl SqlReader for SqliteTx {
    fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E> {
        self.raw_query(sql, params)
    }
}
impl SqlWriter for SqliteTx {
    fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
        self.raw_execute(sql, params)
    }
}
impl Tx for SqliteTx {
    fn get<T: StorageRow>(&mut self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        let rows = self.raw_query(
            &format!(
                "SELECT {} FROM {}{suffix}",
                names(T::COLUMNS),
                quote(T::TABLE)
            ),
            key,
        )?;
        rows.into_iter().next().map(T::decode).transpose()
    }
    fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, E> {
        let (sql, values) = select_sql::<T>(query)?;
        self.raw_query(&sql, &values)?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(self.raw_query(
            &format!("SELECT COUNT(*) FROM {}{suffix}", quote(T::TABLE)),
            &values,
        )?)
    }
    fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<V>, E> {
        let (sql, values) = insert_sql(row)?;
        self.insert_encoded::<T>(&sql, &values, nullable_key(row)?.as_deref())
    }
    fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), E> {
        let op = WriteOp::write(row)?;
        self.write(op).map(|_| ())
    }
    fn delete<T: StorageRow>(&mut self, key: &[V]) -> Result<bool, E> {
        self.write(WriteOp::delete::<T>(key)?).map(|n| n != 0)
    }
    fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.raw_execute(&format!("DELETE FROM {}{suffix}", quote(T::TABLE)), &values)
    }
}
impl Transactional for SharedDb {
    type Tx = SqliteTx;
    fn transaction<R: Send, F>(&self, mut f: F) -> Result<R, E>
    where
        F: FnMut(&mut Self::Tx) -> Result<R, E> + Send,
    {
        let mut attempts = 0;
        loop {
            let mut tx = SqliteTx::open(self)?;
            let mut result = f(&mut tx);
            if result.is_ok() && (tx.pending || tx.driver.aborted()) {
                result = Err(invalid("operation was incomplete or SQLite aborted"));
            }
            let ending = tx.driver.finish_blocking(result.is_ok());
            let result = crate::transaction::finish_result(result, ending);
            match result {
                Err(e) if crate::transaction::retry(&e, &mut attempts) => continue,
                Err(e) if e.kind() == K::Conflict => return Err(exhausted(e)),
                result => return result,
            }
        }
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
    fn sync_insert<T: StorageRow>(
        &self,
        sql: String,
        values: Vec<V>,
        key: Option<Vec<V>>,
    ) -> Result<Vec<V>, E> {
        statement_result(Transactional::transaction(self, |tx| {
            tx.insert_encoded::<T>(&sql, &values, key.as_deref())
        }))
    }
    fn sync_execute(&self, sql: String, values: Vec<V>) -> Result<u64, E> {
        statement_result(Transactional::transaction(self, |tx| {
            tx.raw_execute(&sql, &values)
        }))
    }
    fn sync_upsert<T: StorageRow>(&self, row: &T) -> Result<(), E> {
        self.writer.submit(WriteOp::write(row)?).map(|_| ())
    }
}
impl<T: StorageRow> Reader<T> for SharedDb {
    fn get(&self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        self.sync_query(
            format!(
                "SELECT {} FROM {}{suffix}",
                names(T::COLUMNS),
                quote(T::TABLE)
            ),
            key.to_vec(),
        )?
        .into_iter()
        .next()
        .map(T::decode)
        .transpose()
    }
    fn select(&self, query: &Query) -> Result<Vec<T>, E> {
        let (sql, values) = select_sql::<T>(query)?;
        self.sync_query(sql, values)?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    fn count(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(self.sync_query(
            format!("SELECT COUNT(*) FROM {}{suffix}", quote(T::TABLE)),
            values,
        )?)
    }
}
impl<T: StorageRow> Writer<T> for SharedDb {
    fn insert(&self, row: &T) -> Result<Vec<V>, E> {
        let (sql, values) = insert_sql(row)?;
        self.sync_insert::<T>(sql, values, nullable_key(row)?)
    }
    fn upsert(&self, row: &T) -> Result<(), E> {
        self.sync_upsert(row)
    }
    fn delete(&self, key: &[V]) -> Result<bool, E> {
        self.writer
            .submit(WriteOp::delete::<T>(key)?)
            .map(|n| n != 0)
    }
    fn delete_where(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.sync_execute(format!("DELETE FROM {}{suffix}", quote(T::TABLE)), values)
    }
}
