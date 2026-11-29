//! Budgeted YAML parsing followed by iterative, exact JSON conversion.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};
use serde_saphyr::granit_parser::{Event, Parser, ScalarStyle, Tag};

use crate::ConfigError;

pub(super) fn parse(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    let input = super::text(path, bytes)?;
    let mut budget = serde_saphyr::Budget::default();
    budget.max_aliases = 64;
    budget.max_depth = 64;
    budget.max_documents = 1;
    let report = serde_saphyr::budget::check_yaml_budget(
        input,
        budget.clone(),
        serde_saphyr::budget::EnforcingPolicy::AllContent,
    )
    .map_err(|error| scan_error(path, error))?;
    if let Some(breach) = &report.breached {
        return Err(super::failure(path, limit(breach, &budget)));
    }
    convert(path, input, &budget, &report)
}

/// Names the limit a file broke. The scan reports no position for it.
fn limit(breach: &serde_saphyr::budget::BudgetBreach, budget: &serde_saphyr::Budget) -> String {
    use serde_saphyr::budget::BudgetBreach as Breach;
    match breach {
        Breach::Depth { .. } => format!("nesting depth exceeds {}", budget.max_depth),
        Breach::Aliases { .. } => format!("YAML alias count exceeds {}", budget.max_aliases),
        Breach::Documents { .. } => {
            format!("YAML document count exceeds {}", budget.max_documents)
        }
        Breach::Anchors { .. } => format!("YAML anchor count exceeds {}", budget.max_anchors),
        Breach::Nodes { .. } => format!("YAML node count exceeds {}", budget.max_nodes),
        Breach::Events { .. } => format!("YAML event count exceeds {}", budget.max_events),
        Breach::ScalarBytes { .. } => format!(
            "YAML scalar text exceeds {} bytes",
            budget.max_total_scalar_bytes
        ),
        _ => "YAML document exceeds a parser limit".to_owned(),
    }
}

// Retain a collection's anchor until it closes. Raw stream limits come from
// Budget; check expanded depth and remaining allocation budget before copying.
struct Frame {
    anchor: usize,
    value: Value,
    key: Option<String>,
}

fn convert(
    path: &Path,
    input: &str,
    budget: &serde_saphyr::Budget,
    report: &serde_saphyr::budget::BudgetReport,
) -> Result<Value, ConfigError> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut anchors = BTreeMap::new();
    let mut root = None;
    let mut expansion = Expansion {
        nodes: report.nodes,
        bytes: report.total_scalar_bytes,
    };
    for event in Parser::new_from_str(input) {
        let (event, span) = event.map_err(|error| scan_error(path, error))?;
        // Every failure at a place names the nearest key it is under.
        let fail = |frames: &[Frame], message: &str| ConfigError::Parse {
            path: path.to_owned(),
            line: span.start.line(),
            column: span.start.col() + 1,
            message: match frames.iter().rev().find_map(|frame| frame.key.as_deref()) {
                Some(key) => format!("key {key:?}: {message}"),
                None => message.to_owned(),
            },
        };
        validate_tag(&event).map_err(|message| fail(&frames, message))?;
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
                    return Err(fail(&frames, "unmatched collection end"));
                };
                (frame.anchor, frame.value)
            }
            Event::Scalar(raw, style, anchor, tag) => {
                if frames.is_empty()
                    && span.start == span.end
                    && style == ScalarStyle::Plain
                    && tag.is_none()
                {
                    return Err(fail(
                        &frames,
                        "exactly one nonempty YAML document is required",
                    ));
                }
                let value = scalar(&raw, style, tag.as_deref())
                    .map_err(|message| fail(&frames, &message))?;
                (anchor, value)
            }
            Event::Alias(anchor) => {
                let Some(value) = anchors.get(&anchor) else {
                    return Err(fail(&frames, "recursive or unknown YAML alias"));
                };
                (
                    0,
                    expansion
                        .copy(value, budget, frames.len())
                        .map_err(|message| fail(&frames, message))?,
                )
            }
            _ => continue,
        };
        if anchor != 0 {
            anchors.insert(
                anchor,
                expansion
                    .copy(&value, budget, 0)
                    .map_err(|message| fail(&frames, message))?,
            );
        }
        if let Err(message) = insert(&mut frames, &mut root, value) {
            return Err(fail(&frames, &message));
        }
    }
    root.ok_or_else(|| super::failure(path, "exactly one nonempty YAML document is required"))
}

fn insert(frames: &mut [Frame], root: &mut Option<Value>, value: Value) -> Result<(), String> {
    let Some(frame) = frames.last_mut() else {
        *root = Some(value);
        return Ok(());
    };
    match &mut frame.value {
        Value::Array(values) => values.push(value),
        Value::Object(values) => match frame.key.take() {
            Some(key) => {
                if values.contains_key(&key) {
                    return Err(format!("duplicate mapping key {key:?}"));
                }
                values.insert(key, value);
            }
            None => {
                let Value::String(key) = value else {
                    return Err("mapping keys must be strings".to_owned());
                };
                if key == "<<" {
                    return Err("YAML merge keys are not allowed".to_owned());
                }
                frame.key = Some(key);
            }
        },
        _ => return Err("invalid collection".to_owned()),
    }
    Ok(())
}

