//! Public consumer and validation tests; no fixture here claims to be a DB adapter.
use sc_storage::{
    Condition, Filter, FilterOperator as Op, Order, StorageError, StorageErrorKind, StorageRow,
    StorageValue as V, key_values, validate_key, validate_row_type,
};
use std::error::Error;
#[cfg(any(feature = "async", feature = "blocking"))]
use std::num::NonZeroU32;

#[derive(Debug, PartialEq)]
pub struct Record<const LAYOUT: u8 = 0> {
    tenant: String,
    sequence: i64,
    payload: Vec<u8>,
}

fn invalid_value() -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "STO.INVALID_VALUE",
        "invalid encoded row",
        false,
        "Supply the declared column values.",
    )
}

impl<const LAYOUT: u8> StorageRow for Record<LAYOUT> {
    const TABLE: &'static str = "consumer_events";
    const COLUMNS: &'static [&'static str] = match LAYOUT {
        2 => &["sequence", "sequence", "tenant"],
        7 => &["sequence", "payload", "other"],
        _ => &["sequence", "payload", "tenant"],
    };
    const KEY_COLUMNS: &'static [&'static str] = match LAYOUT {
        1 => &[],
        3 => &["missing"],
        4 => &["tenant", "tenant"],
        7 => &["other", "sequence"],
        _ => &["tenant", "sequence"],
    };
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        let mut values = vec![
            V::Integer(self.sequence),
            V::Blob(self.payload.clone()),
            V::Text(self.tenant.clone()),
        ];
        if LAYOUT == 5 {
            values.pop();
        }
        if LAYOUT == 6 {
            values[1] = V::Real(f64::NAN);
        }
        Ok(values)
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <Vec<V> as TryInto<[V; 3]>>::try_into(values) {
            Ok([V::Integer(sequence), V::Blob(payload), V::Text(tenant)]) => Ok(Self {
                tenant,
                sequence,
                payload,
            }),
            _ => Err(invalid_value()),
        }
    }
}

fn record<const LAYOUT: u8>() -> Record<LAYOUT> {
    Record {
        tenant: "tenant-'é".into(),
        sequence: i64::MAX,
        payload: vec![0, 127, 255],
    }
}

fn assert_error<T: std::fmt::Debug>(result: Result<T, StorageError>, code: &str) {
    let error = result.unwrap_err();
    assert_eq!(error.code(), code);
    assert_eq!(error.kind(), StorageErrorKind::Other);
    assert!(!error.retryable());
    assert!(!error.recovery().is_empty());
}

#[test]
fn composite_key_order_is_independent_of_column_order() {
    let row = record::<0>();
    assert_eq!(
        key_values(&row).unwrap(),
        vec![V::Text(row.tenant.clone()), V::Integer(i64::MAX)]
    );
    validate_key::<Record>(&[V::Text(row.tenant), V::Integer(row.sequence)]).unwrap();
}

#[test]
fn invalid_descriptions_are_rejected_with_the_recorded_error() {
    for check in [
        validate_row_type::<Record<1>>,
        validate_row_type::<Record<2>>,
        validate_row_type::<Record<3>>,
        validate_row_type::<Record<4>>,
    ] {
        assert_error(check(), "STO.INVALID_ROW_TYPE");
    }
}

#[test]
fn key_arity_and_nan_are_checked_before_use() {
    assert_error(validate_key::<Record>(&[]), "STO.KEY_MISMATCH");
    assert_error(validate_key::<Record>(&[V::Integer(1)]), "STO.KEY_MISMATCH");
    assert_error(
        validate_key::<Record>(&[const { V::Integer(1) }; 3]),
        "STO.KEY_MISMATCH",
    );
    assert_error(
        validate_key::<Record>(&[V::Text("x".into()), V::Real(f64::NAN)]),
        "STO.INVALID_VALUE",
    );
    assert_error(validate_key::<Record<1>>(&[]), "STO.INVALID_ROW_TYPE");
}

#[test]
fn malformed_encoding_cannot_silently_truncate_a_key() {
    assert_error(key_values(&record::<5>()), "STO.INVALID_VALUE");
    assert_error(key_values(&record::<6>()), "STO.INVALID_VALUE");
    assert_error(key_values(&record::<1>()), "STO.INVALID_ROW_TYPE");
}

