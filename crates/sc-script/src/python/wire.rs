//! JSON-RPC 2.0 message shapes of the worker protocol (see the module docs of
//! [`crate::python`] for the contract).

use crate::endpoint::ScriptSource;
use crate::error::ScriptError;
use serde_json::{Map, Value, json};

/// The longest line accepted from a worker; a longer one kills the worker.
pub(super) const MAX_LINE: usize = 16 * 1024 * 1024;

const PARSE_ERROR: i64 = -32700;
const INVALID_PARAMS: i64 = -32602;
const SERVER_ERROR: i64 = -32000;
const ACCESS_DENIED: i64 = -32001;
const CONFIG_DENIED: i64 = -32002;
const NOT_FOUND: i64 = -32004;
const STORAGE: i64 = -32005;

/// A failure object a worker reported for the `run` request.
#[derive(Debug)]
pub(super) struct WireError {
    pub message: String,
    pub data: Option<Value>,
}

/// One message from a worker.
#[derive(Debug)]
pub(super) enum Incoming {
    /// A host call that expects a reply.
    Call {
        id: Value,
        method: String,
        params: Value,
    },
    /// A notification (no reply).
    Notify { method: String, params: Value },
    /// The outcome of the `run` request.
    Done {
        id: Value,
        outcome: Result<Value, WireError>,
    },
}

pub(super) fn hex(hash: &[u8; 32]) -> String {
    use std::fmt::Write;
    hash.iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// The `run` request for one call.
pub(super) fn run_request(id: u64, endpoint: &str, source: &ScriptSource, input: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "run",
        "params": {
            "endpoint": endpoint,
            "source": {
                "path": source.path.to_string_lossy(),
                "hash": hex(&source.hash),
                "text": source.text,
            },
            "input": input,
        },
    })
}

/// A successful reply to a host call.
pub(super) fn ok_reply(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// A failed reply to a host call; `data.kind` names the [`ScriptError`] variant.
pub(super) fn err_reply(id: Value, error: &ScriptError) -> Value {
    let (code, kind, mut data) = match error {
        ScriptError::AccessDenied { operation } => (
            ACCESS_DENIED,
            "access_denied",
            json!({"operation": operation}),
        ),
        ScriptError::ConfigDenied { key, access } => (
            CONFIG_DENIED,
            "config_denied",
            json!({"key": key, "access": format!("{access:?}")}),
        ),
        ScriptError::InvalidArgument { .. } => (INVALID_PARAMS, "invalid_argument", json!({})),
        ScriptError::NotFound { what, name } => {
            (NOT_FOUND, "not_found", json!({"what": what, "name": name}))
        }
        ScriptError::Storage(_) => (STORAGE, "storage", json!({})),
        ScriptError::Host { .. } => (SERVER_ERROR, "host", json!({})),
        _ => (SERVER_ERROR, "other", json!({})),
    };
    if let Some(map) = data.as_object_mut() {
        map.insert("kind".to_owned(), Value::from(kind));
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": error.to_string(), "data": data},
    })
}

/// One JSON line, newline included.
pub(super) fn line(message: &Value) -> Vec<u8> {
    let mut bytes = message.to_string().into_bytes();
    bytes.push(b'\n');
    bytes
}

/// Parses one line from a worker.
pub(super) fn parse(line: &[u8]) -> Result<Incoming, String> {
    let value: Value =
        serde_json::from_slice(line).map_err(|e| format!("invalid JSON ({PARSE_ERROR}): {e}"))?;
    let Value::Object(mut object) = value else {
        return Err("message is not a JSON object".to_owned());
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err("missing `\"jsonrpc\": \"2.0\"`".to_owned());
    }
    let id = object.remove("id").filter(|id| !id.is_null());
    if let Some(method) = object.remove("method") {
        let Value::String(method) = method else {
            return Err("`method` is not a string".to_owned());
        };
        let params = object
            .remove("params")
            .unwrap_or_else(|| Value::Object(Map::new()));
        return Ok(match id {
            Some(id) => Incoming::Call { id, method, params },
            None => Incoming::Notify { method, params },
        });
    }
    let id = id.ok_or("response without an `id`")?;
    if let Some(error) = object.remove("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unspecified worker error")
            .to_owned();
        let data = error.get("data").cloned();
        return Ok(Incoming::Done {
            id,
            outcome: Err(WireError { message, data }),
        });
    }
    match object.remove("result") {
        Some(result) => Ok(Incoming::Done {
            id,
            outcome: Ok(result),
        }),
        None => Err("response has neither `result` nor `error`".to_owned()),
    }
}
