use h_storage::{Filter, Query, Reader, StorageRow, StorageValue};
pub async fn reader<T: StorageRow, R: Reader<T>>(r: &R, key: &[StorageValue], expected: u64) {
    assert!(r.get(key).await.unwrap().is_some());
    assert_eq!(r.count(&Filter::all()).await.unwrap(), expected);
    assert_eq!(
        r.select(&Query::new(Filter::all())).await.unwrap().len() as u64,
        expected
    );
}
