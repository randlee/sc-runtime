use std::collections::BTreeSet;

use schema::{EngineStore, Membership, RowRecord, StoreCode, StoreError, TableName};

/// Tables and columns that exist on only one of the two stores.
///
/// `sqlite_only` names a table stored on SQLite and not on the remote engine.
/// `remote_only` names a table stored on the remote engine and not on SQLite.
/// `column_on_one_side` names `table.column` values that exist on only one
/// side of a shared table. Build it with [`TableFlags::from_membership`] from
/// the schema crate's membership description.
///
/// Payloads stay JSON objects. [`copy_shared_rows`]
/// pass `column_on_one_side` to the consumer [`Rollup`], which decides whether
/// a one-sided column stays in the object. This crate does not parse the
/// payload. [`schema::Membership`] remains the per-engine owner of those
/// names. This list is that membership's SQLite columns followed by the
/// remote engine's columns, without duplicates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableFlags {
    /// Tables stored only in SQLite.
    pub sqlite_only: Vec<String>,
    /// Tables stored only on the layout's remote engine.
    pub remote_only: Vec<String>,
    /// `table.column` names that exist on only one side.
    pub column_on_one_side: Vec<String>,
}

impl TableFlags {
    /// Flags for SQLite paired with `remote_engine`.
    ///
    /// `remote_engine` is the layout's one sqlx engine, `postgres` or `mysql`,
    /// or another engine key the membership file names. A typo or any name
    /// that is not one of those keys fails closed. A known engine that the
    /// file does not list under `only_in` contributes empty one-sided lists.
    /// Sprint `b-8` renders the layout key as a generated constant. Columns
    /// are the SQLite columns followed by that remote engine's columns,
    /// without duplicates. The copy and host-aggregate paths read
    /// `column_on_one_side` and pass it to [`Rollup`].
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Membership`] when `remote_engine` is not a
    /// membership key. The message names the valid keys. Call
    /// [`StoreError::remediation`] for the `membership.toml` rule.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use schema::{EngineMembership, Membership};
    /// use {{project-name | replace: "-", "_"}}_store_adaptor::TableFlags;
    ///
    /// let mut only_in = BTreeMap::new();
    /// only_in.insert(
    ///     "sqlite".to_owned(),
    ///     EngineMembership::new(vec!["local_notes".to_owned()], vec!["widgets.host_id".to_owned()]),
    /// );
    /// only_in.insert(
    ///     "postgres".to_owned(),
    ///     EngineMembership::new(vec!["remote_audit".to_owned()], Vec::new()),
    /// );
    /// let membership = Membership::try_new(vec!["widgets".to_owned()], only_in).expect("membership");
    /// let flags = TableFlags::from_membership(&membership, "postgres").expect("flags");
    /// assert_eq!(flags.sqlite_only, vec!["local_notes".to_owned()]);
    /// assert_eq!(flags.remote_only, vec!["remote_audit".to_owned()]);
    /// assert_eq!(flags.column_on_one_side, vec!["widgets.host_id".to_owned()]);
    /// ```
    pub fn from_membership(
        membership: &Membership,
        remote_engine: &str,
    ) -> Result<Self, StoreError> {
        if !remote_key_allowed(membership, remote_engine) {
            return Err(StoreError::new(
                StoreCode::Membership,
                format!(
                    "remote engine {remote_engine:?} is not a membership key; valid keys are {}",
                    valid_remote_keys(membership)
                ),
            ));
        }
        let sqlite_only = side_tables(membership, "sqlite");
        let remote_only = side_tables(membership, remote_engine);
        let mut column_on_one_side = side_columns(membership, "sqlite");
        push_unique(
            &mut column_on_one_side,
            &side_columns(membership, remote_engine),
        );
        Ok(Self {
            sqlite_only,
            remote_only,
            column_on_one_side,
        })
    }

    /// Rejects a table that membership stores on only one side.
    ///
    /// Shared tables, and names membership does not list, return [`Ok`]. The
    /// store still decides whether it has the table.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::NotFound`] when `table` is sqlite-only or
    /// remote-only. The message names which side stores it. Call
    /// [`StoreError::remediation`] for what to do next: choose a table both
    /// stores share.
    pub fn ensure_shared_table(&self, table: impl AsRef<str>) -> Result<(), StoreError> {
        let table = table.as_ref();
        if lists(&self.sqlite_only, table) {
            return Err(StoreError::new(
                StoreCode::NotFound,
                format!(
                    "table {table} is stored only in SQLite; the copy and host-aggregate paths do not move it"
                ),
            ));
        }
        if lists(&self.remote_only, table) {
            return Err(StoreError::new(
                StoreCode::NotFound,
                format!(
                    "table {table} is stored only on the remote engine; the copy and host-aggregate paths do not move it"
                ),
            ));
        }
        Ok(())
    }
}

