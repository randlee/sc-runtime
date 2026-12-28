#[tokio::test]
async fn shared_storage_conformance_on_live_database() {
    let Some(first) = live_database().await else {
        return;
    };
    let mut databases = vec![first];
    for _ in 1..4 {
        databases.push(Ephemeral::create().await.expect("live database"));
    }
    let mut stores = std::collections::VecDeque::new();
    for db in &databases {
        let pool = EnginePoolOptions::new()
            .connect(&db.url())
            .await
            .expect("connect conformance database");
        for statement in CREATE_STATEMENTS {
            sqlx::query(sqlx::AssertSqlSafe(*statement))
                .execute(&pool)
                .await
                .expect("create conformance table");
        }
        stores.push_back(EngineStore::new(pool));
    }
    let stores = std::sync::Mutex::new(stores);
    let result = sc_storage::conformance::run_async_suite(|| {
        stores.lock().unwrap().pop_front().expect("fresh store")
    })
    .await;
    drop(stores);
    for db in databases {
        db.close().await;
    }
    result.expect("shared storage conformance");
}

#[tokio::test]
async fn narrow_numeric_columns_and_generated_keys_round_trip() {
    use sc_storage::{Reader, StorageRow, StorageValue as V, Writer};
    #[derive(Debug, PartialEq)]
    struct Narrow {
        id: i64,
        small: i64,
        ratio: f64,
    }
    impl StorageRow for Narrow {
        const TABLE: &'static str = "narrow_numbers";
        const COLUMNS: &'static [&'static str] = &["id", "small", "ratio"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        const GENERATED_KEY: bool = true;
        fn encode(&self) -> Result<Vec<V>, sc_error::Error> {
            Ok(vec![
                V::Integer(self.id),
                V::Integer(self.small),
                V::Real(self.ratio),
            ])
        }
        fn decode(values: Vec<V>) -> Result<Self, sc_error::Error> {
            match values.as_slice() {
                [V::Integer(id), V::Integer(small), V::Real(ratio)] => Ok(Self {
                    id: *id,
                    small: *small,
                    ratio: *ratio,
                }),
                _ => Err(sc_storage::codes::other("bad narrow row")),
            }
        }
    }
    let Some(db) = live_database().await else {
        return;
    };
    let pool = EnginePoolOptions::new()
        .connect(&db.url())
        .await
        .expect("connect");
    sqlx::query(NARROW_SQL).execute(&pool).await.unwrap();
    let store = EngineStore::new(pool);
    let key = Writer::<Narrow>::insert(
        &store,
        &Narrow {
            id: 0,
            small: 7,
            ratio: 1.5,
        },
    )
    .await
    .expect("insert");
    assert!(matches!(key.as_slice(), [V::Integer(_)]));
    let row = Reader::<Narrow>::get(&store, &key).await.unwrap().unwrap();
    assert_eq!(row.small, 7);
    assert_eq!(row.ratio, 1.5);
    let explicit = Narrow {
        id: 321,
        small: 11,
        ratio: 2.5,
    };
    Writer::<Narrow>::upsert(&store, &explicit).await.unwrap();
    assert_eq!(
        Reader::<Narrow>::get(&store, &[V::Integer(321)])
            .await
            .unwrap(),
        Some(explicit)
    );
    drop(store);
    db.close().await;
}

#[tokio::test]
async fn failed_generated_key_insert_leaves_no_row() {
    use sc_storage::conformance::Generated;
    use sc_storage::{Filter, Reader, Writer};
    let Some(db) = live_database().await else {
        return;
    };
    let pool = EnginePoolOptions::new()
        .connect(&db.url())
        .await
        .expect("connect");
    sqlx::query(UNREADABLE_GENERATED_KEY_SQL)
        .execute(&pool)
        .await
        .unwrap();
    let store = EngineStore::new(pool);
    let row = Generated {
        id: 0,
        label: "unreadable key".into(),
    };
    assert!(Writer::<Generated>::insert(&store, &row).await.is_err());
    assert_eq!(
        Reader::<Generated>::count(&store, &Filter::all())
            .await
            .unwrap(),
        0
    );
    drop(store);
    db.close().await;
}

