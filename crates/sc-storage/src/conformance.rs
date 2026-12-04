//! Conformance suite of REQ-STO-0006: the suite's row types, their create
//! statements for each engine, and the generic test functions that an adapter
//! crate calls from its tests.
//!
//! An adapter test creates the two tables from the create statements of its
//! engine through its own path, then calls each function with both tables
//! empty. A function returns a `StorageError` that the storage returned where
//! none was expected, and panics only on a failed assertion.

use crate::{StorageError, StorageRow, StorageValue as V};

#[cfg(feature = "async")]
pub use crate::async_impl::conformance::*;

/// Create statements of the suite's tables for SQLite.
/// The item key check supplies a real engine constraint failure for a negative key.
pub const SQLITE_CREATE_STATEMENTS: &[&str] = &[
    r#"CREATE TABLE "conformance_items" ("id" INTEGER PRIMARY KEY CHECK ("id" >= 0), "label" TEXT NOT NULL, "score" INTEGER, "ratio" REAL NOT NULL)"#,
    r#"CREATE TABLE "conformance_pairs" ("tenant" TEXT NOT NULL, "sequence" INTEGER NOT NULL, "payload" BLOB NOT NULL, PRIMARY KEY ("tenant", "sequence"))"#,
];

/// Create statements of the suite's tables for Postgres.
pub const POSTGRES_CREATE_STATEMENTS: &[&str] = &[
    r#"CREATE TABLE "conformance_items" ("id" BIGINT PRIMARY KEY CHECK ("id" >= 0), "label" TEXT NOT NULL, "score" BIGINT, "ratio" DOUBLE PRECISION NOT NULL)"#,
    r#"CREATE TABLE "conformance_pairs" ("tenant" TEXT NOT NULL, "sequence" BIGINT NOT NULL, "payload" BYTEA NOT NULL, PRIMARY KEY ("tenant", "sequence"))"#,
];

/// Create statements of the suite's tables for MySQL. The text key column is
/// bounded and binary-collated because MySQL keys need both.
pub const MYSQL_CREATE_STATEMENTS: &[&str] = &[
    "CREATE TABLE `conformance_items` (`id` BIGINT PRIMARY KEY CHECK (`id` >= 0), `label` TEXT NOT NULL, `score` BIGINT, `ratio` DOUBLE NOT NULL)",
    "CREATE TABLE `conformance_pairs` (`tenant` VARCHAR(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL, `sequence` BIGINT NOT NULL, `payload` LONGBLOB NOT NULL, PRIMARY KEY (`tenant`, `sequence`))",
];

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

/// Rows, filters and expected results shared by the async and the blocking
/// functions, so both assert the same results for the same stored rows.
#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) mod fixtures {
    use super::Item;
    use crate::{Condition, Filter, FilterOperator as Op, Order, StorageError, StorageValue as V};
    use std::num::NonZeroU32;

    /// A limit above every row count the suite stores.
    pub(crate) const ALL: NonZeroU32 = NonZeroU32::MIN.saturating_add(99);
    /// The limit of the bounded-read test.
    pub(crate) const THREE: NonZeroU32 = NonZeroU32::MIN.saturating_add(2);
    /// Message of the empty-table precondition.
    pub(crate) const NOT_EMPTY: &str = "a conformance function needs its table empty";

    pub(crate) fn item(id: i64, label: &str, score: Option<i64>) -> Item {
        Item {
            id,
            label: label.into(),
            score,
            ratio: 0.5,
        }
    }

    /// Five rows with the scores 10 to 50 and a sixth whose score is null.
    pub(crate) fn scored() -> Vec<Item> {
        vec![
            item(1, "a", Some(10)),
            item(2, "b", Some(20)),
            item(3, "c", Some(30)),
            item(4, "d", Some(40)),
            item(5, "e", Some(50)),
            item(6, "f", None),
        ]
    }

    /// A filter of one condition on the score column of [`Item`].
    pub(crate) fn score_is(operator: Op, scores: &[i64]) -> Result<Filter, StorageError> {
        let values = scores.iter().copied().map(V::Integer).collect();
        Filter::new(vec![Condition::new::<Item>("score", operator, values)?])
    }

    /// One filter per operator with the ids of [`scored`] that meet it, then the
    /// null comparison and the empty `In`, which no row meets.
    pub(crate) fn operator_cases() -> Result<Vec<(Filter, Vec<i64>)>, StorageError> {
        let null = Condition::new::<Item>("score", Op::Eq, vec![V::Null])?;
        Ok(vec![
            (score_is(Op::Eq, &[30])?, vec![3]),
            (score_is(Op::Lt, &[30])?, vec![1, 2]),
            (score_is(Op::Le, &[30])?, vec![1, 2, 3]),
            (score_is(Op::Gt, &[30])?, vec![4, 5]),
            (score_is(Op::Ge, &[30])?, vec![3, 4, 5]),
            (score_is(Op::In, &[10, 50, 99])?, vec![1, 5]),
            (score_is(Op::IsNull, &[])?, vec![6]),
            (score_is(Op::IsNotNull, &[])?, vec![1, 2, 3, 4, 5]),
            (Filter::new(vec![null])?, vec![]),
            (score_is(Op::In, &[])?, vec![]),
        ])
    }

    pub(crate) fn by(column: &str, descending: bool) -> Result<Order, StorageError> {
        Order::new::<Item>(column, descending)
    }

    pub(crate) fn ids(rows: &[Item]) -> Vec<i64> {
        rows.iter().map(|row| row.id).collect()
    }

    pub(crate) fn row_count(ids: &[i64]) -> u64 {
        u64::try_from(ids.len()).unwrap_or(u64::MAX)
    }
}
