//! An in-memory [`ScriptHost`] and the shared case table for endpoint tests.
//!
//! A contract test written against [`MemoryHost`] runs unchanged whether the
//! endpoint is a script or a Rust function (REQ-SCR-0010). Named queries are
//! written in each engine's SQL in the consumer's store crate, so the memory
//! host cannot run them: tests stub their results with
//! [`MemoryHost::stub_query`], and [`case_table`] leaves them out (R2). The
//! Python fake host runs the same table.

use crate::error::ScriptError;
use crate::host::{
    CallContext, ConfigEntry, GuardedHost, ReadOp, ReadReply, Row, ScriptHost, Step, StepOutcome,
    log_event,
};
use sc_command::observability::{CanonicalLog, RecordingCanonicalLog};
use sc_observability_types::{Level, LogEvent, ServiceName};
use sc_storage::{Dir, Filter, Op, StorageError, StorageErrorKind, StorageValue};
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Clone, Debug)]
struct Table {
    key: Vec<String>,
    rows: Vec<Row>,
    next_id: i64,
}

type Tables = BTreeMap<String, BTreeMap<String, Table>>;

#[derive(Debug, Default)]
struct State {
    stores: Tables,
    queries: BTreeMap<(String, String), Value>,
    config: BTreeMap<String, ConfigEntry>,
}

/// A [`ScriptHost`] that keeps stores, config and log records in memory.
///
/// Transactions are atomic: steps run on a copy of the store that replaces it
/// only if every step succeeds.
#[derive(Clone, Debug)]
pub struct MemoryHost {
    state: Arc<Mutex<State>>,
    log: Arc<RecordingCanonicalLog>,
}

impl Default for MemoryHost {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryHost {
    /// An empty host.
    ///
    /// # Panics
    /// Never in practice: the fixed service name is valid.
    pub fn new() -> Self {
        let service = ServiceName::new("sc-script-testing").expect("valid fixed service name");
        Self {
            state: Arc::default(),
            log: Arc::new(RecordingCanonicalLog::new(service)),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds a table to a store, keyed by `key` columns in order.
    #[must_use]
    pub fn table(self, store: &str, table: &str, key: &[&str]) -> Self {
        self.state()
            .stores
            .entry(store.to_owned())
            .or_default()
            .insert(
                table.to_owned(),
                Table {
                    key: key.iter().map(|&column| column.to_owned()).collect(),
                    rows: Vec::new(),
                    next_id: 1,
                },
            );
        self
    }

    /// Stubs the result of a named query on a store.
    #[must_use]
    pub fn stub_query(self, store: &str, name: &str, result: Value) -> Self {
        self.state()
            .queries
            .insert((store.to_owned(), name.to_owned()), result);
        self
    }

    /// Sets a config value.
    #[must_use]
    pub fn config(self, key: &str, value: Value) -> Self {
        self.set_entry(key, value, false)
    }

    /// Sets a secret config value.
    #[must_use]
    pub fn secret(self, key: &str, value: Value) -> Self {
        self.set_entry(key, value, true)
    }

    fn set_entry(self, key: &str, value: Value, secret: bool) -> Self {
        self.state()
            .config
            .insert(key.to_owned(), ConfigEntry { value, secret });
        self
    }

    /// The rows of a table, in insertion order.
    pub fn rows(&self, store: &str, table: &str) -> Vec<Row> {
        self.state()
            .stores
            .get(store)
            .and_then(|tables| tables.get(table))
            .map(|table| table.rows.clone())
            .unwrap_or_default()
    }

    /// A config value, secret or not.
    pub fn config_value(&self, key: &str) -> Option<Value> {
        self.state()
            .config
            .get(key)
            .map(|entry| entry.value.clone())
    }

    /// The canonical log records written so far.
    pub fn events(&self) -> Vec<LogEvent> {
        self.log.events()
    }
}

fn not_found(what: &'static str, name: &str) -> ScriptError {
    ScriptError::NotFound {
        what,
        name: name.to_owned(),
    }
}

fn table<'a>(
    tables: &'a mut BTreeMap<String, Table>,
    name: &str,
) -> Result<&'a mut Table, ScriptError> {
    tables.get_mut(name).ok_or_else(|| not_found("table", name))
}

fn store<'a>(
    stores: &'a mut Tables,
    name: &str,
) -> Result<&'a mut BTreeMap<String, Table>, ScriptError> {
    stores.get_mut(name).ok_or_else(|| not_found("store", name))
}

