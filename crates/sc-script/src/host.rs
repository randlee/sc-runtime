//! The host-call vocabulary: the `ScriptHost` trait a consumer implements and
//! the `GuardedHost` wrapper that enforces access before a call reaches it.
//!
//! A script reaches the world through nine calls: `store_get`, `store_select`
//! and `store_count` (typed reads on a named store), `query` (a named read
//! query), `transaction` (one atomic list of typed CRUD and named write query
//! steps), `config_get`, `config_set`, `log` and `trace_context`. Monty scripts
//! call them as host functions of those names; the Python bridge carries the
//! same names over JSON-RPC, so both script kinds share [`GuardedHost::dispatch`].
//!
//! No storage transaction spans a script call (REQ-STO-0104 reruns closures):
//! reads, logging and config run outside the one `transaction` call (R1, R20).

use crate::error::ScriptError;
use sc_command::AccessMode;
use sc_command::observability::{CanonicalLog, event};
use sc_observability_types::{CorrelationId, Level, TraceContext};
use sc_storage::{Dir, Filter, Query, StorageValue};
use serde::Deserialize;
use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One row as column name to value.
pub type Row = BTreeMap<String, StorageValue>;

/// The config access level of a script endpoint (REQ-SCR-0003).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfigAccess {
    /// No config reads or writes. The default.
    #[default]
    None,
    /// Config reads.
    Read,
    /// Config reads and writes, when the call's access mode is also read-write.
    ReadWrite,
}

/// A typed read on a named store, allowed in every access mode.
#[derive(Clone, Debug)]
pub enum ReadOp {
    /// One row by its full key.
    Get {
        /// Table name.
        table: String,
        /// Key values in declared key order.
        key: Vec<StorageValue>,
    },
    /// Rows matching a query.
    Select {
        /// Table name.
        table: String,
        /// Filter, order and page.
        query: Query,
    },
    /// The number of rows matching a filter.
    Count {
        /// Table name.
        table: String,
        /// Filter.
        filter: Filter,
    },
}

/// The result of a [`ReadOp`].
#[derive(Clone, Debug, PartialEq)]
pub enum ReadReply {
    /// Result of `Get`.
    Row(Option<Row>),
    /// Result of `Select`.
    Rows(Vec<Row>),
    /// Result of `Count`.
    Count(u64),
}

/// One step of an atomic `transaction` call: typed CRUD writes and named
/// WRITE queries only. Reads run outside the transaction (R20).
#[derive(Clone, Debug)]
pub enum Step {
    /// Insert a row; a missing single integer key is generated.
    Insert {
        /// Table name.
        table: String,
        /// The row.
        row: Row,
    },
    /// Insert or replace a row by key (the update of CRUD).
    Upsert {
        /// Table name.
        table: String,
        /// The row.
        row: Row,
    },
    /// Delete one row by key.
    Delete {
        /// Table name.
        table: String,
        /// Key values in declared key order.
        key: Vec<StorageValue>,
    },
    /// Delete every row matching a filter.
    DeleteWhere {
        /// Table name.
        table: String,
        /// Filter.
        filter: Filter,
    },
    /// Run a named write query written in the store's engine SQL (R2).
    Query {
        /// Query name.
        name: String,
        /// Parameters, passed through untouched.
        params: Value,
    },
}

/// The result of one [`Step`], in step order.
#[derive(Clone, Debug, PartialEq)]
pub enum StepOutcome {
    /// Key of the inserted row.
    Inserted(Vec<StorageValue>),
    /// The upsert completed.
    Upserted,
    /// Whether the delete found a row.
    Deleted(bool),
    /// Rows removed by `DeleteWhere`.
    DeletedWhere(u64),
    /// The named query's result.
    Query(Value),
}

/// A config value and whether it is secret.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigEntry {
    /// The value.
    pub value: Value,
    /// Secret values are returned only to endpoints that opted in.
    pub secret: bool,
}

