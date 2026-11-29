//! TOML conversion preserves date/time spellings as strings and rejects values
//! which JSON cannot represent, rather than silently turning them into null.

use std::path::Path;

use serde_json::Value;

use crate::ConfigError;

pub(super) fn parse(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    let input = super::text(path, bytes)?;
    let value = toml::from_str::<toml::Value>(input).map_err(|error| {
        let (line, column) = error
            .span()
            .and_then(|span| input.get(..span.start))
            .map(|prefix| {
                (
                    prefix.bytes().filter(|byte| *byte == b'\n').count() + 1,
                    prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
                )
            })
            .unwrap_or((0, 0));
        ConfigError::Parse {
            path: path.to_owned(),
            line,
            column,
            message: error.message().to_owned(),
        }
    })?;
    convert(path, value, 0)
}

fn convert(path: &Path, value: toml::Value, depth: usize) -> Result<Value, ConfigError> {
    match value {
        toml::Value::String(value) => Ok(value.into()),
        toml::Value::Integer(value) => Ok(value.into()),
        toml::Value::Boolean(value) => Ok(value.into()),
        toml::Value::Float(value) => serde_json::Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| {
                super::failure(path, "non-finite numbers cannot be represented in JSON")
            }),
        toml::Value::Datetime(value) => Ok(value.to_string().into()),
        toml::Value::Array(values) => {
            check_depth(path, depth)?;
            values
                .into_iter()
                .map(|value| convert(path, value, depth + 1))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        toml::Value::Table(values) => {
            check_depth(path, depth)?;
            values
                .into_iter()
                .map(|(key, value)| convert(path, value, depth + 1).map(|value| (key, value)))
                .collect::<Result<serde_json::Map<_, _>, _>>()
                .map(Value::Object)
        }
    }
}

fn check_depth(path: &Path, depth: usize) -> Result<(), ConfigError> {
    if depth >= 64 {
        return Err(super::failure(path, "nesting depth exceeds 64"));
    }
    Ok(())
}
