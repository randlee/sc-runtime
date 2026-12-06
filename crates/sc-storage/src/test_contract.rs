#![cfg(test)]

use crate::{StorageValue as V, key_values, validate_key};
#[path = "../tests/support/contract_row.rs"]
mod support;
use support::*;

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
fn malformed_encoding_cannot_silently_truncate_a_key() {
    assert_error(key_values(&record::<5>()), "STO.INVALID_VALUE");
    assert_error(key_values(&record::<6>()), "STO.INVALID_VALUE");
    assert_error(key_values(&record::<1>()), "STO.INVALID_ROW_TYPE");
}

fn record<const LAYOUT: u8>() -> Record<LAYOUT> {
    Record {
        tenant: "tenant-'é".into(),
        sequence: i64::MAX,
        payload: vec![0, 127, 255],
    }
}