/// What the caller of an endpoint supplies: correlation for logs and spans.
#[derive(Clone, Debug, Default)]
pub struct CallInfo {
    /// The request id every log record of the call carries (REQ-SCR-0004).
    pub request_id: Option<CorrelationId>,
    /// The caller's trace context, carried for a later OpenTelemetry phase.
    pub trace: Option<TraceContext>,
}

/// Everything the host needs to know about the running call.
#[derive(Clone, Debug)]
pub struct CallContext {
    /// Endpoint name.
    pub endpoint: &'static str,
    /// Request id of the call.
    pub request_id: Option<CorrelationId>,
    /// Trace context of the call.
    pub trace: Option<TraceContext>,
    /// The endpoint's access mode.
    pub access: AccessMode,
    /// The endpoint's config access level.
    pub config: ConfigAccess,
    /// Whether the endpoint opted in to secret config values.
    pub secrets: bool,
}

/// The consumer-implemented side of every host call.
///
/// Implementations may assume the access mode, config level and secrets opt-in
/// were already enforced by [`GuardedHost`]; they must still open only read
/// transactions for calls whose `ctx.access` is read-only (defence in depth).
/// `transaction` runs all steps in one rerunnable storage transaction and
/// commits only if every step succeeds.
#[async_trait::async_trait]
pub trait ScriptHost: Send + Sync {
    /// Runs a typed read on the named store.
    async fn read(
        &self,
        ctx: &CallContext,
        store: &str,
        op: ReadOp,
    ) -> Result<ReadReply, ScriptError>;

    /// Runs a named read query on the named store, outside any transaction.
    async fn query(
        &self,
        ctx: &CallContext,
        store: &str,
        name: &str,
        params: &Value,
    ) -> Result<Value, ScriptError>;

    /// Runs all steps in one atomic transaction on the named store.
    async fn transaction(
        &self,
        ctx: &CallContext,
        store: &str,
        steps: Vec<Step>,
    ) -> Result<Vec<StepOutcome>, ScriptError>;

    /// Reads a config key; `None` when unset.
    async fn config_get(
        &self,
        ctx: &CallContext,
        key: &str,
    ) -> Result<Option<ConfigEntry>, ScriptError>;

    /// Accepts a config write the wrapper allowed; the host persists it so a
    /// later `config_get` of the key, by any endpoint, sees it (R17).
    async fn config_set(
        &self,
        ctx: &CallContext,
        key: &str,
        value: Value,
    ) -> Result<(), ScriptError>;

    /// Writes one script log line; see [`log_event`] for the canonical record.
    async fn log(
        &self,
        ctx: &CallContext,
        level: Level,
        message: &str,
        fields: Map<String, Value>,
    ) -> Result<(), ScriptError>;
}

/// Builds the canonical log record of a script log call and emits it.
///
/// The record carries the call's request id and trace context. Host
/// implementations call this with their `CanonicalLog` port.
///
/// # Errors
/// [`ScriptError::Host`] if the event is invalid or the receiver rejects it.
pub fn log_event(
    log: &dyn CanonicalLog,
    ctx: &CallContext,
    level: Level,
    message: &str,
    mut fields: Map<String, Value>,
) -> Result<(), ScriptError> {
    let host = |message: &str| ScriptError::Host {
        message: message.to_owned(),
    };
    let mut record = event(
        log.service_name().clone(),
        "script",
        "log",
        level,
        None,
        None,
    )
    .ok_or_else(|| host("invalid script log event"))?;
    record.message = Some(message.to_owned());
    record.request_id.clone_from(&ctx.request_id);
    record.trace.clone_from(&ctx.trace);
    fields.insert("endpoint".into(), Value::from(ctx.endpoint));
    record.fields = fields;
    log.emit(record).map_err(|error| ScriptError::Host {
        message: format!("log rejected: {error}"),
    })
}