#[tokio::test]
async fn upsert_encodes_once_without_decoding_its_input() {
    use sc_storage::{Filter, Reader, StorageRow, StorageValue as V, Writer};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    };
    struct EncodeOnly(Arc<AtomicUsize>);
    impl StorageRow for EncodeOnly {
        const TABLE: &'static str = "encode_only";
        const COLUMNS: &'static [&'static str] = &["id"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<V>, sc_error::Error> {
            self.0.fetch_add(1, SeqCst);
            Ok(vec![V::Integer(7)])
        }
        fn decode(_: Vec<V>) -> Result<Self, sc_error::Error> {
            Err(sc_storage::codes::invalid(
                "upsert must not decode its input",
            ))
        }
    }
    let Some(db) = live_database().await else {
        return;
    };
    let pool = EnginePoolOptions::new()
        .connect(&db.url())
        .await
        .expect("connect");
    sqlx::query("CREATE TABLE encode_only(id BIGINT PRIMARY KEY)")
        .execute(&pool)
        .await
        .unwrap();
    let store = EngineStore::new(pool);
    let calls = Arc::new(AtomicUsize::new(0));
    Writer::upsert(&store, &EncodeOnly(calls.clone()))
        .await
        .unwrap();
    assert_eq!(calls.load(SeqCst), 1);
    assert_eq!(
        Reader::<EncodeOnly>::count(&store, &Filter::all())
            .await
            .unwrap(),
        1
    );
    drop(store);
    db.close().await;
}

#[tokio::test]
async fn generated_null_placeholder_and_null_key_refusal() {
    use sc_storage::{Reader, StorageRow, StorageValue as V, Writer};
    #[derive(Debug)]
    struct GeneratedNull(Option<i64>);
    impl StorageRow for GeneratedNull {
        const TABLE: &'static str = "conformance_generated";
        const COLUMNS: &'static [&'static str] = &["id", "label"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        const GENERATED_KEY: bool = true;
        fn encode(&self) -> Result<Vec<V>, sc_error::Error> {
            Ok(vec![
                self.0.map_or(V::Null, V::Integer),
                V::Text("generated".into()),
            ])
        }
        fn decode(values: Vec<V>) -> Result<Self, sc_error::Error> {
            match values.as_slice() {
                [V::Integer(id), V::Text(_)] => Ok(Self(Some(*id))),
                _ => Err(sc_storage::codes::invalid("invalid generated row")),
            }
        }
    }
    #[derive(Debug)]
    struct NullKey;
    impl StorageRow for NullKey {
        const TABLE: &'static str = "conformance_pairs";
        const COLUMNS: &'static [&'static str] = &["tenant", "sequence", "payload"];
        const KEY_COLUMNS: &'static [&'static str] = &["tenant", "sequence"];
        fn encode(&self) -> Result<Vec<V>, sc_error::Error> {
            Ok(vec![V::Null, V::Integer(1), V::Blob(vec![])])
        }
        fn decode(values: Vec<V>) -> Result<Self, sc_error::Error> {
            match values.as_slice() {
                [V::Null, V::Integer(_), V::Blob(_)] => Ok(Self),
                _ => Err(sc_storage::codes::invalid("invalid nullable key row")),
            }
        }
    }
    let Some(db) = live_database().await else {
        return;
    };
    let pool = EnginePoolOptions::new()
        .connect(&db.url())
        .await
        .expect("connect");
    for statement in CREATE_STATEMENTS {
        sqlx::query(sqlx::AssertSqlSafe(*statement))
            .execute(&pool)
            .await
            .unwrap();
    }
    let store = EngineStore::new(pool);
    let key = Writer::<GeneratedNull>::insert(&store, &GeneratedNull(None))
        .await
        .unwrap();
    assert!(matches!(key.as_slice(), [V::Integer(_)]));
    assert!(
        Reader::<GeneratedNull>::get(&store, &key)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        Writer::<GeneratedNull>::upsert(&store, &GeneratedNull(None))
            .await
            .unwrap_err()
            .code()
            .wire(),
        "STO.INVALID"
    );
    assert_eq!(
        Writer::<NullKey>::insert(&store, &NullKey)
            .await
            .unwrap_err()
            .code()
            .wire(),
        "STO.INVALID"
    );
    assert_eq!(
        Writer::<NullKey>::upsert(&store, &NullKey)
            .await
            .unwrap_err()
            .code()
            .wire(),
        "STO.INVALID"
    );
    assert_eq!(
        Reader::<NullKey>::get(&store, &[V::Null, V::Integer(1)])
            .await
            .unwrap_err()
            .code()
            .wire(),
        "STO.INVALID"
    );
    drop(store);
    db.close().await;
}

