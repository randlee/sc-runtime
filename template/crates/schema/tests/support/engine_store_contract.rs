use schema::{EngineStore, OpenConfig, RowRecord, StoreCode, StoreError, TableName};

const VALID_ROW: &[u8] = br#"{"id":"abc","name":"bolt"}"#;

fn sorted_rows(mut rows: Vec<RowRecord>) -> Vec<RowRecord> {
    rows.sort_by(|left, right| left.payload.cmp(&right.payload));
    rows
}

pub async fn run<S: EngineStore>(config: &OpenConfig) {
    let store = S::open(config).await.expect("open contract store");

    let written = RowRecord {
        table: TableName::widgets(),
        payload: VALID_ROW.to_vec(),
    };
    store
        .write_rows(&TableName::widgets(), std::slice::from_ref(&written))
        .await
        .expect("write");
    let rows = store.read_rows(&TableName::widgets()).await.expect("read");
    assert_eq!(rows, vec![written]);

    let replaced = RowRecord {
        table: TableName::widgets(),
        payload: br#"{"id":"abc","name":"nut"}"#.to_vec(),
    };
    store
        .write_rows(&TableName::widgets(), std::slice::from_ref(&replaced))
        .await
        .expect("replace");
    assert_eq!(
        store
            .read_rows(&TableName::widgets())
            .await
            .expect("read replacement"),
        vec![replaced.clone()]
    );

    let case_distinct = RowRecord {
        table: TableName::widgets(),
        payload: br#"{"id":"ABC","name":"nut"}"#.to_vec(),
    };
    store
        .write_rows(&TableName::widgets(), std::slice::from_ref(&case_distinct))
        .await
        .expect("case-distinct id");
    assert_eq!(
        sorted_rows(
            store
                .read_rows(&TableName::widgets())
                .await
                .expect("read case-distinct id"),
        ),
        sorted_rows(vec![replaced.clone(), case_distinct.clone()])
    );

    let good = RowRecord {
        table: TableName::widgets(),
        payload: VALID_ROW.to_vec(),
    };
    let bad = RowRecord {
        table: TableName::widgets(),
        payload: b"not-json".to_vec(),
    };
    let error = store
        .write_rows(&TableName::widgets(), &[good, bad])
        .await
        .expect_err("bad payload");
    assert_eq!(StoreError::of(&error), Some(StoreError::Query {}));
    assert_eq!(error.code().wire(), "STORE.QUERY");
    assert!(std::error::Error::source(&error).is_none());
    assert!(!StoreError::of(&error).expect("query error").is_retryable());
    assert_eq!(
        sorted_rows(
            store
                .read_rows(&TableName::widgets())
                .await
                .expect("read after failed write"),
        ),
        sorted_rows(vec![replaced.clone(), case_distinct.clone()])
    );

    let missing = TableName::new("missing").expect("table");
    let error = store.read_rows(&missing).await.expect_err("missing");
    assert_eq!(StoreError::of(&error), Some(StoreError::TableMissing {}));
    let error = store
        .write_rows(&missing, &[])
        .await
        .expect_err("missing write");
    assert_eq!(StoreError::of(&error), Some(StoreError::TableMissing {}));

    let too_many = vec![
        RowRecord {
            table: TableName::widgets(),
            payload: VALID_ROW.to_vec(),
        };
        schema::MAX_PAIRING_ROWS + 1
    ];
    let error = store
        .write_rows(&TableName::widgets(), &too_many)
        .await
        .expect_err("batch");
    assert_eq!(StoreError::of(&error), Some(StoreError::Query {}));
    assert_eq!(
        sorted_rows(
            store
                .read_rows(&TableName::widgets())
                .await
                .expect("read after oversized batch"),
        ),
        sorted_rows(vec![replaced.clone(), case_distinct.clone()])
    );

    let huge = RowRecord {
        table: TableName::widgets(),
        payload: vec![b'x'; schema::MAX_ROW_PAYLOAD_BYTES + 1],
    };
    let error = store
        .write_rows(&TableName::widgets(), &[huge])
        .await
        .expect_err("payload");
    assert_eq!(StoreError::of(&error), Some(StoreError::Query {}));
    assert_eq!(
        sorted_rows(
            store
                .read_rows(&TableName::widgets())
                .await
                .expect("read after oversized payload"),
        ),
        sorted_rows(vec![replaced, case_distinct])
    );
}
