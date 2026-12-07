use super::*;
use crate::{SharedDb, transaction::Command};
use crate::{
    reply::{ReplySlot, Sender},
    transaction::closed,
};
use sc_storage::{Reader, Transactional, Tx, Writer};
use std::sync::atomic::Ordering;
use tokio::sync::oneshot;
/// Exclusive owned native transaction handle. Transactional makes at most five attempts.
pub struct SqliteTx {
    driver: Driver,
    pending: bool,
}
#[async_trait::async_trait]
pub trait SqlReader {
    async fn query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E>;
}
#[async_trait::async_trait]
pub trait SqlWriter: SqlReader {
    async fn execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E>;
}
impl SqliteTx {
    async fn insert_encoded<T: StorageRow>(
        &mut self,
        sql: &str,
        values: &[V],
        key: Option<&[V]>,
    ) -> Result<Vec<V>, E> {
        if let Some(key) = key
            && self.get::<T>(key).await?.is_some()
        {
            return Err(duplicate_key());
        }
        inserted::<T>(self.raw_query(sql, values).await?)
    }

    async fn open(db: &SharedDb) -> Result<Self, E> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let (reply, _waiting) =
            crate::reply::ReplySlot::channel(crate::reply::Sender::Async(sender));
        let (begin, driver) = Driver::channels(crate::writer::CHANNEL_CAPACITY, reply);
        crate::transaction::Bridge::ingress(db)?
            .send(begin)
            .await
            .map_err(|_| invalid("bridge closed"))?;
        receiver
            .await
            .map_err(|_| invalid("ready channel closed"))???;
        Ok(Self {
            driver,
            pending: false,
        })
    }
    async fn raw_query(&mut self, sql: &str, params: &[V]) -> Result<Vec<Vec<V>>, E> {
        let op = ReadOp::raw(sql.into(), {
            params.iter().try_for_each(V::validate)?;
            params.to_vec()
        });
        self.pending = true;
        let result = self.driver.call(|reply| Command::Read(op, reply)).await;
        self.pending = false;
        result
    }
    async fn write(&mut self, op: WriteOp) -> Result<u64, E> {
        self.pending = true;
        let result = self.driver.call(|reply| Command::Write(op, reply)).await;
        self.pending = false;
        result
    }
    async fn raw_execute(&mut self, sql: &str, params: &[V]) -> Result<u64, E> {
        params.iter().try_for_each(V::validate)?;
        let values = params.to_vec();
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
        self.insert_encoded::<T>(&sql, &values, nullable_key(row)?.as_deref())
            .await
    }
    async fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), E> {
        let op = WriteOp::write(row)?;
        self.write(op).await.map(|_| ())
    }
    async fn delete<T: StorageRow>(&mut self, key: &[V]) -> Result<bool, E> {
        self.write(WriteOp::delete::<T>(key)?).await.map(|n| n != 0)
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
        let mut attempts = 0;
        loop {
            let mut tx = SqliteTx::open(self).await?;
            let mut result = f(&mut tx).await;
            if result.is_ok() && (tx.pending || tx.driver.aborted()) {
                result = Err(invalid("operation was incomplete or SQLite aborted"));
            }
            let ending = tx.driver.finish(result.is_ok()).await;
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
    async fn async_query(&self, sql: String, values: Vec<V>) -> Result<Vec<Vec<V>>, E> {
        self.read_with_deadline_async(self.read_pool.request_deadline(), move |c| {
            ReadOp::raw(sql, values).execute(c)
        })
        .await
    }
    async fn async_insert<T: StorageRow>(
        &self,
        sql: String,
        values: Vec<V>,
        key: Option<Vec<V>>,
    ) -> Result<Vec<V>, E> {
        statement_result(
            Transactional::transaction(self, move |tx| {
                let (sql, values, key) = (sql.clone(), values.clone(), key.clone());
                Box::pin(async move { tx.insert_encoded::<T>(&sql, &values, key.as_deref()).await })
            })
            .await,
        )
    }
    async fn async_execute(&self, sql: String, values: Vec<V>) -> Result<u64, E> {
        statement_result(
            Transactional::transaction(self, move |tx| {
                let (sql, values) = (sql.clone(), values.clone());
                Box::pin(async move { tx.raw_execute(&sql, &values).await })
            })
            .await,
        )
    }
    async fn async_upsert<T: StorageRow>(&self, row: &T) -> Result<(), E> {
        self.writer
            .submit_async(WriteOp::write(row)?)
            .await
            .map(|_| ())
    }
}
#[async_trait::async_trait]
impl<T: StorageRow> Reader<T> for SharedDb {
    async fn get(&self, key: &[V]) -> Result<Option<T>, E> {
        let suffix = key_sql::<T>(key)?;
        self.async_query(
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
        self.async_query(sql, values)
            .await?
            .into_iter()
            .map(T::decode)
            .collect()
    }
    async fn count(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        count_row(
            self.async_query(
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
        self.async_insert::<T>(sql, values, nullable_key(row)?)
            .await
    }
    async fn upsert(&self, row: &T) -> Result<(), E> {
        self.async_upsert(row).await
    }
    async fn delete(&self, key: &[V]) -> Result<bool, E> {
        self.writer
            .submit_async(WriteOp::delete::<T>(key)?)
            .await
            .map(|n| n != 0)
    }
    async fn delete_where(&self, filter: &Filter) -> Result<u64, E> {
        let (suffix, values) = filter_sql::<T>(filter)?;
        self.async_execute(format!("DELETE FROM {}{suffix}", quote(T::TABLE)), values)
            .await
    }
}

impl Driver {
    pub(crate) async fn call<T>(
        &mut self,
        command: impl FnOnce(ReplySlot<T>) -> Command,
    ) -> Result<T, E> {
        self.call_after_send(command, || {}).await
    }
    async fn call_after_send<T>(
        &mut self,
        command: impl FnOnce(ReplySlot<T>) -> Command,
        after_send: impl FnOnce(),
    ) -> Result<T, E> {
        let (sender, receiver) = oneshot::channel();
        let (reply, waiting) = ReplySlot::channel(Sender::Async(sender));
        self.sender
            .send(command(reply))
            .await
            .map_err(|_| closed())?;
        after_send();
        // A consumed finish closes the native receiver before outer commit replies.
        // An orphaned late-permit send has no acceptance and must still fail closed.
        if self.sender.is_closed() && !waiting.load(Ordering::Acquire) {
            return Err(closed());
        }
        receiver.await.map_err(|_| closed())?
    }
    pub(crate) async fn finish(&mut self, commit: bool) -> Result<crate::transaction::Terminal, E> {
        if commit {
            self.call(Command::Commit)
                .await
                .map(|()| crate::transaction::Terminal::Finished)
        } else {
            self.call(Command::Rollback).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn dropped_producer_rolls_back_before_bridge_reuse() {
        let (_dir, path) = crate::test_rows::file();
        let db = crate::test_rows::open(path).unwrap();
        crate::transaction::Bridge::ingress(&db).unwrap();
        let bridge = db.transaction_bridge.get().unwrap().as_ref().unwrap();
        let finished = bridge.next_completion();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let mut entered = Some(entered);
        let mut producer = Box::pin(Transactional::transaction(&db, |tx| {
            let entered = entered.take().unwrap();
            Box::pin(async move {
                tx.insert(&crate::test_rows::scalar(1, Some("discard")))
                    .await?;
                entered.send(()).unwrap();
                std::future::pending::<Result<(), E>>().await
            })
        }));
        tokio::select! {result=&mut producer=>panic!("held producer completed: {result:?}"), result=ready=>result.unwrap()};
        drop(producer);
        hexide_testing::await_guarded(finished, &"native rollback completion")
            .await
            .unwrap();
        let rows = Reader::<crate::test_rows::Scalar>::select(&db, &Query::new(Filter::all()))
            .await
            .unwrap();
        assert!(rows.is_empty());
        let next = crate::test_rows::scalar(2, None);
        Writer::<crate::test_rows::Scalar>::upsert(&db, &next)
            .await
            .unwrap();
        assert_eq!(
            Reader::<crate::test_rows::Scalar>::get(&db, &[V::Integer(2)])
                .await
                .unwrap(),
            Some(next)
        );
    }
}

#[cfg(test)]
mod contention_test {
    use super::*;
    use std::future::Future;
    use std::task::Poll;
    #[tokio::test]
    async fn transaction_waits_for_actual_native_contention_then_completes() {
        let (_dir, path) = crate::test_rows::file();
        let db = crate::test_rows::open(path).unwrap();
        let queue = db.writer_queue.clone();
        let (held, ready) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            queue.with_connection(|_| {
                held.send(()).unwrap();
                hexide_testing::recv_guarded(&released, &"held native writer");
            })
        });
        hexide_testing::recv_guarded(&ready, &"native lock held");
        let (contended, witness) = std::sync::mpsc::channel();
        db.writer_queue.signal_next_contention(contended);
        let mut producer = Box::pin(Transactional::transaction(&db, |tx| {
            Box::pin(async move {
                tx.insert(&crate::test_rows::scalar(1, None)).await?;
                Ok(())
            })
        }));
        std::future::poll_fn(|cx| {
            assert!(producer.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        hexide_testing::recv_guarded(&witness, &"native writer contention");
        release.send(()).unwrap();
        holder.join().unwrap();
        hexide_testing::await_guarded(producer, &"admitted transaction completion")
            .await
            .unwrap();
        assert!(
            Reader::<crate::test_rows::Scalar>::get(&db, &[V::Integer(1)])
                .await
                .unwrap()
                .is_some()
        );
    }
}
