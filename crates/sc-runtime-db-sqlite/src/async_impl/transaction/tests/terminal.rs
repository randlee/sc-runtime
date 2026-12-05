#![cfg(test)]
use super::*;

#[tokio::test]
async fn submitted_commit_reports_its_true_outcome_after_producer_deadline() {
    let _guard = crate::test_util::HangGuard::new();
    struct ReleaseOnDrop(Option<std::sync::mpsc::Sender<()>>);
    impl ReleaseOnDrop {
        fn open(mut self) {
            self.0.take().unwrap().send(()).unwrap();
        }
    }
    impl Drop for ReleaseOnDrop {
        fn drop(&mut self) {
            if let Some(release) = self.0.take() {
                let _ = release.send(());
            }
        }
    }
    for veto in [false, true] {
        let (_dir, db) = database(true).await;
        let (entry, entered) = oneshot::channel();
        let (release, released) = std::sync::mpsc::channel();
        let release = ReleaseOnDrop(Some(release));
        let mut entry = Some(entry);
        db.writer_queue.with_connection(|connection| {
            connection
                .commit_hook(Some(move || {
                    entry.take().unwrap().send(()).unwrap();
                    released.recv_timeout(crate::test_util::HANG_GUARD).unwrap();
                    veto
                }))
                .unwrap()
        });
        let spec = TransactionSpec::new("terminal outcome", Mode::ReadWrite);
        let (expire, expiry) = oneshot::channel();
        let mut call = Box::pin(writer_transaction(
            &db,
            &spec,
            |tx| {
                Box::pin(async {
                    tx.write(&scalar(1, Some("terminal"))).await?;
                    Ok(42)
                })
            },
            std::future::pending(),
            || async {
                let _ = expiry.await;
            },
        ));
        tokio::select! {
            result = &mut call => panic!("terminal reply preceded commit hook: {result:?}"),
            result = entered => result.unwrap(),
        }
        // The producer phase is over and native COMMIT is held. Drive the
        // same expiry input without pausing over the real commit hook.
        let _ = expire.send(());
        pending(call.as_mut()).await;
        release.open();
        let result = call.await;
        db.writer_queue
            .with_connection(|connection| connection.commit_hook(None::<fn() -> bool>))
            .unwrap();
        if veto {
            assert_eq!(result.unwrap_err().code(), crate::constants::CODE_COMMIT);
            assert!(Storage::<Scalar>::read_all(&db).await.unwrap().is_empty());
        } else {
            assert_eq!(result.unwrap(), 42);
            assert_eq!(
                Storage::<Scalar>::read_all(&db).await.unwrap(),
                [scalar(1, Some("terminal"))]
            );
        }
    }
}

#[tokio::test]
async fn native_bridge_panic_closes_caller_and_rolls_back_before_reuse() {
    bounded(async {
        let (_dir, db) = database(true).await;
        let (begin, ready, _, mut driver) = begin(1);
        Bridge::ingress(&db).unwrap().send(begin).await.unwrap();
        ready.await.unwrap().unwrap().unwrap();
        driver
            .call(|reply| {
                Command::Write(WriteOp::write(&scalar(1, Some("rollback"))).unwrap(), reply)
            })
            .await
            .unwrap();
        let error = driver
            .call(|reply| Command::Write(WriteOp::Panic, reply))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Closed);
        drop(driver);
        db.transaction(
            &TransactionSpec::new("after panic", Mode::ReadWrite),
            |tx| {
                Box::pin(async {
                    assert!(
                        tx.read::<Scalar>(&[StorageValue::Integer(1)])
                            .await?
                            .is_none()
                    );
                    tx.write(&scalar(2, Some("usable"))).await
                })
            },
        )
        .await
        .unwrap();
    })
    .await;
}
