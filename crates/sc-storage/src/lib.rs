//! Phase-h revision 3 storage contract; async and sync storage ports.
#![forbid(unsafe_code)]
use sc_lint_attributes::sc_lint;
mod error;
mod query;
mod value;
pub use error::{StorageError, StorageErrorKind};
pub use query::{Dir, Filter, Query};
pub use value::StorageValue;
#[sc_lint(record("REQ-STO-0002"))]
pub trait StorageRow: Sized + Send + Sync + 'static {
    const TABLE: &'static str;
    const COLUMNS: &'static [&'static str];
    const KEY_COLUMNS: &'static [&'static str];
    const GENERATED_KEY: bool = false;
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError>;
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError>;
}
#[cfg(feature = "async")]
#[path = "async/mod.rs"]
mod asynchronous;
#[cfg(feature = "async")]
pub use asynchronous::{Reader, Transactional, Tx, Writer};
#[cfg(feature = "sync")]
pub mod sync;
#[cfg(all(feature = "sync", not(feature = "async")))]
pub use sync::{Reader, Transactional, Tx, Writer};

#[cfg(any(test, feature = "conformance"))]
pub mod conformance;
