#![cfg(test)]
//! Consumer-defined rows and native fixtures, compiled only in tests.
use sc_storage::{StorageError, StorageRow, StorageValue as V};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Scalar {
    pub(crate) id: i64,
    pub(crate) label: Option<String>,
    pub(crate) score: f64,
    pub(crate) bytes: Vec<u8>,
}
impl StorageRow for Scalar {
    const TABLE: &'static str = "scalar\" rows";
    const COLUMNS: &'static [&'static str] = &["id", "label\" value", "score", "bytes"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Integer(self.id),
            self.label.clone().map_or(V::Null, V::Text),
            V::Real(self.score),
            V::Blob(self.bytes.clone()),
        ])
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 4]>::try_from(values) {
            Ok([V::Integer(id), label, V::Real(score), V::Blob(bytes)]) => {
                let label = match label {
                    V::Null => None,
                    V::Text(text) => Some(text),
                    _ => return Err(StorageError::invalid_value("label")),
                };
                Ok(Self {
                    id,
                    label,
                    score,
                    bytes,
                })
            }
            _ => Err(StorageError::invalid_value("scalar row")),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Composite {
    pub(crate) tenant: String,
    pub(crate) n: i64,
    pub(crate) value: String,
}
impl StorageRow for Composite {
    const TABLE: &'static str = "composite";
    const COLUMNS: &'static [&'static str] = &["n", "value", "tenant"];
    const KEY_COLUMNS: &'static [&'static str] = &["tenant", "n"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Integer(self.n),
            V::Text(self.value.clone()),
            V::Text(self.tenant.clone()),
        ])
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 3]>::try_from(values) {
            Ok([V::Integer(n), V::Text(value), V::Text(tenant)]) => Ok(Self { tenant, n, value }),
            _ => Err(StorageError::invalid_value("composite row")),
        }
    }
}
pub(crate) const SCHEMA: &str = "CREATE TABLE \"scalar\"\" rows\" (id INTEGER PRIMARY KEY, \"label\"\" value\" TEXT COLLATE NOCASE, score REAL, bytes BLOB); CREATE TABLE composite (n INTEGER, value TEXT, tenant TEXT, PRIMARY KEY(tenant,n));";
pub(crate) fn file() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("typed.sqlite");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(SCHEMA)
        .unwrap();
    (dir, path)
}
pub(crate) fn scalar(id: i64, label: Option<&str>) -> Scalar {
    Scalar {
        id,
        label: label.map(str::to_owned),
        score: 1.25,
        bytes: vec![0, 255],
    }
}

pub(crate) fn open(
    path: impl AsRef<std::path::Path>,
) -> Result<crate::SharedDb, sc_storage::StorageError> {
    crate::SharedDb::new(
        path,
        observability(),
        crate::SharedReadPoolConfig::default(),
    )
}

#[cfg(test)]
pub(crate) fn observability() -> std::sync::Arc<dyn crate::SqliteObservability> {
    std::sync::Arc::new(crate::observability::NullSqliteObservability)
}
