//! Blocking function of the conformance suite, written against
//! `BlockingStorage<T>` alone. Its expected rows are the ones the async
//! functions of the suite assert for the same stored rows.

use super::BlockingStorage;
use crate::conformance::Item;
use crate::conformance::fixtures::{
    ALL, NOT_EMPTY, THREE, by, ids, operator_cases, row_count, score_is, scored,
};
use crate::{Filter, FilterOperator as Op, StorageError, StorageValue as V};

/// REQ-STO-0012: the blocking `read_where`, `count` and `delete` return what
/// the async methods return for the same rows.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub fn read_where_count_delete_match_async<S: BlockingStorage<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    assert!(storage.read_all()?.is_empty(), "{NOT_EMPTY}");
    let rows = scored();
    for row in &rows {
        storage.write(row)?;
    }
    let by_id = by("id", false)?;
    for (filter, expected) in operator_cases()? {
        let found = storage.read_where(&filter, &by_id, ALL)?;
        assert_eq!(ids(&found), expected, "{filter:?}");
        assert_eq!(storage.count(&filter)?, row_count(&expected), "{filter:?}");
    }
    let found = storage.read_where(&score_is(Op::Ge, &[20])?, &by("score", true)?, THREE)?;
    assert_eq!(found, [rows[4].clone(), rows[3].clone(), rows[2].clone()]);
    let every = Filter::new(vec![])?;
    assert_eq!(
        ids(&storage.read_where(&every, &by("score", false)?, ALL)?),
        [6, 1, 2, 3, 4, 5]
    );
    assert_eq!(storage.count(&every)?, 6);
    assert!(storage.delete(&[V::Integer(1)])?);
    assert!(!storage.delete(&[V::Integer(1)])?);
    assert_eq!(storage.read(&[V::Integer(1)])?, None);
    assert_eq!(storage.count(&every)?, 5);
    Ok(())
}
