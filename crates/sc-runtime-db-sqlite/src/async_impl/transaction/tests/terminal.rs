#![cfg(test)]
use super::*;

#[tokio::test]
async fn submitted_commit_reports_its_true_outcome_after_producer_deadline() {
    let _guard = crate::test_util::HangGuard::new();
    for veto in [false, true] {
        let (_dir, db) = database(true).await;
        let (entry, entered) = oneshot::channel();
        let (release, released) = std::sync::mpsc::channel();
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
        let mut call = Box::pin(db.transaction(&spec, |tx| {
            Box::pin(async {
                tx.write(&scalar(1, Some("terminal"))).await?;
                Ok(42)
            })
        }));
        tokio::select! {
            result = &mut call => panic!("terminal reply preceded commit hook: {result:?}"),
            result = entered => result.unwrap(),
        }
        tokio::time::pause();
        tokio::time::advance(
            crate::SQLITE_WRITER_REPLY_TIMEOUT + std::time::Duration::from_secs(1),
        )
        .await;
        pending(call.as_mut()).await;
        release.send(()).unwrap();
        let result = call.await;
        tokio::time::resume();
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
