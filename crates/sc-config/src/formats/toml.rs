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
use crate::constants::MAX_NESTING_DEPTH;

fn text<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, ConfigError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| super::failure(path, 0, 0, error.to_string()))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// A value the parser accepted and JSON cannot hold, with where it is.
struct Rejected {
    span: Range<usize>,
    message: String,
}

pub(super) fn parse(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    let input = text(path, bytes)?;
    let document = DeTable::parse(input)
        .map_err(|error| located(path, input, error.span(), error.message()))?;
    let span = document.span();
    table(document.into_inner(), span, 0)
        .map_err(|rejected| located(path, input, Some(rejected.span), rejected.message))
}

fn located(
    path: &Path,
    input: &str,
    span: Option<Range<usize>>,
    message: impl Into<String>,
) -> ConfigError {
    let (line, column) = span
        .and_then(|span| input.get(..span.start))
        .map(|prefix| {
            (
                prefix.bytes().filter(|byte| *byte == b'\n').count() + 1,
                prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
            )
        })
        .unwrap_or((0, 0));
    super::failure(path, line, column, message)
}

fn convert(value: Spanned<DeValue<'_>>, depth: usize) -> Result<Value, Rejected> {
    let span = value.span();
    match value.into_inner() {
        DeValue::String(value) => Ok(value.into_owned().into()),
        DeValue::Integer(value) => integer(&value).ok_or(Rejected {
            span,
            message: "integer is outside the i64 and u64 ranges".to_owned(),
        }),
        DeValue::Boolean(value) => Ok(value.into()),
        DeValue::Float(value) => float(&value).ok_or(Rejected {
            span,
            message: "non-finite numbers cannot be represented in JSON".to_owned(),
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
            convert(value, depth + 1).map(|value| (key.into_inner().into_owned(), value))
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
    if depth >= MAX_NESTING_DEPTH {
        return Err(Rejected {
            span: span.clone(),
            message: format!("nesting depth exceeds {MAX_NESTING_DEPTH}"),
        });
    }
    Ok(())
}
