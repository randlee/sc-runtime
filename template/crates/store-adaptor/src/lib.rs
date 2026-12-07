//! Copy and host-aggregate paths between a local SQLite store and one remote
//! SQL engine.
//!
//! [`copy_shared_rows`] reads a shared table, applies the consumer's [`Rollup`],
//! and writes the result to the destination. The application schedules calls
//! for copy or host-aggregate use; this crate starts no timer.
//!
//! [`TableFlags`] comes from [`schema::Membership`]. Generation input is the
//! schema crate's `membership.toml`, not an answers-schema property. That file
//! names a sqlite-only table, a remote-only table, and a column that exists on
//! only one side. [`TableFlags::from_membership`] takes the remote engine as a
//! string. A name that is not `postgres`, `mysql`, or an engine key in the
//! file fails closed with [`schema::StoreCode::Membership`]. Sprint `b-8`
//! renders the layout key as a generated constant.
//!
//! Each call moves one whole table through [`copy_shared_rows`], passing
//! [`TableFlags::column_on_one_side`] to the consumer's [`Rollup`]. Calls are
//! bounded by [`schema::MAX_PAIRING_ROWS`] and [`schema::MAX_ROW_PAYLOAD_BYTES`].
//!
//! A repeated call replaces each copied row identity on the destination. It
//! does not insert a second copy of those identities, and it does not keep a
//! watermark. [`schema::EngineStore::write_rows`] upserts the batch and leaves
//! every other identity in the table (ADR-RUN-0307), so a second scheduled run
//! does not return [`schema::StoreCode::Conflict`]. A watermark, or
//! aggregation that can fail, is a third adaptor the consumer writes.
//!
//! The generated two-store layout depends on schema and its selected store
//! crates. This crate contains no engine SQL.
//!
//! # Examples
//!
//! ```
//! use schema::{EngineStore, OpenConfig, RowRecord, StoreError, TableName};
//! use store_adaptor::{Rollup, TableFlags, copy_shared_rows};
//!
//! # struct Memory {
//! #     rows: std::sync::Mutex<Vec<RowRecord>>,
//! # }
//! #
//! # impl EngineStore for Memory {
//! #     fn open(
//! #         cfg: &OpenConfig,
//! #     ) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
//! #         let _ = cfg;
//! #         async { Ok(Self { rows: std::sync::Mutex::new(Vec::new()) }) }
//! #     }
//! #
//! #     fn read_rows(
//! #         &self,
//! #         table: &schema::TableName,
//! #     ) -> impl std::future::Future<Output = Result<Vec<RowRecord>, StoreError>> + Send {
//! #         let rows = self
//! #             .rows
//! #             .lock()
//! #             .expect("rows")
//! #             .iter()
//! #             .filter(|row| &row.table == table)
//! #             .cloned()
//! #             .collect();
//! #         async move { Ok(rows) }
//! #     }
//! #
//! #     fn write_rows(
//! #         &self,
//! #         table: &schema::TableName,
//! #         rows: &[RowRecord],
//! #     ) -> impl std::future::Future<Output = Result<(), StoreError>> + Send {
//! #         let copied: Vec<_> = rows
//! #             .iter()
//! #             .map(|row| RowRecord {
//! #                 table: table.clone(),
//! #                 payload: row.payload.clone(),
//! #             })
//! #             .collect();
//! #         self.rows.lock().expect("rows").extend(copied);
//! #         async move { Ok(()) }
//! #     }
//! # }
//! #
//! # struct CountHost;
//! #
//! # impl Rollup for CountHost {
//! #     fn rollup(
//! #         &self,
//! #         host_rows: &[RowRecord],
//! #         _one_sided_columns: &[String],
//! #     ) -> Vec<RowRecord> {
//! #         let count = host_rows.len().to_string();
//! #         let mut payload = vec![b'{'];
//! #         payload.extend_from_slice(b"\"rows\":");
//! #         payload.extend_from_slice(count.as_bytes());
//! #         payload.push(b'}');
//! #         vec![RowRecord {
//! #             table: TableName::widgets(),
//! #             payload,
//! #         }]
//! #     }
//! # }
//! #
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> Result<(), StoreError> {
//! let flags = TableFlags {
//!     sqlite_only: vec!["local_notes".to_owned()],
//!     remote_only: vec!["remote_audit".to_owned()],
//!     column_on_one_side: vec!["widgets.host_id".to_owned()],
//! };
//! let local = Memory {
//!     rows: std::sync::Mutex::new(vec![RowRecord {
//!         table: TableName::widgets(),
//!         payload: br#"{"id":"w1","name":"bolt"}"#.to_vec(),
//!     }]),
//! };
//! let remote = Memory {
//!     rows: std::sync::Mutex::new(Vec::new()),
//! };
//! copy_shared_rows(&local, &remote, &schema::TableName::widgets(), &flags, &CountHost).await?;
//! # Ok(())
//! # }
//! ```

include!("shared.rs");
{% if db == "sqlite-postgres" or db == "sqlite-mysql" %}
#[path = "../../schema/tests/common/membership_toml.rs"]
mod membership_toml;
include!("membership.rs");
include!("engine.rs");
include!("layout_tests.rs");
{% endif %}