async fn raw_sql_database() -> Option<(Ephemeral, EngineStore)> {
    database_with_setup(&[]).await
}

async fn database_with_setup(setup: &[&str]) -> Option<(Ephemeral, EngineStore)> {
    let db = live_database().await?;
    let pool = EnginePoolOptions::new()
        .connect(&db.url())
        .await
        .expect("connect");
    sqlx::query(sqlx::AssertSqlSafe(CREATE_STATEMENTS[0]))
        .execute(&pool)
        .await
        .unwrap();
    for statement in setup {
        sqlx::raw_sql(sqlx::AssertSqlSafe(*statement))
            .execute(&pool)
            .await
            .unwrap();
    }
    Some((db, EngineStore::new(pool)))
}

fn raw_item(id: i64, label: &str) -> sc_storage::conformance::Item {
    sc_storage::conformance::Item {
        id,
        label: label.into(),
        score: None,
        ratio: 1.5,
    }
}

#[tokio::test]
async fn raw_sql_and_typed_writes_commit_together() {
    use sc_storage::conformance::Item;
    use sc_storage::{Reader, StorageValue as V, Transactional, Tx};
    use sc_storage::{SqlReader, SqlWriter};
    let Some((db, store)) = raw_sql_database().await else {
        return;
    };
    let rows = store
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert(&raw_item(1, "typed")).await?;
                let affected = tx
                    .execute(RAW_SET_LABEL, &[V::Text("raw".into()), V::Integer(1)])
                    .await?;
                assert_eq!(affected, 1);
                tx.query(RAW_SELECT_ITEM, &[V::Integer(1)]).await
            })
        })
        .await
        .unwrap();
    // The raw read sees the uncommitted typed insert and raw update.
    assert_eq!(
        rows,
        vec![vec![
            V::Integer(1),
            V::Text("raw".into()),
            V::Null,
            V::Real(1.5)
        ]]
    );
    let stored = Reader::<Item>::get(&store, &[V::Integer(1)])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.label, "raw");
    assert_eq!(stored.score, None);
    drop(store);
    db.close().await;
}

#[tokio::test]
async fn raw_sql_and_typed_writes_roll_back_together() {
    use sc_storage::SqlWriter;
    use sc_storage::conformance::Item;
    use sc_storage::{Filter, Reader, StorageValue as V, Transactional, Tx, Writer};
    let Some((db, store)) = raw_sql_database().await else {
        return;
    };
    Writer::<Item>::insert(&store, &raw_item(2, "before"))
        .await
        .unwrap();
    let result: Result<(), sc_error::Error> = store
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert(&raw_item(1, "typed")).await?;
                tx.execute(RAW_SET_LABEL, &[V::Text("raw".into()), V::Integer(1)])
                    .await?;
                tx.execute(RAW_SET_LABEL, &[V::Text("raw".into()), V::Integer(2)])
                    .await?;
                Err(sc_storage::codes::invalid("abort after mixed writes"))
            })
        })
        .await;
    assert!(result.is_err());
    assert_eq!(
        Reader::<Item>::count(&store, &Filter::all()).await.unwrap(),
        1
    );
    let kept = Reader::<Item>::get(&store, &[V::Integer(2)])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.label, "before");
    drop(store);
    db.close().await;
}

#[tokio::test]
async fn raw_sql_parameters_are_bound_not_interpolated() {
    use sc_storage::{SqlReader, SqlWriter};
    use sc_storage::{StorageValue as V, Transactional};
    const HOSTILE: &str = "'; DROP TABLE x; --";
    let Some((db, store)) = raw_sql_database().await else {
        return;
    };
    let rows = store
        .transaction(|tx| {
            Box::pin(async move {
                tx.execute(
                    RAW_INSERT_ITEM,
                    &[
                        V::Integer(5),
                        V::Text(HOSTILE.into()),
                        V::Null,
                        V::Real(2.5),
                    ],
                )
                .await?;
                tx.query(RAW_SELECT_ITEM, &[V::Integer(5)]).await
            })
        })
        .await
        .unwrap();
    assert_eq!(
        rows,
        vec![vec![
            V::Integer(5),
            V::Text(HOSTILE.into()),
            V::Null,
            V::Real(2.5)
        ]]
    );
    drop(store);
    db.close().await;
}