/// The method names of the host-call vocabulary, shared by both script kinds.
pub const METHODS: [&str; 9] = [
    "store_get",
    "store_select",
    "store_count",
    "query",
    "transaction",
    "config_get",
    "config_set",
    "log",
    "trace_context",
];

/// A [`ScriptHost`] for one call, enforcing access mode, config level and the
/// secrets opt-in (REQ-SCR-0003, REQ-SCR-0011).
///
/// A `read-only` call gets [`ScriptError::AccessDenied`] on every write, so a
/// script cannot bypass the mode whichever kind it is.
#[derive(Clone)]
pub struct GuardedHost {
    host: Arc<dyn ScriptHost>,
    ctx: CallContext,
}

impl std::fmt::Debug for GuardedHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuardedHost")
            .field("ctx", &self.ctx)
            .finish_non_exhaustive()
    }
}

impl GuardedHost {
    /// Wraps `host` for the call described by `ctx`.
    pub fn new(host: Arc<dyn ScriptHost>, ctx: CallContext) -> Self {
        Self { host, ctx }
    }

    /// The call context.
    pub fn context(&self) -> &CallContext {
        &self.ctx
    }

    /// Typed read; allowed in every mode.
    ///
    /// # Errors
    /// Whatever the host returns.
    pub async fn read(&self, store: &str, op: ReadOp) -> Result<ReadReply, ScriptError> {
        self.host.read(&self.ctx, store, op).await
    }

    /// Named read query; allowed in every mode.
    ///
    /// # Errors
    /// Whatever the host returns.
    pub async fn query(
        &self,
        store: &str,
        name: &str,
        params: &Value,
    ) -> Result<Value, ScriptError> {
        self.host.query(&self.ctx, store, name, params).await
    }

    /// Atomic write transaction.
    ///
    /// # Errors
    /// [`ScriptError::AccessDenied`] for a `read-only` call, else the host's.
    pub async fn transaction(
        &self,
        store: &str,
        steps: Vec<Step>,
    ) -> Result<Vec<StepOutcome>, ScriptError> {
        self.require_write("transaction")?;
        self.host.transaction(&self.ctx, store, steps).await
    }

    /// Config read; a secret value is withheld (`None`) without the opt-in.
    ///
    /// # Errors
    /// [`ScriptError::ConfigDenied`] at config access `none`, else the host's.
    pub async fn config_get(&self, key: &str) -> Result<Option<Value>, ScriptError> {
        if self.ctx.config == ConfigAccess::None {
            return Err(self.config_denied(key));
        }
        let entry = self.host.config_get(&self.ctx, key).await?;
        Ok(entry
            .filter(|entry| !entry.secret || self.ctx.secrets)
            .map(|entry| entry.value))
    }

    /// Config write handed to the host.
    ///
    /// # Errors
    /// [`ScriptError::AccessDenied`] for a `read-only` call;
    /// [`ScriptError::ConfigDenied`] below config access `read-write`.
    pub async fn config_set(&self, key: &str, value: Value) -> Result<(), ScriptError> {
        self.require_write("config_set")?;
        if self.ctx.config != ConfigAccess::ReadWrite {
            return Err(self.config_denied(key));
        }
        self.host.config_set(&self.ctx, key, value).await
    }

    /// Script log line with the call's request id and trace context.
    ///
    /// # Errors
    /// Whatever the host returns.
    pub async fn log(
        &self,
        level: Level,
        message: &str,
        fields: Map<String, Value>,
    ) -> Result<(), ScriptError> {
        self.host.log(&self.ctx, level, message, fields).await
    }

    /// The call's request id and trace ids as a JSON object.
    pub fn trace_context(&self) -> Value {
        let trace = self.ctx.trace.as_ref();
        serde_json::json!({
            "request_id": self.ctx.request_id.as_ref().map(AsRef::<str>::as_ref),
            "trace_id": trace.map(|t| AsRef::<str>::as_ref(&t.trace_id)),
            "span_id": trace.map(|t| AsRef::<str>::as_ref(&t.span_id)),
            "parent_span_id": trace
                .and_then(|t| t.parent_span_id.as_ref())
                .map(AsRef::<str>::as_ref),
        })
    }

