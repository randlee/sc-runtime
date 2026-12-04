//! Engine-neutral row storage, query values and checked row descriptions.
//!
//! Consumers define [`StorageRow`]; database adapters implement `Storage`.
//! The default `async` feature exposes Send futures. The `blocking` feature
//! exposes an independent synchronous contract under `blocking`.

mod error;
mod query;
mod row;
mod schema;
#[cfg(any(feature = "async", feature = "blocking"))]
mod schema_path;
mod transaction;
mod value;

pub use error::{StorageError, StorageErrorKind};
pub use query::{Condition, Filter, FilterOperator, Order};
pub use row::{StorageRow, key_values, validate_key, validate_row_type};
pub use schema::{SchemaSpec, StorageEngine, UpgradeStep};
pub use transaction::{RowDescription, TransactionMode, TransactionSpec};
pub use value::StorageValue;

#[cfg(feature = "async")]
mod async_impl;
#[cfg(feature = "async")]
pub use async_impl::Storage;
#[cfg(feature = "async")]
pub use async_impl::{AtomicStorage, Transaction, TransactionDriver, TransactionFuture};
#[cfg(feature = "blocking")]
pub mod blocking;
#[cfg(feature = "conformance")]
pub mod conformance;

#[cfg(feature = "async")]
pub use async_impl::{SchemaDriver, register_schema, schema_version};
