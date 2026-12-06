//! Engine-neutral row storage, query values and checked row descriptions.
//!
//! Consumers define [`StorageRow`]; database adapters implement `Storage`.
//! The default `async` feature exposes Send futures.

mod error;
mod query;
mod row;
mod transaction;
mod value;

pub use error::{StorageError, StorageErrorKind};
pub use query::{Condition, Filter, FilterOperator, Order};
#[cfg(any(
    test,
    all(feature = "conformance", any(feature = "async", feature = "blocking"))
))]
pub(crate) use row::key_values;
pub use row::{StorageRow, validate_key, validate_row_type};
pub use transaction::{RowDescription, TransactionMode, TransactionSpec};
pub use value::StorageValue;

#[cfg(feature = "async")]
mod async_impl;
#[cfg(feature = "async")]
pub use async_impl::Storage;
#[cfg(feature = "async")]
pub use async_impl::StorageQuery;
#[cfg(feature = "async")]
pub use async_impl::{AtomicStorage, Transaction, TransactionDriver, TransactionFuture};
#[cfg(feature = "blocking")]
pub mod blocking;
#[cfg(feature = "conformance")]
pub mod conformance;

#[cfg(test)]
extern crate self as sc_storage;
#[cfg(test)]
mod test_contract;
