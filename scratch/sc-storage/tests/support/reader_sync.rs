use h_storage::{Filter, Query, Reader, StorageRow, StorageValue};
pub fn reader<T: StorageRow, R: Reader<T>>(r: &R, key: &[StorageValue], expected: u64) {
    assert!(r.get(key).unwrap().is_some());
    assert_eq!(r.count(&Filter::all()).unwrap(), expected);
    assert_eq!(
        r.select(&Query::new(Filter::all())).unwrap().len() as u64,
        expected
    );
}
