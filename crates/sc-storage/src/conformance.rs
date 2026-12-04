//! Row types used by the transaction conformance suite.
use crate::{StorageError, StorageRow, StorageValue as V};

#[cfg(feature = "async")]
pub use crate::async_impl::conformance::*;

/// Suite row with one key column, a text, a nullable integer and a real.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Key column.
    pub id: i64,
    /// Text column, never null.
    pub label: String,
    /// Integer column that may be null.
    pub score: Option<i64>,
    /// Real column, never null.
    pub ratio: f64,
}

impl StorageRow for Item {
    const TABLE: &'static str = "conformance_items";
    const COLUMNS: &'static [&'static str] = &["id", "label", "score", "ratio"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Integer(self.id),
            V::Text(self.label.clone()),
            self.score.map_or(V::Null, V::Integer),
            V::Real(self.ratio),
        ])
    }

    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 4]>::try_from(values) {
            Ok([V::Integer(id), V::Text(label), score, V::Real(ratio)]) => {
                let score = match score {
                    V::Null => None,
                    V::Integer(score) => Some(score),
                    _ => return Err(undecodable()),
                };
                Ok(Self {
                    id,
                    label,
                    score,
                    ratio,
                })
            }
            _ => Err(undecodable()),
        }
    }
}

/// Suite row with a two-column key and a blob.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    /// First key column.
    pub tenant: String,
    /// Second key column.
    pub sequence: i64,
    /// Blob column, never null.
    pub payload: Vec<u8>,
}

impl StorageRow for Pair {
    const TABLE: &'static str = "conformance_pairs";
    const COLUMNS: &'static [&'static str] = &["tenant", "sequence", "payload"];
    const KEY_COLUMNS: &'static [&'static str] = &["tenant", "sequence"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Text(self.tenant.clone()),
            V::Integer(self.sequence),
            V::Blob(self.payload.clone()),
        ])
    }

    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 3]>::try_from(values) {
            Ok([V::Text(tenant), V::Integer(sequence), V::Blob(payload)]) => Ok(Self {
                tenant,
                sequence,
                payload,
            }),
            _ => Err(undecodable()),
        }
    }
}

fn undecodable() -> StorageError {
    StorageError::invalid(
        "STO.INVALID_VALUE",
        "stored values do not form the conformance row",
    )
}

#[cfg(feature = "async")]
pub(crate) mod fixtures {
    use super::Item;
    use crate::{Order, StorageError};
    pub(crate) fn item(id: i64, label: &str, score: Option<i64>) -> Item {
        Item {
            id,
            label: label.into(),
            score,
            ratio: 0.5,
        }
    }
    pub(crate) fn by(column: &str, descending: bool) -> Result<Order, StorageError> {
        Order::new::<Item>(column, descending)
    }
}
