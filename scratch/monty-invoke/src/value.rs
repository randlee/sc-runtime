//! JSON boundary adapted from sc-cron/src/monty_host.rs at f7712de.
use monty_types::{MontyObject, ObjectRef};
use sc_invoke::{ErrorKind, InvokeError};
use serde_json::{Map, Number, Value};

pub(crate) fn into_monty(value: &Value) -> MontyObject {
    match value {
        Value::Null => MontyObject::none(),
        Value::Bool(value) => MontyObject::bool(*value),
        Value::Number(value) => {
            if let Some(value) = value.as_i64() {
                MontyObject::int(value)
            } else if let Some(value) = value.as_u64() {
                MontyObject::bigint(value.into())
            } else {
                MontyObject::float(value.as_f64().expect("JSON number"))
            }
        }
        Value::String(value) => MontyObject::string(value.clone()),
        Value::Array(values) => MontyObject::list(values.iter().map(into_monty)),
        Value::Object(values) => MontyObject::dict(
            values
                .iter()
                .map(|(key, value)| (MontyObject::string(key.clone()), into_monty(value))),
        ),
    }
}
pub(crate) fn into_json(value: ObjectRef<'_>) -> Result<Value, InvokeError> {
    let invalid = || super::error(ErrorKind::BadOutput { line: 1 }, "Monty value is not JSON");
    match value.type_name() {
        "NoneType" => Ok(Value::Null),
        "bool" => Ok(Value::Bool(value.as_bool().ok_or_else(invalid)?)),
        "int" => {
            if let Some(value) = value.as_int() {
                return Ok(Value::Number(value.into()));
            }
            let unsigned = value.to_string().parse::<u64>().map_err(|_| invalid())?;
            Ok(Value::Number(unsigned.into()))
        }
        "float" => Ok(Value::Number(
            Number::from_f64(value.as_float().ok_or_else(invalid)?).ok_or_else(invalid)?,
        )),
        "str" => Ok(Value::String(
            value.as_str().ok_or_else(invalid)?.to_owned(),
        )),
        "list" => value
            .items()
            .ok_or_else(invalid)?
            .into_iter()
            .map(into_json)
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        "dict" => {
            let mut map = Map::new();
            for (key, item) in value.pairs().ok_or_else(invalid)? {
                map.insert(
                    key.as_str().ok_or_else(invalid)?.to_owned(),
                    into_json(item)?,
                );
            }
            Ok(Value::Object(map))
        }
        _ => Err(invalid()),
    }
}