fn compare(left: &StorageValue, right: &StorageValue) -> Option<Ordering> {
    use StorageValue::{Blob, Integer, Real, Text};
    match (left, right) {
        (Integer(a), Integer(b)) => Some(a.cmp(b)),
        (Real(a), Real(b)) => a.partial_cmp(b),
        #[expect(
            clippy::cast_precision_loss,
            reason = "mixed comparison in a test host"
        )]
        (Integer(a), Real(b)) => (*a as f64).partial_cmp(b),
        #[expect(
            clippy::cast_precision_loss,
            reason = "mixed comparison in a test host"
        )]
        (Real(a), Integer(b)) => a.partial_cmp(&(*b as f64)),
        (Text(a), Text(b)) => Some(a.cmp(b)),
        (Blob(a), Blob(b)) => Some(a.cmp(b)),
        _ => None,
    }
}

/// SQL `LIKE` with `%` only.
fn like(text: &str, pattern: &str) -> bool {
    match pattern.split_once('%') {
        None => text == pattern,
        Some((head, rest)) => text.strip_prefix(head).is_some_and(|tail| {
            (0..=tail.len()).any(|at| tail.is_char_boundary(at) && like(&tail[at..], rest))
        }),
    }
}

fn matches(row: &Row, filter: &Filter) -> bool {
    filter.terms().all(|(column, op, values)| {
        let value = row.get(column).unwrap_or(&StorageValue::Null);
        let first = values.first().unwrap_or(&StorageValue::Null);
        let ordering = compare(value, first);
        match op {
            Op::Eq => ordering == Some(Ordering::Equal),
            Op::Ne => ordering.is_some_and(Ordering::is_ne),
            Op::Lt => ordering == Some(Ordering::Less),
            Op::Le => ordering.is_some_and(Ordering::is_le),
            Op::Gt => ordering == Some(Ordering::Greater),
            Op::Ge => ordering.is_some_and(Ordering::is_ge),
            Op::In => values
                .iter()
                .any(|candidate| compare(value, candidate) == Some(Ordering::Equal)),
            Op::Like => matches!((value, first), (StorageValue::Text(t), StorageValue::Text(p)) if like(t, p)),
            Op::IsNull => matches!(value, StorageValue::Null),
            Op::IsNotNull => !matches!(value, StorageValue::Null),
        }
    })
}

impl Table {
    fn key_of(&self, row: &Row) -> Vec<StorageValue> {
        self.key
            .iter()
            .map(|column| row.get(column).cloned().unwrap_or(StorageValue::Null))
            .collect()
    }

    fn position(&self, key: &[StorageValue]) -> Result<Option<usize>, ScriptError> {
        if key.len() != self.key.len() || key.contains(&StorageValue::Null) {
            return Err(ScriptError::invalid("invalid key width or NULL part"));
        }
        Ok(self.rows.iter().position(|row| self.key_of(row) == key))
    }

    /// Fills a missing single integer key and checks every key part is present.
    fn complete(&mut self, mut row: Row) -> Result<Row, ScriptError> {
        if let [column] = self.key.as_slice()
            && matches!(row.get(column), None | Some(StorageValue::Null))
        {
            row.insert(column.clone(), StorageValue::Integer(self.next_id));
        }
        if let [column] = self.key.as_slice()
            && let Some(StorageValue::Integer(id)) = row.get(column)
        {
            self.next_id = self.next_id.max(id.saturating_add(1));
        }
        if self.key_of(&row).contains(&StorageValue::Null) {
            return Err(ScriptError::invalid("row is missing a key column"));
        }
        Ok(row)
    }
}