fn scalar(raw: &str, style: ScalarStyle, tag: Option<&Tag>) -> Result<Value, String> {
    let tagged = |suffix| tag.is_some_and(|tag| tag.is_yaml_core_schema_tag(suffix));
    if tagged("seq") || tagged("map") {
        return Err("scalar has a collection tag".to_owned());
    }
    if tagged("str")
        || tag.is_some_and(non_specific)
        || (tag.is_none() && style != ScalarStyle::Plain)
    {
        return Ok(raw.into());
    }
    if tagged("int") || (tag.is_none() && integer(raw).is_some()) {
        return integer(raw)
            .flatten()
            .ok_or_else(|| "integer is outside i64 and u64 or is invalid".to_owned());
    }
    let boolean = match raw {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
    };
    if tagged("bool") || (tag.is_none() && boolean.is_some()) {
        return boolean
            .map(Value::Bool)
            .ok_or_else(|| "invalid core boolean".to_owned());
    }
    let null = matches!(raw, "" | "~" | "null" | "Null" | "NULL");
    if tagged("null") || (tag.is_none() && null) {
        return if null {
            Ok(Value::Null)
        } else {
            Err("invalid core null".to_owned())
        };
    }
    let infinity = matches!(
        raw.strip_prefix(['+', '-']).unwrap_or(raw),
        ".inf" | ".Inf" | ".INF"
    );
    let special = infinity || matches!(raw, ".nan" | ".NaN" | ".NAN");
    let float = raw
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
        && raw.contains(['.', 'e', 'E']);
    if tagged("float") || (tag.is_none() && (special || float)) {
        if special {
            return Err("non-finite numbers cannot be represented in JSON".to_owned());
        }
        match raw.parse::<f64>() {
            Ok(value) => {
                return serde_json::Number::from_f64(value)
                    .map(Value::Number)
                    .ok_or_else(|| "non-finite numbers cannot be represented in JSON".to_owned());
            }
            Err(_) if tagged("float") => return Err("invalid core float".to_owned()),
            Err(_) => {}
        }
    }
    Ok(raw.into())
}

fn validate_tag(event: &Event<'_>) -> Result<(), &'static str> {
    let Some(tag) = event.tag() else {
        return Ok(());
    };
    if non_specific(tag) {
        return Ok(());
    }
    if !tag.is_yaml_core_schema() {
        return Err("only YAML core-schema tags are allowed");
    }
    let valid_kind = match event {
        Event::SequenceStart(..) => tag.is_yaml_core_schema_tag("seq"),
        Event::MappingStart(..) => tag.is_yaml_core_schema_tag("map"),
        Event::Scalar(..) => {
            !tag.is_yaml_core_schema_tag("seq") && !tag.is_yaml_core_schema_tag("map")
        }
        _ => false,
    };
    if !valid_kind {
        return Err("core-schema tag does not match node kind");
    }
    Ok(())
}

fn non_specific(tag: &Tag) -> bool {
    tag.parts() == ("", "!")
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
    if (radix != 10 && unsigned.len() != raw.len())
        || digits.is_empty()
        || !digits.chars().all(|c| c.is_digit(radix))
    {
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

/// Charge retained anchor and expanded alias copies before allocating them.
struct Expansion {
    nodes: usize,
    bytes: usize,
}

impl Expansion {
    fn copy(
        &mut self,
        value: &Value,
        budget: &serde_saphyr::Budget,
        parents: usize,
    ) -> Result<Value, &'static str> {
        let (depth, nodes, bytes) = usage(value);
        if parents.saturating_add(depth) > budget.max_depth {
            return Err("nesting depth exceeds 64 after alias expansion");
        }
        self.nodes = self.nodes.saturating_add(nodes);
        self.bytes = self.bytes.saturating_add(bytes);
        if self.nodes > budget.max_nodes || self.bytes > budget.max_total_scalar_bytes {
            return Err("expanded YAML exceeds node or scalar byte budget");
        }
        Ok(value.clone())
    }
}

/// Inspect already bounded values iteratively before retaining a copy.
fn usage(value: &Value) -> (usize, usize, usize) {
    let mut pending = vec![(value, 0usize)];
    let (mut depth, mut nodes, mut bytes) = (0, 0usize, 0usize);
    while let Some((value, parent_depth)) = pending.pop() {
        nodes = nodes.saturating_add(1);
        match value {
            Value::Array(values) => {
                depth = depth.max(parent_depth + 1);
                pending.extend(values.iter().map(|value| (value, parent_depth + 1)));
            }
            Value::Object(values) => {
                depth = depth.max(parent_depth + 1);
                for (key, value) in values {
                    nodes = nodes.saturating_add(1);
                    bytes = bytes.saturating_add(key.len());
                    pending.push((value, parent_depth + 1));
                }
            }
            Value::String(value) => bytes = bytes.saturating_add(value.len()),
            _ => {}
        }
    }
    (depth, nodes, bytes)
}

fn scan_error(path: &Path, error: serde_saphyr::granit_parser::ScanError) -> ConfigError {
    ConfigError::Parse {
        path: path.to_owned(),
        line: error.marker().line(),
        column: error.marker().col() + 1,
        message: error.to_string(),
    }
}
