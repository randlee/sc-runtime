//! TOML conversion preserves date/time spellings as strings and rejects values
//! which JSON cannot represent, rather than silently turning them into null.
//!
//! The document is read as `toml::de::DeTable`, which keeps each integer as
//! its digits, so every integer in `i64` or `u64` converts exactly.

use std::ops::Range;
use std::path::Path;

use serde_json::Value;
use toml::Spanned;
use toml::de::{DeFloat, DeInteger, DeTable, DeValue};

use crate::ConfigError;

/// A value the parser accepted and JSON cannot hold, with where it is and the
/// innermost table key it is under.
struct Rejected {
    span: Range<usize>,
    message: &'static str,
    key: Option<String>,
}

pub(super) fn parse(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    let input = super::text(path, bytes)?;
    let document = DeTable::parse(input)
        .map_err(|error| located(path, input, error.span(), error.message()))?;
    let span = document.span();
    table(document.into_inner(), span, 0).map_err(|rejected| {
        let message = match &rejected.key {
            Some(key) => format!("key {key:?}: {}", rejected.message),
            None => rejected.message.to_owned(),
        };
        located(path, input, Some(rejected.span), message)
    })
}

fn located(
    path: &Path,
    input: &str,
    span: Option<Range<usize>>,
    message: impl Into<String>,
) -> ConfigError {
    let (line, column) = span
        .and_then(|span| input.get(..span.start))
        .map(super::position)
        .unwrap_or((0, 0));
    ConfigError::Parse {
        path: path.to_owned(),
        line,
        column,
        message: message.into(),
    }
}

fn convert(value: Spanned<DeValue<'_>>, depth: usize) -> Result<Value, Rejected> {
    let span = value.span();
    match value.into_inner() {
        DeValue::String(value) => Ok(value.into_owned().into()),
        DeValue::Integer(value) => integer(&value).ok_or(Rejected {
            span,
            message: "integer is outside the i64 and u64 ranges",
            key: None,
        }),
        DeValue::Boolean(value) => Ok(value.into()),
        DeValue::Float(value) => float(&value).ok_or(Rejected {
            span,
            message: "non-finite numbers cannot be represented in JSON",
            key: None,
        }),
        DeValue::Datetime(value) => Ok(value.to_string().into()),
        DeValue::Array(values) => {
            check_depth(&span, depth)?;
            values
                .into_iter()
                .map(|value| convert(value, depth + 1))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        DeValue::Table(values) => table(values, span, depth),
    }
}

fn table(values: DeTable<'_>, span: Range<usize>, depth: usize) -> Result<Value, Rejected> {
    check_depth(&span, depth)?;
    values
        .into_iter()
        .map(|(key, value)| {
            let key = key.into_inner().into_owned();
            match convert(value, depth + 1) {
                Ok(value) => Ok((key, value)),
                Err(rejected) => Err(Rejected {
                    key: rejected.key.or(Some(key)),
                    ..rejected
                }),
            }
        })
        .collect::<Result<serde_json::Map<_, _>, _>>()
        .map(Value::Object)
}

fn integer(value: &DeInteger<'_>) -> Option<Value> {
    let (digits, radix) = (value.as_str(), value.radix());
    i64::from_str_radix(digits, radix)
        .map(Value::from)
        .or_else(|_| u64::from_str_radix(digits, radix).map(Value::from))
        .ok()
}

/// `None` for `inf`, `nan` and a literal too large for `f64`.
fn float(value: &DeFloat<'_>) -> Option<Value> {
    let value = value.as_str().parse::<f64>().ok()?;
    serde_json::Number::from_f64(value).map(Value::Number)
}

fn check_depth(span: &Range<usize>, depth: usize) -> Result<(), Rejected> {
    if depth >= 64 {
        return Err(Rejected {
            span: span.clone(),
            message: "nesting depth exceeds 64",
            key: None,
        });
    }
    Ok(())
}