fn apply(
    tables: &mut BTreeMap<String, Table>,
    queries: &BTreeMap<(String, String), Value>,
    store_name: &str,
    step: Step,
) -> Result<StepOutcome, ScriptError> {
    match step {
        Step::Insert { table: name, row } => {
            let table = table(tables, &name)?;
            let row = table.complete(row)?;
            let key = table.key_of(&row);
            if table.position(&key)?.is_some() {
                return Err(StorageError::new(
                    StorageErrorKind::Constraint,
                    "STO.CONSTRAINT",
                    "duplicate key",
                    false,
                    "use upsert to replace a row",
                )
                .into());
            }
            table.rows.push(row);
            Ok(StepOutcome::Inserted(key))
        }
        Step::Upsert { table: name, row } => {
            let table = table(tables, &name)?;
            let row = table.complete(row)?;
            match table.position(&table.key_of(&row))? {
                Some(at) => table.rows[at] = row,
                None => table.rows.push(row),
            }
            Ok(StepOutcome::Upserted)
        }
        Step::Delete { table: name, key } => {
            let table = table(tables, &name)?;
            let found = table.position(&key)?;
            if let Some(at) = found {
                table.rows.remove(at);
            }
            Ok(StepOutcome::Deleted(found.is_some()))
        }
        Step::DeleteWhere {
            table: name,
            filter,
        } => {
            let table = table(tables, &name)?;
            let before = table.rows.len();
            table.rows.retain(|row| !matches(row, &filter));
            Ok(StepOutcome::DeletedWhere(
                (before - table.rows.len()) as u64,
            ))
        }
        Step::Query { name, .. } => queries
            .get(&(store_name.to_owned(), name.clone()))
            .cloned()
            .map(StepOutcome::Query)
            .ok_or_else(|| not_found("query", &name)),
    }
}

#[async_trait::async_trait]
impl ScriptHost for MemoryHost {
    async fn read(
        &self,
        _ctx: &CallContext,
        store_name: &str,
        op: ReadOp,
    ) -> Result<ReadReply, ScriptError> {
        let mut state = self.state();
        let tables = store(&mut state.stores, store_name)?;
        match op {
            ReadOp::Get { table: name, key } => {
                let table = table(tables, &name)?;
                let at = table.position(&key)?;
                Ok(ReadReply::Row(at.map(|at| table.rows[at].clone())))
            }
            ReadOp::Select { table: name, query } => {
                let table = table(tables, &name)?;
                let mut rows: Vec<Row> = table
                    .rows
                    .iter()
                    .filter(|row| matches(row, query.filter()))
                    .cloned()
                    .collect();
                rows.sort_by(|a, b| {
                    query
                        .ordering()
                        .iter()
                        .fold(Ordering::Equal, |acc, (column, dir)| {
                            let (a, b) = (a.get(column), b.get(column));
                            let order = a
                                .zip(b)
                                .and_then(|(a, b)| compare(a, b))
                                .unwrap_or(Ordering::Equal);
                            acc.then(match dir {
                                Dir::Asc => order,
                                Dir::Desc => order.reverse(),
                            })
                        })
                });
                let (limit, offset) = query.page();
                let rows = rows
                    .into_iter()
                    .skip(usize::try_from(offset).unwrap_or(usize::MAX));
                let rows = match limit {
                    Some(limit) => rows
                        .take(usize::try_from(limit).unwrap_or(usize::MAX))
                        .collect(),
                    None => rows.collect(),
                };
                Ok(ReadReply::Rows(rows))
            }
            ReadOp::Count {
                table: name,
                filter,
            } => {
                let table = table(tables, &name)?;
                let count = table
                    .rows
                    .iter()
                    .filter(|row| matches(row, &filter))
                    .count();
                Ok(ReadReply::Count(count as u64))
            }
        }
    }