    /// Runs one call of the vocabulary from its JSON form; the entry point for
    /// Monty host functions and the Python bridge alike.
    ///
    /// # Errors
    /// [`ScriptError::InvalidArgument`] for an unknown method or malformed
    /// parameters, else the typed call's errors.
    pub async fn dispatch(&self, method: &str, params: Value) -> Result<Value, ScriptError> {
        match method {
            "store_get" => {
                let p: GetParams = parse(params)?;
                let key = p.key.iter().map(storage_value).collect::<Result<_, _>>()?;
                let reply = self
                    .read(
                        &p.store,
                        ReadOp::Get {
                            table: p.table,
                            key,
                        },
                    )
                    .await?;
                Ok(reply_json(&reply))
            }
            "store_select" => {
                let p: SelectParams = parse(params)?;
                let query = query(p.filter, p.order, p.limit, p.offset)?;
                let reply = self
                    .read(
                        &p.store,
                        ReadOp::Select {
                            table: p.table,
                            query,
                        },
                    )
                    .await?;
                Ok(reply_json(&reply))
            }
            "store_count" => {
                let p: CountParams = parse(params)?;
                let filter = filter(p.filter)?;
                let reply = self
                    .read(
                        &p.store,
                        ReadOp::Count {
                            table: p.table,
                            filter,
                        },
                    )
                    .await?;
                Ok(reply_json(&reply))
            }
            "query" => {
                let p: QueryParams = parse(params)?;
                self.query(&p.store, &p.name, &p.params).await
            }
            "transaction" => {
                let p: TransactionParams = parse(params)?;
                let steps = p.steps.into_iter().map(step).collect::<Result<_, _>>()?;
                let outcomes = self.transaction(&p.store, steps).await?;
                Ok(Value::Array(outcomes.iter().map(outcome_json).collect()))
            }
            "config_get" => {
                let p: ConfigGetParams = parse(params)?;
                Ok(self.config_get(&p.key).await?.unwrap_or(Value::Null))
            }
            "config_set" => {
                let p: ConfigSetParams = parse(params)?;
                self.config_set(&p.key, p.value).await.map(|()| Value::Null)
            }
            "log" => {
                let p: LogParams = parse(params)?;
                let level = level(&p.level)?;
                self.log(level, &p.message, p.fields)
                    .await
                    .map(|()| Value::Null)
            }
            "trace_context" => Ok(self.trace_context()),
            other => Err(ScriptError::invalid(format!(
                "unknown host method `{other}`"
            ))),
        }
    }

    fn require_write(&self, operation: &str) -> Result<(), ScriptError> {
        match self.ctx.access {
            AccessMode::ReadWrite => Ok(()),
            AccessMode::ReadOnly => Err(ScriptError::AccessDenied {
                operation: operation.to_owned(),
            }),
        }
    }

