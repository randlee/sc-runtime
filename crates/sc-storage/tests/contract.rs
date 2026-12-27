//! External consumers of the declared phase-h surface, not a database proof.
use sc_lint_attributes::sc_lint as sc_record;
use sc_storage::{Dir, Filter, Op, Query, StorageError, StorageRow, StorageValue as V, codes};
use std::error::Error;
#[path = "support/contract_row.rs"]
mod support;
use support::*;
#[test]
fn row_description_and_owned_codec_preserve_keys_text_and_blobs() {
    let row = Record::<0> {
        tenant: "tenant-'é".into(),
        sequence: i64::MAX,
        payload: vec![0, 255],
    };
    assert_eq!(Record::<0>::TABLE, "consumer_events");
    assert_eq!(Record::<0>::KEY_COLUMNS, &["tenant", "sequence"]);
    const { assert!(!Record::<0>::GENERATED_KEY) };
    assert_eq!(
        row.encode().unwrap(),
        vec![
            V::Integer(i64::MAX),
            V::Blob(vec![0, 255]),
            V::Text("tenant-'é".into())
        ]
    );
    let text = String::from("owned consumer text");
    let bytes = vec![4, 2, 0, 255];
    let text_address = text.as_ptr();
    let byte_address = bytes.as_ptr();
    let row = Record::<0>::decode(vec![V::Integer(42), V::Blob(bytes), V::Text(text)]).unwrap();
    assert_eq!(row.tenant.as_ptr(), text_address);
    assert_eq!(row.payload.as_ptr(), byte_address);
    assert_eq!(row.tenant, "owned consumer text");
    assert_eq!(row.payload, [4, 2, 0, 255]);
    assert_eq!(Record::decode(row.encode().unwrap()).unwrap(), row);
    assert_error(Record::<0>::decode(vec![V::Null]), "STO.INVALID");
}
#[test]
fn column_values_preserve_non_json_numbers_and_bytes() {
    for v in [
        V::Null,
        V::Integer(i64::MIN),
        V::Integer(i64::MAX),
        V::Real(f64::INFINITY),
        V::Text("é\0'".into()),
        V::Blob(vec![0, 255]),
    ] {
        v.validate().unwrap();
        assert_eq!(v.clone(), v);
    }
    assert_error(V::Real(f64::NAN).validate(), "STO.INVALID");
}
#[test]
fn all_ten_filter_operators_keep_order_and_validate_each_operand() {
    let f = Filter::all()
        .eq("sequence", V::Integer(1))
        .ne("sequence", V::Integer(2))
        .lt("sequence", V::Integer(3))
        .le("sequence", V::Integer(4))
        .gt("sequence", V::Integer(0))
        .ge("sequence", V::Integer(1))
        .r#in("sequence", vec![V::Integer(1), V::Integer(2)])
        .like("tenant", V::Text("a%".into()))
        .is_null("payload")
        .is_not_null("tenant");
    f.validate::<Record>().unwrap();
    assert_eq!(
        f.terms().map(|(_, op, _)| op).collect::<Vec<_>>(),
        [
            Op::Eq,
            Op::Ne,
            Op::Lt,
            Op::Le,
            Op::Gt,
            Op::Ge,
            Op::In,
            Op::Like,
            Op::IsNull,
            Op::IsNotNull
        ]
    );
    assert_eq!(f.terms().nth(6).unwrap().2, &[V::Integer(1), V::Integer(2)]);
    assert_error(
        Filter::all()
            .eq("sequence", V::Real(f64::NAN))
            .validate::<Record>(),
        "STO.INVALID",
    );
    let err = Filter::all()
        .eq("absent", V::Integer(1))
        .validate::<Record>()
        .unwrap_err();
    assert_eq!(err.code().wire(), "STO.INVALID");
    assert!(!StorageError::of(&err).unwrap().retryable());
    assert_eq!(
        Filter::all()
            .eq("tenant", V::Text("x".into()))
            .validate::<Record<7>>()
            .unwrap_err()
            .code()
            .wire(),
        "STO.INVALID"
    );
}
#[test]
fn null_comparison_empty_in_and_null_tests_remain_distinct() {
    let f = Filter::all()
        .eq("payload", V::Null)
        .r#in("payload", vec![])
        .is_null("payload")
        .is_not_null("payload");
    f.validate::<Record>().unwrap();
    assert_eq!(
        f.terms().map(|(_, op, _)| op).collect::<Vec<_>>(),
        [Op::Eq, Op::In, Op::IsNull, Op::IsNotNull]
    );
    assert_eq!(Filter::all().terms().count(), 0);
}
#[test]
fn query_holds_one_filter_and_read_only_order_and_page() {
    let q = Query::new(Filter::all().ge("sequence", V::Integer(4)))
        .order("sequence", Dir::Desc)
        .order("tenant", Dir::Asc)
        .limit(10)
        .offset(3);
    q.validate::<Record>().unwrap();
    assert_eq!(q.page(), (Some(10), 3));
    assert_eq!(q.ordering().len(), 2);
    assert!(matches!(q.ordering()[0].1, Dir::Desc));
    assert_eq!(q.filter().terms().count(), 1);
    assert_eq!(Query::new(Filter::all()).page(), (None, 0));
    assert_eq!(
        Query::new(Filter::all())
            .order("absent", Dir::Asc)
            .validate::<Record>()
            .unwrap_err()
            .code()
            .wire(),
        "STO.INVALID"
    );
}
// REQ-STO-0004
#[test]
fn errors_retain_machine_fields_and_share_original_engine_source() {
    let e = invalid_value().with_source(std::io::Error::other("original error"));
    let c = e.clone();
    assert_eq!(e.class(), codes::INVALID_INPUT);
    assert_eq!(e.code().wire(), "STO.INVALID");
    assert!(!StorageError::of(&e).unwrap().retryable());
    assert!(!e.fields().hints.is_empty());
    assert_eq!(e.to_string(), "invalid encoded row");
    assert_eq!(
        e.fields().hints,
        ["Correct the row description or input before retrying."]
    );
    let first = e
        .source()
        .unwrap()
        .downcast_ref::<std::io::Error>()
        .unwrap();
    let second = c
        .source()
        .unwrap()
        .downcast_ref::<std::io::Error>()
        .unwrap();
    assert!(std::ptr::eq(first, second));
    assert_eq!(first.to_string(), "original error");
    assert!(
        StorageError::of(&codes::write_conflict("conflict"))
            .unwrap()
            .retryable()
    );
}
// Compiler checks for external adapter callers in every selected mode.
#[cfg(feature = "async")]
#[sc_record(record("REQ-STO-0101"))]
pub fn async_reader_consumer<S: sc_storage::Reader<Record>>(s: &S, q: &Query, f: &Filter) {
    fn send(_: impl Send) {}
    send(s.get(&[V::Text("t".into()), V::Integer(1)]));
    send(s.select(q));
    send(s.count(f));
}
#[cfg(feature = "async")]
#[sc_record(record("REQ-STO-0102"))]
pub fn async_writer_consumer<S: sc_storage::Writer<Record>>(s: &S, row: &Record, f: &Filter) {
    fn send(_: impl Send) {}
    send(s.insert(row));
    send(s.upsert(row));
    send(s.delete(&[V::Text("t".into()), V::Integer(1)]));
    send(s.delete_where(f));
}
#[cfg(feature = "sync")]
#[sc_record(record("REQ-STO-0105"))]
pub fn sync_consumer<S: sc_storage::sync::Writer<Record>>(
    s: &S,
    row: &Record,
    q: &Query,
    f: &Filter,
) -> Result<(), sc_error::Error> {
    let _: Option<Record> = s.get(&[V::Text("t".into()), V::Integer(1)])?;
    let _: Vec<Record> = s.select(q)?;
    let _: u64 = s.count(f)?;
    let _: Vec<V> = s.insert(row)?;
    s.upsert(row)?;
    let _: bool = s.delete(&[V::Text("t".into()), V::Integer(1)])?;
    let _: u64 = s.delete_where(f)?;
    Ok(())
}

