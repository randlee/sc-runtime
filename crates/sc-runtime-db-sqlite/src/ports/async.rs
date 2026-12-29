use super::*;
use crate::{SharedDb, transaction::Command};
use crate::{
    error::closed,
    reply::{ReplySlot, Sender},
};
use sc_storage::{Reader, SqlReader, SqlWriter, Transactional, Tx, Writer};
use std::sync::atomic::Ordering;
use tokio::sync::oneshot;

macro_rules! producer {
    (($($owned:ident),*) $body:block) => {{ $(let $owned = $owned.clone();)* Box::pin(async move $body) }};
}
storage_ports!(async; [.await]; [#[async_trait::async_trait]];
    call, finish, submit_async, async_query, async_insert, async_execute;
    R, F; [for<'t> FnMut(&'t mut Self::Tx) -> futures::future::BoxFuture<'t, Result<R, E>> + Send]);
impl SqliteTx {
    async fn open(db: &SharedDb) -> Result<Self, E> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let (reply, _waiting) =
            crate::reply::ReplySlot::channel(crate::reply::Sender::Async(sender));
        let (begin, driver) = Driver::channels(crate::writer::CHANNEL_CAPACITY, reply);
        crate::transaction::Bridge::ingress(db)?
            .send(begin)
            .await
            .map_err(|_| closed())?;
        receiver.await.map_err(|_| closed())???;
        Ok(Self {
            driver,
            pending: false,
        })
    }
}
impl SharedDb {
    async fn async_query(&self, sql: String, values: Vec<V>) -> Result<Vec<Vec<V>>, E> {
        self.read_with_deadline_async(self.read_pool.request_deadline(), move |c| {
            ReadOp::raw(sql, values).execute(c)
        })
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
    async fn open_reports_closed_bridge_and_dropped_ready_as_closed() {
        for accept_one in [false, true] {
            let (_dir, path) = crate::test_rows::file();
            let db = crate::test_rows::open(path).unwrap();
            crate::transaction::Bridge::install_closed_for_test(&db, accept_one);
            let error = SqliteTx::open(&db).await.err().expect("closed bridge");
            assert_eq!(error.code(), sc_storage::codes::CLOSED);
            assert_eq!(
                crate::error::diagnostic(&error),
                crate::constants::CODE_CHANNEL_CLOSED
            );
        }
    }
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

#[cfg(test)]
mod sql_trait_identity {
    #[test]
    fn sqlite_exports_the_storage_traits() {
        fn reader<T: crate::SqlReader>() {
            fn original<T: sc_storage::SqlReader>() {}
            original::<T>();
        }
        fn writer<T: crate::SqlWriter>() {
            fn original<T: sc_storage::SqlWriter>() {}
            original::<T>();
        }
        reader::<super::SqliteTx>();
        writer::<super::SqliteTx>();
    }
}