    async fn query(
        &self,
        _ctx: &CallContext,
        store_name: &str,
        name: &str,
        _params: &Value,
    ) -> Result<Value, ScriptError> {
        self.state()
            .queries
            .get(&(store_name.to_owned(), name.to_owned()))
            .cloned()
            .ok_or_else(|| not_found("query", name))
    }

    async fn transaction(
        &self,
        _ctx: &CallContext,
        store_name: &str,
        steps: Vec<Step>,
    ) -> Result<Vec<StepOutcome>, ScriptError> {
        let mut state = self.state();
        let queries = state.queries.clone();
        let tables = store(&mut state.stores, store_name)?;
        // Work on a copy; it replaces the store only if every step succeeds.
        let mut scratch = tables.clone();
        let outcomes = steps
            .into_iter()
            .map(|step| apply(&mut scratch, &queries, store_name, step))
            .collect::<Result<Vec<_>, _>>()?;
        *tables = scratch;
        Ok(outcomes)
    }

    async fn config_get(
        &self,
        _ctx: &CallContext,
        key: &str,
    ) -> Result<Option<ConfigEntry>, ScriptError> {
        Ok(self.state().config.get(key).cloned())
    }

    async fn config_set(
        &self,
        _ctx: &CallContext,
        key: &str,
        value: Value,
    ) -> Result<(), ScriptError> {
        self.state().config.insert(
            key.to_owned(),
            ConfigEntry {
                value,
                secret: false,
            },
        );
        Ok(())
    }

    async fn log(
        &self,
        ctx: &CallContext,
        level: Level,
        message: &str,
        fields: Map<String, Value>,
    ) -> Result<(), ScriptError> {
        log_event(&*self.log as &dyn CanonicalLog, ctx, level, message, fields)
    }
}

/// One step of the shared case table: a host call and its expected JSON reply.
#[derive(Clone, Debug)]
pub struct Case {
    /// Case name.
    pub name: &'static str,
    /// Host method, one of [`crate::host::METHODS`].
    pub method: &'static str,
    /// Call parameters.
    pub params: Value,
    /// The expected reply.
    pub expect: Value,
}

/// A host holding what [`case_table`] expects: store `main` with table
/// `widgets` (key `id`) and config `greeting`.
pub fn case_host() -> MemoryHost {
    MemoryHost::new()
        .table("main", "widgets", &["id"])
        .config("greeting", json!("hello"))
}

/// The shared case table, in order; each case sees the effects of the earlier
/// ones. It holds no named-query case (R2). Run it with [`run_cases`].
pub fn case_table() -> Vec<Case> {
    let write = |name, steps: Value, expect: Value| Case {
        name,
        method: "transaction",
        params: json!({"store": "main", "steps": steps}),
        expect,
    };
    let get = |name, id, expect: Value| Case {
        name,
        method: "store_get",
        params: json!({"store": "main", "table": "widgets", "key": [id]}),
        expect,
    };
    let count = |name, expect| Case {
        name,
        method: "store_count",
        params: json!({"store": "main", "table": "widgets"}),
        expect: json!(expect),
    };
    vec![
        write(
            "insert generates a key",
            json!([{"op": "insert", "table": "widgets", "row": {"name": "gear", "qty": 3}}]),
            json!([{"op": "insert", "key": [1]}]),
        ),
        get(
            "get reads the row",
            1,
            json!({"id": 1, "name": "gear", "qty": 3}),
        ),
        write(
            "second insert",
            json!([{"op": "insert", "table": "widgets", "row": {"name": "cog", "qty": 5}}]),
            json!([{"op": "insert", "key": [2]}]),
        ),
        Case {
            name: "select filters and orders",
            method: "store_select",
            params: json!({
                "store": "main", "table": "widgets",
                "filter": [{"col": "qty", "op": "ge", "value": 3}],
                "order": [["qty", "desc"]], "limit": 1,
            }),
            expect: json!([{"id": 2, "name": "cog", "qty": 5}]),
        },
        count("count sees both rows", 2),
        write(
            "upsert updates",
            json!([{"op": "upsert", "table": "widgets", "row": {"id": 1, "name": "gear", "qty": 9}}]),
            json!([{"op": "upsert"}]),
        ),
        get(
            "get sees the update",
            1,
            json!({"id": 1, "name": "gear", "qty": 9}),
        ),
        write(
            "delete removes",
            json!([{"op": "delete", "table": "widgets", "key": [2]}]),
            json!([{"op": "delete", "deleted": true}]),
        ),
        get("get after delete is null", 2, Value::Null),
        count("count sees one row", 1),
        Case {
            name: "config get",
            method: "config_get",
            params: json!({"key": "greeting"}),
            expect: json!("hello"),
        },
        Case {
            name: "config set",
            method: "config_set",
            params: json!({"key": "greeting", "value": "hi"}),
            expect: Value::Null,
        },
        Case {
            name: "config get sees the set",
            method: "config_get",
            params: json!({"key": "greeting"}),
            expect: json!("hi"),
        },
    ]
}

