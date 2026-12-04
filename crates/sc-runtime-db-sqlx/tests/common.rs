use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue as V};

#[derive(Debug)]
pub struct SchemaRow<const MISSING_TABLE: bool>;

const MISSING_COLUMNS: &[&str] = &["id", "label", "score", "ratio", "absent"];

impl<const MISSING_TABLE: bool> StorageRow for SchemaRow<MISSING_TABLE> {
    const TABLE: &'static str = if MISSING_TABLE {
        "conformance_missing_table"
    } else {
        "conformance_items"
    };
    const COLUMNS: &'static [&'static str] = if MISSING_TABLE {
        &["id"]
    } else {
        MISSING_COLUMNS
    };
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![V::Integer(1); Self::COLUMNS.len()])
    }

    fn decode(_: Vec<V>) -> Result<Self, StorageError> {
        Err(StorageError::new(
            StorageErrorKind::Other,
            "STO.INVALID_VALUE",
            "unused conformance decoder",
            false,
            "",
        ))
    }
}
