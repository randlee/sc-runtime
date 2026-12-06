use super::*;
use crate::{SharedDb, transaction::Command};
use h_storage::{Reader, Transactional, Tx, Writer};
#[async_trait::async_trait]
pub trait SqlReader {
    async fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E>;
}
#[async_trait::async_trait]
pub trait SqlWriter: SqlReader {
    async fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E>;
}
impl SqliteTx {
    async fn open(db: &SharedDb) -> Result<Self, E> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let (reply, _waiting) =
            crate::reply::ReplySlot::channel(crate::reply::Sender::Async(sender));
        let (begin, driver) = Driver::channels(crate::writer::CHANNEL_CAPACITY, reply);
        crate::transaction::Bridge::ingress(db)
            .map_err(error)?
            .send(begin)
            .await
            .map_err(|_| invalid("bridge closed"))?;
        receiver
            .await
            .map_err(|_| invalid("ready channel closed"))?
            .map_err(error)?
            .map_err(error)?;
        Ok(Self {
            driver,
            pending: false,
        })
    }
    async fn raw_query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E> {
        let op = ReadOp::raw(sql.into(), legacy(params)?);
        self.pending = true;
        let result = self.driver.call(|reply| Command::Read(op, reply)).await;
        self.pending = false;
        output(result.map_err(error)?)
    }
    async fn write(&mut self, op: WriteOp) -> Result<u64, E> {
        self.pending = true;
        let result = self.driver.call(|reply| Command::Write(op, reply)).await;
        self.pending = false;
        result.map_err(error)
    }
    async fn raw_execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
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
        .await
    }
}
#[async_trait::async_trait]
impl SqlReader for SqliteTx {
    async fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E> {
        self.raw_query(sql, params).await
    }
}
#[async_trait::async_trait]
impl SqlWriter for SqliteTx {
    async fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
        self.raw_execute(sql, params).await
    }
}
#[async_trait::async_trait]
impl Tx for SqliteTx {
    async fn get<T: StorageRow>(&mut self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        let rows = self
            .raw_query(
                &format!(
                    "SELECT {} FROM {}{suffix}",
                    names(T::COLUMNS),
                    quote(T::TABLE)
                ),
                key,
            )
            .await?;
        rows.into_iter().next().map(T::decode).transpose()
    }
    async fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, E> {
        let (sql, values) = select_sql::<T>(query)?;
        self.raw_query(&sql, &values)
            .await?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    async fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(
            self.raw_query(
                &format!("SELECT COUNT(*) FROM {}{suffix}", quote(T::TABLE)),
                &values,
            )
            .await?,
        )
    }
    async fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<V>, E> {
        let (sql, values) = insert_sql(row)?;
        inserted::<T>(self.raw_query(&sql, &values).await?)
    }
    async fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), E> {
        let values = legacy(&encoded(row)?)?;
        self.write(WriteOp::from_description(description::<T>(), values, false))
            .await
            .map(|_| ())
    }
    async fn delete<T: StorageRow>(&mut self, key: &[V]) -> Result<bool, E> {
        let suffix = key_sql::<T>(key)?;
        self.raw_execute(&format!("DELETE FROM {}{suffix}", quote(T::TABLE)), key)
            .await
            .map(|n| n != 0)
    }
    async fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.raw_execute(&format!("DELETE FROM {}{suffix}", quote(T::TABLE)), &values)
            .await
    }
}
#[async_trait::async_trait]
impl Transactional for SharedDb {
    type Tx = SqliteTx;
    async fn transaction<R: Send, F>(&self, mut f: F) -> Result<R, E>
    where
        F: for<'t> FnMut(&'t mut Self::Tx) -> futures::future::BoxFuture<'t, Result<R, E>> + Send,
    {
        for attempt in 0..ATTEMPTS {
            let mut tx = SqliteTx::open(self).await?;
            let mut result = f(&mut tx).await;
            if result.is_ok() && (tx.pending || tx.driver.aborted()) {
                result = Err(invalid("operation was incomplete or SQLite aborted"));
            }
            let ending = tx.driver.finish(result.is_ok()).await;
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
    async fn h_query(&self, sql: String, values: Vec<V>) -> Result<Vec<Vec<V>>, E> {
        Transactional::transaction(self, move |tx| {
            let (sql, values) = (sql.clone(), values.clone());
            Box::pin(async move { tx.raw_query(&sql, &values).await })
        })
        .await
    }
    async fn h_insert<T: StorageRow>(&self, sql: String, values: Vec<V>) -> Result<Vec<V>, E> {
        Transactional::transaction(self, move |tx| {
            let (sql, values) = (sql.clone(), values.clone());
            Box::pin(async move { inserted::<T>(tx.raw_query(&sql, &values).await?) })
        })
        .await
    }
    async fn h_execute(&self, sql: String, values: Vec<V>) -> Result<u64, E> {
        Transactional::transaction(self, move |tx| {
            let (sql, values) = (sql.clone(), values.clone());
            Box::pin(async move { tx.raw_execute(&sql, &values).await })
        })
        .await
    }
    async fn h_upsert<T: StorageRow>(&self, row: &T) -> Result<(), E> {
        let values = legacy(&encoded(row)?)?;
        Transactional::transaction(self, move |tx| {
            let values = values.clone();
            Box::pin(async move {
                tx.write(WriteOp::from_description(description::<T>(), values, false))
                    .await
                    .map(|_| ())
            })
        })
        .await
    }
}
#[async_trait::async_trait]
impl<T: StorageRow> Reader<T> for SharedDb {
    async fn get(&self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        self.h_query(
            format!(
                "SELECT {} FROM {}{suffix}",
                names(T::COLUMNS),
                quote(T::TABLE)
            ),
            key.to_vec(),
        )
        .await?
        .into_iter()
        .next()
        .map(T::decode)
        .transpose()
    }
    async fn select(&self, query: &Query) -> Result<Vec<T>, E> {
        let (sql, values) = select_sql::<T>(query)?;
        self.h_query(sql, values)
            .await?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    async fn count(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(
            self.h_query(
                format!("SELECT COUNT(*) FROM {}{suffix}", quote(T::TABLE)),
                values,
            )
            .await?,
        )
    }
}
#[async_trait::async_trait]
impl<T: StorageRow> Writer<T> for SharedDb {
    async fn insert(&self, row: &T) -> Result<Vec<V>, E> {
        let (sql, values) = insert_sql(row)?;
        self.h_insert::<T>(sql, values).await
    }
    async fn upsert(&self, row: &T) -> Result<(), E> {
        self.h_upsert(row).await
    }
    async fn delete(&self, key: &[V]) -> Result<bool, E> {
        let suffix = key_sql::<T>(key)?;
        self.h_execute(
            format!("DELETE FROM {}{suffix}", quote(T::TABLE)),
            key.to_vec(),
        )
        .await
        .map(|n| n != 0)
    }
    async fn delete_where(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.h_execute(format!("DELETE FROM {}{suffix}", quote(T::TABLE)), values)
            .await
    }
}