#[tokio::test]
async fn raw_and_typed_writes_replay_once_after_controlled_conflict() {
    use sc_storage::conformance::Item;
    use sc_storage::{Filter, Reader, SqlReader, SqlWriter, StorageValue as V, Transactional, Tx};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let Some((db, store)) = raw_sql_database().await else {
        return;
    };
    let attempts = AtomicUsize::new(0);
    store
        .transaction(|tx| {
            let first = attempts.fetch_add(1, Ordering::SeqCst) == 0;
            Box::pin(async move {
                tx.insert(&raw_item(1, "typed")).await?;
                assert_eq!(
                    tx.execute(
                        RAW_INSERT_ITEM,
                        &[
                            V::Integer(2),
                            V::Text("raw's row".into()),
                            V::Null,
                            V::Real(2.5)
                        ]
                    )
                    .await?,
                    1
                );
                assert_eq!(
                    tx.execute(RAW_SET_LABEL, &[V::Text("updated".into()), V::Integer(1)])
                        .await?,
                    1
                );
                if first {
                    return Err(sc_storage::codes::write_conflict(
                        "controlled first-attempt conflict",
                    ));
                }
                assert_eq!(
                    tx.query(RAW_SELECT_ITEM, &[V::Integer(2)]).await?,
                    vec![vec![
                        V::Integer(2),
                        V::Text("raw's row".into()),
                        V::Null,
                        V::Real(2.5)
                    ]]
                );
                Ok(())
            })
        })
        .await
        .unwrap();
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert_eq!(
        Reader::<Item>::count(&store, &Filter::all()).await.unwrap(),
        2
    );
    assert_eq!(
        Reader::<Item>::get(&store, &[V::Integer(1)])
            .await
            .unwrap()
            .unwrap()
            .label,
        "updated"
    );
    drop(store);
    db.close().await;
}

// REQ-DBSX-0006, REQ-STO-0112, REQ-STO-0113. Ask the actual engine for
// SQLSTATE 40001 on every attempt, without arranging a race between writers.
#[tokio::test]
async fn serialization_failure_rolls_back_each_of_five_attempts() {
    use sc_storage::{Filter, Reader, SqlWriter, Transactional, Tx, codes, conformance::Item};
    use std::error::Error as _;
    let Some((db, store)) = database_with_setup(CONFLICT_SETUP).await else {
        return;
    };
    let mut attempts = 0;
    let result = store
        .transaction(|tx| {
            attempts += 1;
            Box::pin(async move {
                tx.insert(&raw_item(1, "rolled back")).await?;
                tx.execute(RAISE_CONFLICT, &[]).await
            })
        })
        .await;
    let count = Reader::<Item>::count(&store, &Filter::all()).await;
    drop(store);
    db.close().await;
    let error = result.unwrap_err();
    assert_eq!(error.code(), codes::WRITE_CONFLICT, "{error}");
    assert_eq!(error.class(), codes::CONFLICT);
    assert!(sc_storage::StorageError::of(&error).unwrap().retryable());
    let source = error
        .source()
        .unwrap()
        .downcast_ref::<sqlx::Error>()
        .unwrap();
    assert_eq!(
        source.as_database_error().unwrap().code().as_deref(),
        Some("40001")
    );
    assert_eq!(attempts, 5);
    assert_eq!(count.unwrap(), 0);
}

// REQ-DBSX-0006, REQ-STO-0112. A duplicate key shares the CONFLICT
// class, but replaying it cannot resolve the constraint.
#[tokio::test]
async fn constraint_failure_does_not_replay_the_transaction() {
    use sc_storage::{Filter, Reader, Transactional, Tx, codes, conformance::Item};
    let Some((db, store)) = raw_sql_database().await else {
        return;
    };
    let mut attempts = 0;
    let result = store
        .transaction(|tx| {
            attempts += 1;
            Box::pin(async move {
                tx.insert(&raw_item(1, "first")).await?;
                tx.insert(&raw_item(1, "duplicate")).await
            })
        })
        .await;
    let count = Reader::<Item>::count(&store, &Filter::all()).await;
    drop(store);
    db.close().await;
    let error = result.unwrap_err();
    assert_eq!(error.code(), codes::CONSTRAINT, "{error}");
    assert_eq!(error.class(), codes::CONFLICT);
    assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
    assert_eq!(attempts, 1);
    assert_eq!(count.unwrap(), 0);
}