    fn config_denied(&self, key: &str) -> ScriptError {
        ScriptError::ConfigDenied {
            key: key.to_owned(),
            access: self.ctx.config,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetParams {
    store: String,
    table: String,
    key: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SelectParams {
    store: String,
    table: String,
    #[serde(default)]
    filter: Vec<TermWire>,
    #[serde(default)]
    order: Vec<(String, String)>,
    limit: Option<u64>,
    #[serde(default)]
    offset: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CountParams {
    store: String,
    table: String,
    #[serde(default)]
    filter: Vec<TermWire>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryParams {
    store: String,
    name: String,
    #[serde(default)]
    params: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TransactionParams {
    store: String,
    steps: Vec<StepWire>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigGetParams {
    key: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigSetParams {
    key: String,
    value: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogParams {
    #[serde(default = "default_level")]
    level: String,
    message: String,
    #[serde(default)]
    fields: Map<String, Value>,
}
fn default_level() -> String {
    "info".to_owned()
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TermWire {
    col: String,
    op: String,
    #[serde(default)]
    value: Value,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum StepWire {
    Insert {
        table: String,
        row: Map<String, Value>,
    },
    Upsert {
        table: String,
        row: Map<String, Value>,
    },
    Delete {
        table: String,
        key: Vec<Value>,
    },
    DeleteWhere {
        table: String,
        #[serde(default)]
        filter: Vec<TermWire>,
    },
    Query {
        name: String,
        #[serde(default)]
        params: Value,
    },
}

fn parse<T: for<'de> Deserialize<'de>>(params: Value) -> Result<T, ScriptError> {
    serde_json::from_value(params).map_err(|error| ScriptError::invalid(error.to_string()))
}

fn level(name: &str) -> Result<Level, ScriptError> {
    Ok(match name {
        "trace" => Level::Trace,
        "debug" => Level::Debug,
        "info" => Level::Info,
        "warn" | "warning" => Level::Warn,
        "error" => Level::Error,
        other => return Err(ScriptError::invalid(format!("unknown log level `{other}`"))),
    })
}

/// JSON to a storage value: null, bool (as 0/1), integer, real, text, or an
/// array of bytes (a blob).
fn storage_value(value: &Value) -> Result<StorageValue, ScriptError> {
    Ok(match value {
        Value::Null => StorageValue::Null,
        Value::Bool(flag) => StorageValue::Integer(i64::from(*flag)),
        Value::Number(number) => match (number.as_i64(), number.is_u64(), number.as_f64()) {
            (Some(int), _, _) => StorageValue::Integer(int),
            (None, true, _) => return Err(ScriptError::invalid("integer exceeds i64")),
            (None, false, Some(real)) => StorageValue::Real(real),
            (None, false, None) => return Err(ScriptError::invalid("unrepresentable number")),
        },
        Value::String(text) => StorageValue::Text(text.clone()),
        Value::Array(items) => StorageValue::Blob(
            items
                .iter()
                .map(|item| {
                    item.as_u64()
                        .and_then(|byte| u8::try_from(byte).ok())
                        .ok_or_else(|| ScriptError::invalid("blob must be an array of bytes"))
                })
                .collect::<Result<_, _>>()?,
        ),
        Value::Object(_) => return Err(ScriptError::invalid("objects are not storage values")),
    })
}

fn storage_json(value: &StorageValue) -> Value {
    match value {
        StorageValue::Integer(int) => Value::from(*int),
        StorageValue::Real(real) => Number::from_f64(*real).map_or(Value::Null, Value::Number),
        StorageValue::Text(text) => Value::String(text.clone()),
        StorageValue::Blob(bytes) => Value::from(bytes.clone()),
        _ => Value::Null,
    }
}

/// JSON object to a row.
pub(crate) fn row(map: &Map<String, Value>) -> Result<Row, ScriptError> {
    map.iter()
        .map(|(column, value)| Ok((column.clone(), storage_value(value)?)))
        .collect()
}

fn row_json(row: &Row) -> Value {
    Value::Object(
        row.iter()
            .map(|(column, value)| (column.clone(), storage_json(value)))
            .collect(),
    )
}

fn filter(terms: Vec<TermWire>) -> Result<Filter, ScriptError> {
    terms.into_iter().try_fold(Filter::all(), |filter, term| {
        let scalar = || storage_value(&term.value);
        Ok(match term.op.as_str() {
            "eq" => filter.eq(&term.col, scalar()?),
            "ne" => filter.ne(&term.col, scalar()?),
            "lt" => filter.lt(&term.col, scalar()?),
            "le" => filter.le(&term.col, scalar()?),
            "gt" => filter.gt(&term.col, scalar()?),
            "ge" => filter.ge(&term.col, scalar()?),
            "like" => filter.like(&term.col, scalar()?),
            "in" => {
                let values = term
                    .value
                    .as_array()
                    .ok_or_else(|| ScriptError::invalid("`in` takes an array"))?;
                filter.r#in(
                    &term.col,
                    values.iter().map(storage_value).collect::<Result<_, _>>()?,
                )
            }
            "is_null" => filter.is_null(&term.col),
            "is_not_null" => filter.is_not_null(&term.col),
            other => {
                return Err(ScriptError::invalid(format!("unknown filter op `{other}`")));
            }
        })
    })
}

fn query(
    terms: Vec<TermWire>,
    order: Vec<(String, String)>,
    limit: Option<u64>,
    offset: u64,
) -> Result<Query, ScriptError> {
    let mut query = Query::new(filter(terms)?).offset(offset);
    if let Some(limit) = limit {
        query = query.limit(limit);
    }
    for (column, dir) in order {
        let dir = match dir.as_str() {
            "asc" => Dir::Asc,
            "desc" => Dir::Desc,
            other => return Err(ScriptError::invalid(format!("unknown direction `{other}`"))),
        };
        query = query.order(&column, dir);
    }
    Ok(query)
}

fn step(wire: StepWire) -> Result<Step, ScriptError> {
    Ok(match wire {
        StepWire::Insert { table, row: map } => Step::Insert {
            table,
            row: row(&map)?,
        },
        StepWire::Upsert { table, row: map } => Step::Upsert {
            table,
            row: row(&map)?,
        },
        StepWire::Delete { table, key } => Step::Delete {
            table,
            key: key.iter().map(storage_value).collect::<Result<_, _>>()?,
        },
        StepWire::DeleteWhere {
            table,
            filter: terms,
        } => Step::DeleteWhere {
            table,
            filter: filter(terms)?,
        },
        StepWire::Query { name, params } => Step::Query { name, params },
    })
}

fn reply_json(reply: &ReadReply) -> Value {
    match reply {
        ReadReply::Row(row) => row.as_ref().map_or(Value::Null, row_json),
        ReadReply::Rows(rows) => Value::Array(rows.iter().map(row_json).collect()),
        ReadReply::Count(count) => Value::from(*count),
    }
}

fn outcome_json(outcome: &StepOutcome) -> Value {
    use serde_json::json;
    match outcome {
        StepOutcome::Inserted(key) => {
            json!({"op": "insert", "key": key.iter().map(storage_json).collect::<Vec<_>>()})
        }
        StepOutcome::Upserted => json!({"op": "upsert"}),
        StepOutcome::Deleted(found) => json!({"op": "delete", "deleted": found}),
        StepOutcome::DeletedWhere(count) => json!({"op": "delete_where", "count": count}),
        StepOutcome::Query(result) => json!({"op": "query", "result": result}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn storage_values_round_trip_through_json() {
        for value in [
            json!(null),
            json!(7),
            json!(1.5),
            json!("x"),
            json!([1, 255]),
        ] {
            assert_eq!(storage_json(&storage_value(&value).unwrap()), value);
        }
        assert_eq!(
            storage_value(&json!(true)).unwrap(),
            StorageValue::Integer(1)
        );
        assert!(storage_value(&json!(u64::MAX)).is_err());
        assert!(storage_value(&json!([256])).is_err());
        assert!(storage_value(&json!({"a": 1})).is_err());
    }

    #[test]
    fn filter_and_order_reject_unknown_names() {
        let term = |op: &str| TermWire {
            col: "a".into(),
            op: op.into(),
            value: json!(1),
        };
        assert!(filter(vec![term("eq"), term("ge")]).is_ok());
        assert!(filter(vec![term("near")]).is_err());
        assert!(query(vec![], vec![("a".into(), "up".into())], None, 0).is_err());
        assert!(level("loud").is_err());
    }
}
