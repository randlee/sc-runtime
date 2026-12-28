use super::*;
use sc_runtime_db_sqlite::{SqlReader, SqlWriter};
use sc_storage::{Dir, Filter, Query, Reader, Transactional, Tx, Writer};
async fn reader<T: StorageRow, R: Reader<T>>(r: &R, key: &[V], expected: u64) {
    assert!(r.get(key).await.unwrap().is_some());
    assert_eq!(r.count(&Filter::all()).await.unwrap(), expected);
    assert_eq!(
        r.select(&Query::new(Filter::all())).await.unwrap().len() as u64,
        expected
    );
}
struct ReadOnly(SharedDb);
#[async_trait::async_trait]
impl Reader<Item> for ReadOnly {
    async fn get(&self, key: &[V]) -> Result<Option<Item>, E> {
        <SharedDb as Reader<Item>>::get(&self.0, key).await
    }
    async fn select(&self, q: &Query) -> Result<Vec<Item>, E> {
        <SharedDb as Reader<Item>>::select(&self.0, q).await
    }
    async fn count(&self, f: &Filter) -> Result<u64, E> {
        <SharedDb as Reader<Item>>::count(&self.0, f).await
    }
}
#[tokio::test]
async fn reader_writer_generated_keys_filters_and_paging() {
    let (_directory, db) = database();
    let mut keys = Vec::new();
    for row in [
        item("alpha", Some(10)),
        item("beta", Some(20)),
        item("alphabet", None),
        item("gamma", Some(20)),
    ] {
        let key = Writer::<Item>::insert(&db, &row).await.unwrap();
        assert!(matches!(key.as_slice(),[V::Integer(n)] if *n>0));
        keys.push(key);
    }
    reader::<Item, _>(&db, &keys[0], 4).await;
    reader::<Item, _>(&ReadOnly(db.clone()), &keys[0], 4).await;
    let predicates = vec![
        (Filter::all().eq("name", V::Text("alpha".into())), 1),
        (Filter::all().ne("name", V::Text("alpha".into())), 3),
        (Filter::all().lt("score", V::Integer(20)), 1),
        (Filter::all().le("score", V::Integer(20)), 3),
        (Filter::all().gt("score", V::Integer(10)), 2),
        (Filter::all().ge("score", V::Integer(20)), 2),
        (
            Filter::all().r#in("id", vec![keys[0][0].clone(), keys[2][0].clone()]),
            2,
        ),
        (Filter::all().r#in("id", vec![]), 0),
        (Filter::all().like("name", V::Text("alpha%".into())), 2),
        (Filter::all().is_null("score"), 1),
        (Filter::all().is_not_null("score"), 3),
        (
            Filter::all()
                .like("name", V::Text("alpha%".into()))
                .is_not_null("score"),
            1,
        ),
    ];
    for (filter, expected) in predicates {
        assert_eq!(Reader::<Item>::count(&db, &filter).await.unwrap(), expected);
        assert_eq!(
            Reader::<Item>::select(&db, &Query::new(filter).order("id", Dir::Asc))
                .await
                .unwrap()
                .len() as u64,
            expected
        );
    }
    let page = Reader::<Item>::select(
        &db,
        &Query::new(Filter::all())
            .order("score", Dir::Desc)
            .order("name", Dir::Asc)
            .limit(2)
            .offset(1),
    )
    .await
    .unwrap();
    assert_eq!(
        page.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        vec!["gamma", "alpha"]
    );
    let V::Integer(id) = keys[0][0] else {
        panic!("integer key")
    };
    Writer::<Item>::upsert(
        &db,
        &Item {
            id,
            name: "updated".into(),
            score: Some(11),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        Reader::<Item>::get(&db, &keys[0])
            .await
            .unwrap()
            .unwrap()
            .name,
        "updated"
    );
    assert_eq!(
        Writer::<Item>::delete_where(&db, &Filter::all().eq("score", V::Integer(20)))
            .await
            .unwrap(),
        2
    );
    assert!(Writer::<Item>::delete(&db, &keys[0]).await.unwrap());
    assert!(!Writer::<Item>::delete(&db, &keys[0]).await.unwrap());
    let pair = Pair {
        a: "key".into(),
        b: 8,
        body: "body".into(),
    };
    let key = Writer::<Pair>::insert(&db, &pair).await.unwrap();
    assert_eq!(key, vec![V::Integer(8), V::Text("key".into())]);
    assert_eq!(Reader::<Pair>::get(&db, &key).await.unwrap(), Some(pair));
    let error = Writer::<Pair>::insert(
        &db,
        &Pair {
            a: "key".into(),
            b: 8,
            body: "duplicate".into(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(error.code(), sc_storage::codes::CONSTRAINT);
    assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
    assert!(Reader::<Item>::get(&db, &[]).await.is_err());
    assert!(
        Reader::<Item>::count(&db, &Filter::all().eq("missing", V::Integer(1)))
            .await
            .is_err()
    );
    assert!(
        Reader::<Item>::count(&db, &Filter::all().eq("score", V::Real(f64::NAN)))
            .await
            .is_err()
    );
}
#[tokio::test]
async fn typed_and_parameterized_raw_share_commit_and_rollback() {
    let (_directory, db) = database();
    Writer::<Item>::insert(&db, &item("seed", None))
        .await
        .unwrap();
    assert!(
        Transactional::transaction(&db, |tx| Box::pin(async move {
            Tx::insert(tx, &item("temporary-a", Some(1))).await?;
            Tx::insert(tx, &item("temporary-b", Some(2))).await?;
            SqlWriter::execute(
                tx,
                "DELETE FROM items WHERE name=?",
                &[V::Text("seed".into())],
            )
            .await?;
            Err::<(), E>(sc_storage::codes::other("rollback requested"))
        }))
        .await
        .is_err()
    );
    assert_eq!(Reader::<Item>::count(&db, &Filter::all()).await.unwrap(), 1);
    assert_eq!(
        Reader::<Item>::select(&db, &Query::new(Filter::all()))
            .await
            .unwrap()[0]
            .name,
        "seed"
    );
    Transactional::transaction(&db, |tx| Box::pin(async move { let key=Tx::insert(tx,&item("committed",Some(3))).await?;
        SqlWriter::execute(tx,"INSERT INTO aux(item_id,detail)VALUES(?,?)",&[key[0].clone(),V::Text("'; DROP TABLE items; --".into())]).await?;
        let rows=SqlReader::query(tx,"SELECT items.name,aux.detail FROM items JOIN aux ON items.id=aux.item_id WHERE aux.detail=?",&[V::Text("'; DROP TABLE items; --".into())]).await?;
        assert_eq!(rows,vec![vec![V::Text("committed".into()),V::Text("'; DROP TABLE items; --".into())]]);
        assert_eq!(Tx::count::<Item>(tx,&Filter::all()).await?,2);
        let rows=Tx::select::<Item>(tx,&Query::new(Filter::all()).order("name",Dir::Asc)).await?; assert_eq!(rows.len(),2);
        let found=Tx::get::<Item>(tx,&key).await?.unwrap(); assert_eq!(found.name,"committed");
        Tx::upsert(tx,&found).await?; Ok(()) })).await.unwrap();
    Transactional::transaction(&db, |tx| {
        Box::pin(async move {
            let rows = Tx::select::<Item>(tx, &Query::new(Filter::all())).await?;
            assert!(Tx::delete::<Item>(tx, &[V::Integer(rows[0].id)]).await?);
            assert_eq!(Tx::delete_where::<Item>(tx, &Filter::all()).await?, 1);
            Ok(())
        })
    })
    .await
    .unwrap();
    assert_eq!(Reader::<Item>::count(&db, &Filter::all()).await.unwrap(), 0);
}
#[tokio::test]
async fn raw_cannot_escape_adapter_transaction_and_commit_errors_are_truthful() {
    let (_directory, db) = database();
    for sql in [
        "COMMIT",
        "/* prefix bypass */ COMMIT",
        "ROLLBACK",
        "SAVEPOINT escape",
        "RELEASE SAVEPOINT escape",
    ] {
        assert!(
            Transactional::transaction(&db, |tx| Box::pin(async move {
                Tx::insert(tx, &item("must-rollback", None)).await?;
                assert!(SqlWriter::execute(tx, sql, &[]).await.is_err());
                assert!(
                    SqlReader::query(tx, "/* parser sees this */ COMMIT", &[])
                        .await
                        .is_err()
                );
                Err::<(), E>(sc_storage::codes::other("rollback after refused control"))
            }))
            .await
            .is_err()
        );
        assert_eq!(Reader::<Item>::count(&db, &Filter::all()).await.unwrap(), 0);
    }
    let error = Transactional::transaction(&db, |tx| {
        Box::pin(async move {
            Tx::insert(tx, &item("fk-must-rollback", None)).await?;
            SqlWriter::execute(tx, "INSERT INTO fk(parent)VALUES(?)", &[V::Integer(99999)]).await?;
            Ok(())
        })
    })
    .await
    .unwrap_err();
    assert_eq!(error.code(), sc_storage::codes::CONSTRAINT);
    assert_eq!(Reader::<Item>::count(&db, &Filter::all()).await.unwrap(), 0);
    Writer::<Item>::insert(&db, &item("usable", None))
        .await
        .unwrap();
}
// REQ-STO-0109 through REQ-STO-0113. Replay follows confirmed rollback.
#[tokio::test]
async fn conflict_replays_closure_after_actual_rollback_with_finite_limit() {
    let (_directory, db) = database();
    let mut attempts = 0;
    let key = Transactional::transaction(&db, |tx| {
        attempts += 1;
        let attempt = attempts;
        Box::pin(async move {
            let key = Tx::insert(tx, &item(&format!("attempt-{attempt}"), None)).await?;
            if attempt == 1 {
                Err(sc_storage::codes::write_conflict("observed write conflict"))
            } else {
                Ok(key)
            }
        })
    })
    .await
    .unwrap();
    assert_eq!(attempts, 2);
    assert_eq!(
        Reader::<Item>::get(&db, &key).await.unwrap().unwrap().name,
        "attempt-2"
    );
    assert_eq!(Reader::<Item>::count(&db, &Filter::all()).await.unwrap(), 1);
    let mut exhausted_calls = 0;
    let error = Transactional::transaction(&db, |tx| {
        exhausted_calls += 1;
        Box::pin(async move {
            Tx::insert(tx, &item("never-committed", None)).await?;
            Err::<(), E>(
                sc_storage::codes::write_conflict("always conflict")
                    .with_field("adapter_code", "TEST.CONFLICT")
                    .with_hint("retry"),
            )
        })
    })
    .await
    .unwrap_err();
    assert_eq!(exhausted_calls, 5);
    assert_eq!(error.code(), sc_storage::codes::WRITE_CONFLICT);
    assert!(sc_storage::StorageError::of(&error).unwrap().retryable());
    assert_eq!(Reader::<Item>::count(&db, &Filter::all()).await.unwrap(), 1);
}
#[tokio::test]
async fn invalid_generated_key_shape_rolls_back_before_reporting_failure() {
    let (_directory, db) = database();
    db.apply_schema(
        "CREATE TABLE text_keys(id TEXT PRIMARY KEY DEFAULT 'not-an-integer',body TEXT)",
    )
    .unwrap();
    assert!(
        Writer::<BadGenerated>::insert(&db, &BadGenerated)
            .await
            .is_err()
    );
    assert_eq!(
        Reader::<BadGenerated>::count(&db, &Filter::all())
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn sql_reader_refuses_writes_with_returning_and_transaction_remains_usable() {
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db) = database();
    Transactional::transaction(&db, |tx| {
        Box::pin(async move {
            SqlWriter::execute(tx, "INSERT INTO items(id,name) VALUES (1,'retained')", &[]).await?;
            for sql in [
                "DELETE FROM items RETURNING id",
                "UPDATE items SET name='changed' RETURNING id",
                "INSERT INTO items(id,name) VALUES(2,'injected') RETURNING id",
            ] {
                let error = SqlReader::query(tx, sql, &[]).await.unwrap_err();
                assert_eq!(error.code(), sc_storage::codes::INVALID);
                assert_eq!(error.code().wire(), "STO.INVALID");
                assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
            }
            assert_eq!(
                SqlReader::query(tx, "SELECT id FROM items ORDER BY id", &[]).await?,
                vec![vec![V::Integer(1)]]
            );
            Ok(())
        })
    })
    .await
    .unwrap();
    assert_eq!(Reader::<Item>::count(&db, &Filter::all()).await.unwrap(), 1);
}

#[tokio::test]
async fn rejected_insert_rolls_back_its_trigger_effects_when_error_is_caught() {
    let (_directory, db) = database();
    db.apply_schema("CREATE TABLE audit(message TEXT); CREATE TABLE text_keys(id TEXT PRIMARY KEY DEFAULT 'bad', body TEXT); CREATE TRIGGER ignore_item BEFORE INSERT ON items WHEN NEW.name='refused' BEGIN INSERT INTO audit VALUES('leaked'); SELECT RAISE(IGNORE); END;").unwrap();
    Transactional::transaction(&db, |tx| {
        Box::pin(async move {
            assert_eq!(
                Tx::insert(tx, &item("refused", None))
                    .await
                    .unwrap_err()
                    .code()
                    .wire(),
                "STO.INVALID"
            );
            assert_eq!(
                Tx::insert(tx, &BadGenerated)
                    .await
                    .unwrap_err()
                    .code()
                    .wire(),
                "STO.INVALID"
            );
            Tx::insert(tx, &item("accepted", None)).await?;
            Ok(())
        })
    })
    .await
    .unwrap();
    Transactional::transaction(&db, |tx| {
        Box::pin(async move {
            assert_eq!(
                (
                    SqlReader::query(tx, "SELECT message FROM audit", &[]).await?,
                    SqlReader::query(tx, "SELECT id FROM text_keys", &[]).await?
                ),
                (Vec::<Vec<V>>::new(), Vec::<Vec<V>>::new())
            );
            assert_eq!(Tx::count::<Item>(tx, &Filter::all()).await?, 1);
            Ok(())
        })
    })
    .await
    .unwrap();
}