#[test]
fn owned_decode_moves_text_and_blob_buffers() {
    let text = String::from("owned consumer text");
    let bytes = vec![4, 2, 0, 255];
    let text_address = text.as_ptr();
    let bytes_address = bytes.as_ptr();
    let row = Record::<0>::decode(vec![V::Integer(42), V::Blob(bytes), V::Text(text)]).unwrap();
    assert_eq!(row.tenant, "owned consumer text");
    assert_eq!(row.payload, [4, 2, 0, 255]);
    assert_eq!(row.tenant.as_ptr(), text_address);
    assert_eq!(row.payload.as_ptr(), bytes_address);
    assert_eq!(Record::decode(row.encode().unwrap()).unwrap(), row);
    assert_error(Record::<0>::decode(vec![V::Null]), "STO.INVALID_VALUE");
}

#[test]
fn column_values_preserve_non_json_numbers_and_bytes() {
    for value in [
        V::Null,
        V::Integer(i64::MIN),
        V::Integer(i64::MAX),
        V::Real(f64::INFINITY),
        V::Text("é\0'".into()),
        V::Blob(vec![0, 255]),
    ] {
        value.validate().unwrap();
        assert_eq!(value.clone(), value);
    }
    assert_error(V::Real(f64::NAN).validate(), "STO.INVALID_VALUE");
}

#[test]
fn all_operator_forms_are_constructible_without_sql() {
    for operator in [
        Op::Eq,
        Op::Lt,
        Op::Le,
        Op::Gt,
        Op::Ge,
        Op::In,
        Op::IsNull,
        Op::IsNotNull,
    ] {
        let values = if matches!(operator, Op::IsNull | Op::IsNotNull) {
            vec![]
        } else {
            vec![V::Integer(3)]
        };
        let condition = Condition::new::<Record>("sequence", operator, values.clone()).unwrap();
        assert_eq!(condition.column(), "sequence");
        assert_eq!(condition.operator(), operator);
        assert_eq!(condition.values(), values);
    }
}

#[test]
fn operand_shape_errors_and_nan_use_invalid_value() {
    for (operator, values) in [
        (Op::Eq, vec![]),
        (Op::Le, vec![V::Integer(1), V::Integer(2)]),
        (Op::IsNull, vec![V::Null]),
        (Op::IsNotNull, vec![V::Integer(1)]),
        (Op::Gt, vec![V::Real(f64::NAN)]),
    ] {
        assert_error(
            Condition::new::<Record>("sequence", operator, values),
            "STO.INVALID_VALUE",
        );
    }
}

#[test]
fn null_comparison_empty_in_and_null_tests_remain_distinct() {
    let comparison = Condition::new::<Record>("payload", Op::Eq, vec![V::Null]).unwrap();
    let empty_in = Condition::new::<Record>("payload", Op::In, vec![]).unwrap();
    let is_null = Condition::is_null::<Record>("payload").unwrap();
    let not_null = Condition::is_not_null::<Record>("payload").unwrap();
    let filter = Filter::new(vec![comparison, empty_in, is_null, not_null]).unwrap();
    assert_eq!(
        filter
            .conditions()
            .iter()
            .map(Condition::operator)
            .collect::<Vec<_>>(),
        [Op::Eq, Op::In, Op::IsNull, Op::IsNotNull]
    );
    filter.validate::<Record>().unwrap();
    assert!(Filter::new(vec![]).unwrap().conditions().is_empty());
}

#[test]
fn filter_bound_counts_values_across_all_conditions() {
    let half = Condition::new::<Record>("sequence", Op::In, vec![V::Integer(0); 500]).unwrap();
    let full = Filter::new(vec![half.clone(), half.clone()]).unwrap();
    full.validate::<Record>().unwrap();
    let one = Condition::new::<Record>("sequence", Op::Eq, vec![V::Integer(1)]).unwrap();
    assert_error(
        Filter::new(vec![half.clone(), half, one]),
        "STO.FILTER_TOO_LARGE",
    );
    assert_error(
        Condition::new::<Record>("sequence", Op::In, vec![V::Integer(0); 1001]),
        "STO.FILTER_TOO_LARGE",
    );
    let thousand = Condition::new::<Record>("sequence", Op::In, vec![V::Integer(0); 1000]).unwrap();
    let null_test = Condition::is_null::<Record>("payload").unwrap();
    Filter::new(vec![thousand, null_test]).unwrap();
}