/// Runs `cases` against `host` in order.
///
/// # Errors
/// The name of the first case whose reply differs, with both values.
pub async fn run_cases(host: &GuardedHost, cases: &[Case]) -> Result<(), String> {
    for case in cases {
        let reply = host
            .dispatch(case.method, case.params.clone())
            .await
            .map_err(|error| format!("{}: {error}", case.name))?;
        if reply != case.expect {
            return Err(format!(
                "{}: expected {}, got {reply}",
                case.name, case.expect
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::ConfigAccess;
    use sc_command::AccessMode;

    fn guarded(host: &MemoryHost, access: AccessMode, config: ConfigAccess) -> GuardedHost {
        GuardedHost::new(
            Arc::new(host.clone()),
            CallContext {
                endpoint: "test.case",
                request_id: None,
                trace: None,
                access,
                config,
                secrets: false,
            },
        )
    }

    #[tokio::test]
    async fn the_shared_case_table_passes_on_the_memory_host() {
        let host = case_host();
        let guard = guarded(&host, AccessMode::ReadWrite, ConfigAccess::ReadWrite);
        run_cases(&guard, &case_table()).await.unwrap();
        assert_eq!(host.rows("main", "widgets").len(), 1);
    }

    #[tokio::test]
    async fn a_failed_step_commits_nothing_and_a_stubbed_query_returns_its_stub() {
        let host = case_host().stub_query("main", "bump", json!({"changed": 2}));
        let guard = guarded(&host, AccessMode::ReadWrite, ConfigAccess::None);
        let insert = json!({"op": "insert", "table": "widgets", "row": {"name": "gear"}});
        let ok = guard
            .dispatch(
                "transaction",
                json!({"store": "main", "steps": [insert, {"op": "query", "name": "bump"}]}),
            )
            .await
            .unwrap();
        assert_eq!(ok[1], json!({"op": "query", "result": {"changed": 2}}));
        let failing = guard
            .dispatch(
                "transaction",
                json!({"store": "main", "steps": [insert, {"op": "query", "name": "missing"}]}),
            )
            .await;
        assert!(matches!(
            failing,
            Err(ScriptError::NotFound { what: "query", .. })
        ));
        assert_eq!(host.rows("main", "widgets").len(), 1);
        let duplicate = guard
            .dispatch(
                "transaction",
                json!({"store": "main", "steps": [
                    {"op": "insert", "table": "widgets", "row": {"id": 7}},
                    {"op": "insert", "table": "widgets", "row": {"id": 7}},
                ]}),
            )
            .await;
        assert!(matches!(duplicate, Err(ScriptError::Storage(_))));
        assert_eq!(host.rows("main", "widgets").len(), 1);
    }

    #[test]
    fn like_matches_percent_wildcards() {
        assert!(like("gearbox", "gear%"));
        assert!(like("gearbox", "%box"));
        assert!(like("gearbox", "g%r%x"));
        assert!(!like("gearbox", "cog%"));
        assert!(like("é", "%"));
    }
}
