use super::*;
use crate::{SharedDb, transaction::Command};
use h_storage::{Reader, Transactional, Tx, Writer};
pub trait SqlReader {
    fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E>;
}
pub trait SqlWriter: SqlReader {
    fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E>;
}
impl SqliteTx {
    fn open(db: &SharedDb) -> Result<Self, E> {
        Ok(Self {
            driver: Driver::open_blocking(db).map_err(error)?,
            pending: false,
        })
    }
    fn raw_query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E> {
        let op = ReadOp::raw(sql.into(), legacy(params)?);
        self.pending = true;
        let result = self.driver.call_blocking(|reply| Command::Read(op, reply));
        self.pending = false;
        output(result.map_err(error)?)
    }
    fn write(&mut self, op: WriteOp) -> Result<u64, E> {
        self.pending = true;
        let result = self.driver.call_blocking(|reply| Command::Write(op, reply));
        self.pending = false;
        result.map_err(error)
    }
    fn raw_execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
        let values = legacy(params)?
            .iter()
            .map(|v| {
                Ok(match v {
                    sc_storage::StorageValue::Null => crate::SqlValue::Null,
                    sc_storage::StorageValue::Integer(v) => crate::SqlValue::Integer(*v),
                    sc_storage::StorageValue::Real(v) => crate::SqlValue::Real(*v),
                    sc_storage::StorageValue::Text(v) => crate::SqlValue::Text(v.clone()),
                    sc_storage::StorageValue::Blob(v) => crate::SqlValue::Blob(v.clone()),
                    _ => return Err(invalid("unknown value")),
                })
            })
            .collect::<Result<Vec<_>, E>>()?;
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
        inserted::<T>(self.raw_query(&sql, &values)?)
    }
    fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), E> {
        let values = legacy(&encoded(row)?)?;
        self.write(WriteOp::from_description(description::<T>(), values, false))
            .map(|_| ())
    }
    fn delete<T: StorageRow>(&mut self, key: &[V]) -> Result<bool, E> {
        let suffix = key_sql::<T>(key)?;
        self.raw_execute(&format!("DELETE FROM {}{suffix}", quote(T::TABLE)), key)
            .map(|n| n != 0)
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
        for attempt in 0..ATTEMPTS {
            let mut tx = SqliteTx::open(self)?;
            let mut result = f(&mut tx);
            if result.is_ok() && (tx.pending || tx.driver.aborted()) {
                result = Err(invalid("operation was incomplete or SQLite aborted"));
            }
            let ending = tx.driver.finish_blocking(result.is_ok());
            let result = terminal(result, ending);
            match result {
                Err(e) if e.kind() == K::Conflict && attempt + 1 < ATTEMPTS => continue,
                Err(e) if e.kind() == K::Conflict => return Err(exhausted(e)),
                result => return result,
            }
        }
        unreachable!("finite attempt loop always returns")
    }
}
impl SharedDb {
    fn h_query(&self, sql: String, values: Vec<V>) -> Result<Vec<Vec<V>>, E> {
        Transactional::transaction(self, |tx| tx.raw_query(&sql, &values))
    }
    fn h_insert<T: StorageRow>(&self, sql: String, values: Vec<V>) -> Result<Vec<V>, E> {
        Transactional::transaction(self, |tx| inserted::<T>(tx.raw_query(&sql, &values)?))
    }
    fn h_execute(&self, sql: String, values: Vec<V>) -> Result<u64, E> {
        Transactional::transaction(self, |tx| tx.raw_execute(&sql, &values))
    }
    fn h_upsert<T: StorageRow>(&self, row: &T) -> Result<(), E> {
        let values = legacy(&encoded(row)?)?;
        Transactional::transaction(self, |tx| {
            tx.write(WriteOp::from_description(
                description::<T>(),
                values.clone(),
                false,
            ))
            .map(|_| ())
        })
    }
}
impl<T: StorageRow> Reader<T> for SharedDb {
    fn get(&self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        self.h_query(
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
        self.h_query(sql, values)?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    fn count(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(self.h_query(
            format!("SELECT COUNT(*) FROM {}{suffix}", quote(T::TABLE)),
            values,
        )?)
    }
}
impl<T: StorageRow> Writer<T> for SharedDb {
    fn insert(&self, row: &T) -> Result<Vec<V>, E> {
        let (sql, values) = insert_sql(row)?;
        self.h_insert::<T>(sql, values)
    }
    fn upsert(&self, row: &T) -> Result<(), E> {
        self.h_upsert(row)
    }
    fn delete(&self, key: &[V]) -> Result<bool, E> {
        let suffix = key_sql::<T>(key)?;
        self.h_execute(
            format!("DELETE FROM {}{suffix}", quote(T::TABLE)),
            key.to_vec(),
        )
        .map(|n| n != 0)
    }
    fn delete_where(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.h_execute(format!("DELETE FROM {}{suffix}", quote(T::TABLE)), values)
    }
}