/// Consumer mapping from stored rows into the rows written on the other store.
///
/// The consumer owns the implementation. [`copy_shared_rows`] calls it,
/// so one function decides whether a
/// one-sided column is dropped. This crate does not choose how hosts fold
/// into the Postgres or MySQL aggregate.
///
/// The function is total: it returns rows for every input, including an empty
/// host. Aggregation that can fail, and a watermark, are a third adaptor the
/// consumer writes. The trait stays synchronous. The adaptor does not await it.
///
/// This trait is open for extension. A generated project implements it, and a
/// later consumer may implement it too. It is not sealed.
///
/// # Examples
///
/// ```
/// use schema::{RowRecord, TableName};
/// use {{project-name | replace: "-", "_"}}_store_adaptor::Rollup;
///
/// struct CountRows;
///
/// impl Rollup for CountRows {
///     fn rollup(
///         &self,
///         host_rows: &[RowRecord],
///         _one_sided_columns: &[String],
///     ) -> Vec<RowRecord> {
///         let table = host_rows
///             .first()
///             .map(|row| row.table.clone())
///             .unwrap_or_else(TableName::widgets);
///         let count = host_rows.len().to_string();
///         let mut payload = vec![b'{'];
///         payload.extend_from_slice(b"\"rows\":");
///         payload.extend_from_slice(count.as_bytes());
///         payload.push(b'}');
///         vec![RowRecord { table, payload }]
///     }
/// }
///
/// let rows = [RowRecord {
///     table: TableName::widgets(),
///     payload: br#"{"id":"w1"}"#.to_vec(),
/// }];
/// let rolled = CountRows.rollup(&rows, &["widgets.host_id".to_owned()]);
/// assert_eq!(rolled.len(), 1);
/// assert_eq!(rolled[0].payload, br#"{"rows":1}"#);
/// ```
pub trait Rollup {
    /// Maps `host_rows` into the rows written to the destination.
    ///
    /// `one_sided_columns` is [`TableFlags::column_on_one_side`] for this
    /// pairing. Each name is `table.column`. The implementation may use that
    /// list to drop a field, or ignore it and return the rows unchanged.
    /// Each returned [`RowRecord::table`] should be the table the adaptor
    /// writes. The adaptor does not rewrite it.
    ///
    /// This function does not return [`Result`]. A failure inside a rollup is
    /// outside this pattern.
    fn rollup(&self, host_rows: &[RowRecord], one_sided_columns: &[String]) -> Vec<RowRecord>;
}

/// Copies a table that [`TableFlags`] says exists on both stores.
///
/// This is the copy pattern: a local SQLite database with the remote schema.
/// One-sided tables stay where membership put them. The function reads the
/// whole table, passes the rows and `flags.column_on_one_side` to `rollup`,
/// and writes what `rollup` returns. A repeated call replaces each copied
/// identity (ADR-RUN-0307). This function does not clear the
/// destination.
///
/// # Errors
///
/// Returns [`StoreCode::NotFound`] from [`TableFlags::ensure_shared_table`]
/// when `table` is sqlite-only or remote-only, before either store is called.
/// Otherwise returns the source read error or the destination write error.
/// [`Rollup::rollup`] does not fail.
///
/// # Examples
///
/// ```
/// use schema::StoreCode;
/// use {{project-name | replace: "-", "_"}}_store_adaptor::TableFlags;
///
/// let flags = TableFlags {
///     sqlite_only: vec!["local_notes".to_owned()],
///     remote_only: vec!["remote_audit".to_owned()],
///     column_on_one_side: vec!["widgets.host_id".to_owned()],
/// };
/// assert!(flags.ensure_shared_table("widgets").is_ok());
/// let err = flags.ensure_shared_table("local_notes").expect_err("sqlite only");
/// assert_eq!(err.code, StoreCode::NotFound);
/// assert!(!err.code.remediation().is_empty());
/// ```
pub async fn copy_shared_rows<S, D, U>(
    source: &S,
    dest: &D,
    table: &TableName,
    flags: &TableFlags,
    rollup: &U,
) -> Result<(), StoreError>
where
    S: EngineStore,
    D: EngineStore,
    U: Rollup,
{
    flags.ensure_shared_table(table)?;
    let rows = source.read_rows(table).await?;
    let moved = rollup.rollup(&rows, &flags.column_on_one_side);
    dest.write_rows(table, &moved).await
}

fn side_tables(membership: &Membership, engine: &str) -> Vec<String> {
    membership
        .only_in()
        .get(engine)
        .map(|side| side.tables().to_vec())
        .unwrap_or_default()
}

fn side_columns(membership: &Membership, engine: &str) -> Vec<String> {
    membership
        .only_in()
        .get(engine)
        .map(|side| side.columns().to_vec())
        .unwrap_or_default()
}

fn push_unique(names: &mut Vec<String>, extra: &[String]) {
    for name in extra {
        if !lists(names, name) {
            names.push(name.clone());
        }
    }
}

fn remote_key_allowed(membership: &Membership, remote_engine: &str) -> bool {
    if remote_engine == "sqlite" {
        return false;
    }
    remote_engine == "postgres"
        || remote_engine == "mysql"
        || membership.engines().any(|engine| engine == remote_engine)
}

fn valid_remote_keys(membership: &Membership) -> String {
    let mut keys = BTreeSet::from(["postgres", "mysql"]);
    for engine in membership.engines() {
        if engine != "sqlite" {
            keys.insert(engine);
        }
    }
    keys.into_iter().collect::<Vec<_>>().join(", ")
}

fn lists(names: &[String], table: &str) -> bool {
    names.iter().any(|name| name == table)
}

/// Deletes a remote copy before the SQLite source, allowing a retry if SQLite fails.
///
/// The remote delete may report an already-missing row. The returned flag is
/// from SQLite, which remains the read source. There is no cross-store transaction.
///
/// # Errors
///
/// Returns the first store failure; SQLite is not attempted if remote deletion fails.
pub async fn delete_paired<R, S>(remote: R, sqlite: S) -> Result<bool, StoreError>
where
    R: std::future::Future<Output = Result<bool, StoreError>>,
    S: std::future::Future<Output = Result<bool, StoreError>>,
{
    remote.await?;
    sqlite.await
}
