#![cfg(test)]
use super::*;

#[tokio::test]
async fn engine_rollback_refuses_later_writes_and_keeps_the_writer_usable() {
    bounded(async {
        let (_directory, db) = database(false, options()).await;
        super::super::super::submit::write(&db.core.writer, WriteOp::Raw {
            sql: "CREATE TRIGGER abort_write BEFORE INSERT ON \"scalar\"\" rows\" WHEN NEW.id = -1 BEGIN SELECT RAISE(ROLLBACK, 'engine abort'); END".into(), params: vec![],
        }).await.unwrap();
        let error = db.transaction(&TransactionSpec::new("engine rollback", Mode::ReadWrite), |tx| Box::pin(async move {
            tx.write(&scalar(1, None)).await?;
            let first = tx.write(&scalar(-1, None)).await.unwrap_err();
            assert_eq!(first.kind(), StorageErrorKind::Constraint);
            let later = tx.write(&scalar(2, None)).await.unwrap_err();
            assert_eq!(later.to_string(), first.to_string());
            Ok(())
        })).await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Constraint);
        assert!(Storage::<Scalar>::read_all(&db).await.unwrap().is_empty());
        db.write(&scalar(3, None)).await.unwrap();
        assert_eq!(Storage::<Scalar>::read_all(&db).await.unwrap(), [scalar(3, None)]);
    }).await;
}

#[tokio::test]
async fn native_actor_refuses_a_write_after_rollback_without_a_handle_check() {
    bounded(async {
        let (_directory, db) = database(false, options()).await;
        super::super::super::submit::write(&db.core.writer, WriteOp::Raw {
            sql: "CREATE TRIGGER abort_write BEFORE INSERT ON \"scalar\"\" rows\" WHEN NEW.id = -1 BEGIN SELECT RAISE(ROLLBACK, 'engine abort'); END".into(), params: vec![],
        }).await.unwrap();
        let (begin, ready, _waiting, mut driver) = begin(2);
        submit_begin(&db.core, begin, std::future::pending()).await.unwrap();
        ready.await.unwrap().unwrap().unwrap();
        let first = driver.call(|reply| Command::Write(WriteOp::write(&scalar(-1, None)).unwrap(), reply)).await.unwrap_err();
        let later = driver.call(|reply| Command::Write(WriteOp::write(&scalar(2, None)).unwrap(), reply)).await.unwrap_err();
        assert_eq!(later.to_string(), first.to_string());
        assert!(driver.finish(true).await.is_err());
        assert!(Storage::<Scalar>::read_all(&db).await.unwrap().is_empty());
    }).await;
}
