//! Pooled SQL storage adapters.
#[cfg(any(feature = "postgres", feature = "mysql"))]
mod error;
#[cfg(any(feature = "postgres", feature = "mysql"))]
mod pool;
#[cfg(feature = "postgres")]
mod postgres;
#[cfg(feature = "mysql")]
mod schema_mysql;
#[cfg(feature = "postgres")]
mod schema_postgres;
#[cfg(any(feature = "postgres", feature = "mysql"))]
mod shared;
#[cfg(feature = "postgres")]
pub use pool::{PostgresDatabase, PostgresOpenOptions};

#[cfg(feature = "mysql")]
mod mysql;
#[cfg(feature = "mysql")]
pub use pool::{MySqlDatabase, MySqlOpenOptions};
