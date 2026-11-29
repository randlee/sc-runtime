//! Budgeted YAML parsing followed by iterative, exact JSON conversion.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};
use serde_saphyr::granit_parser::{Event, Parser, ScalarStyle, Tag};

use crate::ConfigError;

pub(super) fn parse(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    let input = super::text(path, bytes)?;
    let options = options();
    // Enforce document/alias/expanded-depth budgets and duplicate/merge policy
    // before conversion. IgnoredAny avoids a second recursive value allocation.
    serde_saphyr::from_str_with_options::<serde::de::IgnoredAny>(input, options)
        .map_err(|error| parser_error(path, error))?;
    convert(path, input)
}

fn options() -> serde_saphyr::Options {
    serde_saphyr::options! {
        budget: serde_saphyr::budget! { max_aliases: 64, max_depth: 64, max_documents: 1 },
        strict_booleans: true,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
        merge_keys: serde_saphyr::MergeKeyPolicy::Error,
        reject_unsupported_tags: true,
        non_finite_float_policy: serde_saphyr::NonFiniteFloatPolicy::Reject,
    }
}

fn parser_error(path: &Path, error: serde_saphyr::Error) -> ConfigError {
    let (line, column) = error
        .location()
        .map(|loc| (loc.line() as usize, loc.column() as usize))
        .unwrap_or((0, 0));
    ConfigError::Parse {
        path: path.to_owned(),
        line,
        column,
        message: error.to_string(),
    }
}

// Retain a collection's anchor until it closes. Aliases copy only fully built
// values, with expansion and depth already bounded by the serde-saphyr Budget.
struct Frame {
    anchor: usize,
    value: Value,
    key: Option<String>,
}

fn convert(path: &Path, input: &str) -> Result<Value, ConfigError> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut anchors = BTreeMap::new();
    let mut root = None;
    for event in Parser::new_from_str(input) {
        let (event, span) = event.map_err(|error| super::failure(path, error.to_string()))?;
        let fail = |message: &str| ConfigError::Parse {
            path: path.to_owned(),
            line: span.start.line(),
            column: span.start.col() + 1,
            message: message.to_owned(),
        };
        if let Some(tag) = event.tag()
            && !tag.is_yaml_core_schema()
        {
            return Err(fail("only YAML core-schema tags are allowed"));
        }
        let (anchor, value) = match event {
            Event::SequenceStart(_, anchor, _) => {
                frames.push(Frame {
                    anchor,
                    value: Value::Array(Vec::new()),
                    key: None,
                });
                continue;
            }
            Event::MappingStart(_, anchor, _) => {
                frames.push(Frame {
                    anchor,
                    value: Value::Object(Map::new()),
                    key: None,
                });
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let Some(frame) = frames.pop() else {
                    return Err(fail("unmatched collection end"));
                };
                (frame.anchor, frame.value)
            }
            Event::Scalar(raw, style, anchor, tag) => {
                if frames.is_empty() && span.start == span.end {
                    return Err(fail("exactly one nonempty YAML document is required"));
                }
                let value =
                    scalar(&raw, style, tag.as_deref()).map_err(|message| fail(&message))?;
                (anchor, value)
            }
            Event::Alias(anchor) => {
                let Some(value) = anchors.get(&anchor).cloned() else {
                    return Err(fail("recursive or unknown YAML alias"));
                };
                (0, value)
            }
            _ => continue,
        };
        if anchor != 0 {
            anchors.insert(anchor, value.clone());
        }
        insert(&mut frames, &mut root, value).map_err(fail)?;
    }
    root.ok_or_else(|| super::failure(path, "exactly one nonempty YAML document is required"))
}

fn insert(
    frames: &mut [Frame],
    root: &mut Option<Value>,
    value: Value,
) -> Result<(), &'static str> {
    let Some(frame) = frames.last_mut() else {
        *root = Some(value);
        return Ok(());
    };
    match &mut frame.value {
        Value::Array(values) => values.push(value),
        Value::Object(values) => match frame.key.take() {
            Some(key) => {
                if values.insert(key, value).is_some() {
                    return Err("duplicate mapping key");
                }
            }
            None => {
                let Value::String(key) = value else {
                    return Err("mapping keys must be strings");
                };
                if key == "<<" {
                    return Err("YAML merge keys are not allowed");
                }
                frame.key = Some(key);
            }
        },
        _ => return Err("invalid collection"),
    }
    Ok(())
}

fn scalar(raw: &str, style: ScalarStyle, tag: Option<&Tag>) -> Result<Value, String> {
    let tagged = |suffix| tag.is_some_and(|tag| tag.is_yaml_core_schema_tag(suffix));
    if tagged("str") || (tag.is_none() && style != ScalarStyle::Plain) {
        return Ok(raw.into());
    }
    if tagged("int") || (tag.is_none() && integer(raw).is_some()) {
        return integer(raw)
            .flatten()
            .ok_or_else(|| "integer is outside i64 and u64 or is invalid".to_owned());
    }
    // Scalar conversion stays with serde-saphyr's schema and explicit tag
    // validation. The bounded single-scalar parse cannot recurse through files.
    let input = if let Some(tag) = tag {
        format!(
            "!<{}{}> {}",
            tag.handle(),
            tag.suffix(),
            serde_json::to_string(raw).map_err(|e| e.to_string())?
        )
    } else {
        raw.to_owned()
    };
    let value: Value = serde_saphyr::from_str_with_options(&input, options())
        .map_err(|error| error.to_string())?;
    Ok(value)
}

/// Recognize core integer spellings before untyped inference can round a large
/// integer to f64 or parse a leading-zero decimal as a float.
fn integer(raw: &str) -> Option<Option<Value>> {
    let (negative, unsigned) = match raw.strip_prefix('-') {
        Some(unsigned) => (true, unsigned),
        None => (false, raw.strip_prefix('+').unwrap_or(raw)),
    };
    let (radix, digits) = if let Some(digits) = unsigned.strip_prefix("0x") {
        (16, digits)
    } else if let Some(digits) = unsigned.strip_prefix("0o") {
        (8, digits)
    } else {
        (10, unsigned)
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let magnitude = u64::from_str_radix(digits, radix).ok();
    let value = if negative {
        magnitude
            .and_then(|n| i64::try_from(-i128::from(n)).ok())
            .map(Value::from)
    } else {
        magnitude.map(Value::from)
    };
    Some(value)
}
