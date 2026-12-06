//! Phase-h revision 3 storage contract; exactly one mode per build.
#![forbid(unsafe_code)]
#[cfg(all(feature = "async", feature = "sync"))]
compile_error!("select only one sc-storage mode: async or sync");
mod error;
mod query;
mod value;
pub use error::{StorageError, StorageErrorKind};
pub use query::{Dir, Filter, Query};
pub use value::StorageValue;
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
#[cfg(all(feature = "sync", not(feature = "async")))]
mod sync;
#[cfg(all(feature = "sync", not(feature = "async")))]
pub use sync::{Reader, Transactional, Tx, Writer};