#[test]
fn shared_row_and_key_validation_refuses_every_invalid_description_and_value() {
    fn validate<const N: u8>() -> Result<Vec<V>, sc_error::Error> {
        Record::<N> {
            tenant: "t".into(),
            sequence: 9,
            payload: vec![0],
        }
        .values()
    }
    for result in [
        validate::<1>(),
        validate::<2>(),
        validate::<3>(),
        validate::<4>(),
        validate::<5>(),
        validate::<6>(),
    ] {
        assert_error(result, "STO.INVALID");
    }
    let values = validate::<0>().unwrap();
    let key = Record::<0>::key_values(&values).unwrap();
    assert_eq!(key, [V::Text("t".into()), V::Integer(9)]);
    let filter = Filter::key::<Record>(&key).unwrap();
    assert_eq!(
        filter.terms().map(|(c, _, _)| c).collect::<Vec<_>>(),
        ["tenant", "sequence"]
    );
    assert_error(Filter::key::<Record>(&[]), "STO.INVALID");
    assert_error(
        Filter::key::<Record>(&[V::Real(f64::NAN), V::Integer(9)]),
        "STO.INVALID",
    );
    assert_error(Record::<0>::key_values(&[]), "STO.INVALID");
}
// REQ-STO-0112, REQ-STO-0113
#[test]
fn retry_policy_is_bounded_and_preserves_conflict_fields_and_source() {
    let error =
        codes::write_conflict("conflict").with_source(std::io::Error::other("original conflict"));
    let mut attempts = 0;
    for expected in [true, true, true, true, false] {
        assert_eq!(sc_storage::retry_conflict(&error, &mut attempts), expected);
    }
    assert_eq!(attempts, 5);
    assert_eq!(
        StorageError::of(&error),
        Some(StorageError::WriteConflict { detail: "conflict" })
    );
    assert_eq!(error.code().wire(), "STO.CONFLICT");
    assert!(StorageError::of(&error).unwrap().retryable());
    assert_eq!(error.source().unwrap().to_string(), "original conflict");
    assert!(!sc_storage::retry_conflict(
        &codes::invalid("bad input"),
        &mut 0
    ));
}

// REQ-STO-0004, REQ-STO-0112, REQ-DBSX-0007
#[test]
fn pool_deadline_allows_retry_but_does_not_replay_a_transaction() {
    let error = codes::timeout("pool deadline");
    assert_eq!(error.class(), codes::UNAVAILABLE);
    assert!(StorageError::of(&error).unwrap().retryable());
    let mut attempts = 0;
    assert!(!sc_storage::retry_conflict(&error, &mut attempts));
    assert_eq!(attempts, 1);
    assert!(
        !StorageError::of(&codes::constraint("duplicate"))
            .unwrap()
            .retryable()
    );
}