#[test]
fn unknown_columns_and_cross_row_reuse_are_rechecked() {
    assert_error(
        Condition::new::<Record>("unknown", Op::Eq, vec![V::Integer(1)]),
        "STO.UNKNOWN_COLUMN",
    );
    assert_error(
        Condition::is_null::<Record>("unknown"),
        "STO.UNKNOWN_COLUMN",
    );
    assert_error(
        Condition::is_not_null::<Record>("unknown"),
        "STO.UNKNOWN_COLUMN",
    );
    assert_error(Order::new::<Record>("unknown", false), "STO.UNKNOWN_COLUMN");
    let condition = Condition::new::<Record>("tenant", Op::Eq, vec![V::Text("x".into())]).unwrap();
    assert_error(
        Filter::new(vec![condition])
            .unwrap()
            .validate::<Record<7>>(),
        "STO.UNKNOWN_COLUMN",
    );
    assert_error(
        Order::new::<Record>("tenant", false)
            .unwrap()
            .validate::<Record<7>>(),
        "STO.UNKNOWN_COLUMN",
    );
    assert_error(
        Order::new::<Record<1>>("sequence", false),
        "STO.INVALID_ROW_TYPE",
    );
}

#[test]
fn order_exposes_only_its_checked_column_and_direction() {
    for descending in [false, true] {
        let order = Order::new::<Record>("sequence", descending).unwrap();
        assert_eq!(order.column(), "sequence");
        assert_eq!(order.is_descending(), descending);
        order.validate::<Record>().unwrap();
    }
}

#[test]
fn errors_retain_machine_fields_and_original_source() {
    let error = invalid_value().with_source(std::io::Error::other("original error"));
    assert_eq!(error.kind(), StorageErrorKind::Other);
    assert_eq!(error.code(), "STO.INVALID_VALUE");
    assert!(!error.retryable());
    assert!(error.to_string().contains(error.code()));
    assert!(error.to_string().contains(error.recovery()));
    assert_eq!(
        error
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .unwrap()
            .to_string(),
        "original error"
    );
}

// These generic consumer bodies are checked by the compiler in each feature
// build. No fake database or ready-success implementation is needed to prove
// method visibility, owned row decoding, result types and Send futures.
#[cfg(feature = "async")]
pub fn async_consumer<S: sc_storage::Storage<Record>>(store: &S, row: &Record, key: &[V]) {
    fn require_send(_: impl Send) {}
    require_send(store.read(key));
    require_send(store.read_all());
    require_send(store.write(row));
}

#[cfg(feature = "async")]
pub fn async_query_consumer<S: sc_storage::StorageQuery<Record>>(
    store: &S,
    filter: &Filter,
    order: &Order,
) {
    fn require_send(_: impl Send) {}
    require_send(store.read_where(filter, order, NonZeroU32::MIN));
}

#[cfg(feature = "blocking")]
pub fn blocking_consumer<S: sc_storage::blocking::BlockingStorageQuery<Record>>(
    store: &S,
    row: &Record,
    key: &[V],
    filter: &Filter,
    order: &Order,
) -> Result<(), StorageError> {
    let _: Option<Record> = store.read(key)?;
    let _: Vec<Record> = store.read_all()?;
    let _: () = store.write(row)?;
    let _: Vec<Record> = store.read_where(filter, order, NonZeroU32::MIN)?;
    let _: u64 = store.count(filter)?;
    let _: bool = store.delete(key)?;
    Ok(())
}
#[test]
fn cloned_errors_share_the_original_engine_source_directly() {
    let original = invalid_value().with_source(std::io::Error::other("shared engine failure"));
    let first = original.clone();
    let second = original.clone();
    let first = first
        .source()
        .unwrap()
        .downcast_ref::<std::io::Error>()
        .unwrap();
    let second = second
        .source()
        .unwrap()
        .downcast_ref::<std::io::Error>()
        .unwrap();
    assert!(std::ptr::eq(
        first,
        original
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .unwrap(),
    ));
    assert!(std::ptr::eq(first, second));
}
