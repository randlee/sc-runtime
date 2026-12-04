//! Budgeted YAML parsing followed by iterative, exact JSON conversion.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};
use serde_saphyr::granit_parser::{Event, Parser, ScalarStyle, Tag};

use crate::ConfigError;
use crate::constants::{MAX_NESTING_DEPTH, MAX_YAML_ALIASES};

fn text<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, ConfigError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| super::failure(path, 0, 0, error.to_string()))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

pub(super) fn parse(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    let input = text(path, bytes)?;
    let mut budget = serde_saphyr::Budget::default();
    budget.max_aliases = MAX_YAML_ALIASES;
    budget.max_depth = MAX_NESTING_DEPTH;
    budget.max_documents = 1;
    let report = serde_saphyr::budget::check_yaml_budget(
        input,
        budget.clone(),
        serde_saphyr::budget::EnforcingPolicy::AllContent,
    )
    .map_err(|error| scan_error(path, error))?;
    if let Some(breach) = &report.breached {
        return Err(super::failure(path, 0, 0, limit(breach, &budget)));
    }
    convert(path, input, &budget, &report)
}

/// Names the REQ-CFG-0012 limit a file broke.
fn limit(breach: &serde_saphyr::budget::BudgetBreach, budget: &serde_saphyr::Budget) -> String {
    use serde_saphyr::budget::BudgetBreach as Breach;
    match breach {
        Breach::Depth { .. } => format!("nesting depth exceeds {}", budget.max_depth),
        Breach::Aliases { .. } => format!("YAML alias count exceeds {}", budget.max_aliases),
        Breach::Documents { .. } => {
            format!("YAML document count exceeds {}", budget.max_documents)
        }
        _ => format!("YAML budget exceeded: {breach:?}"),
    }
}

struct Anchor {
    value: Value,
    merge_key: bool,
}

// Retain a collection's anchor until it closes. Raw stream limits come from
// Budget; check expanded depth and remaining allocation budget before copying.
enum Frame {
    Seq(Vec<Value>),
    Map(Map<String, Value>, Option<String>),
}

impl Frame {
    fn into_value(self) -> Value {
        match self {
            Self::Seq(values) => Value::Array(values),
            Self::Map(values, _) => Value::Object(values),
        }
    }
}

fn convert(
    path: &Path,
    input: &str,
    budget: &serde_saphyr::Budget,
    report: &serde_saphyr::budget::BudgetReport,
) -> Result<Value, ConfigError> {
    let mut frames: Vec<(usize, Frame)> = Vec::new();
    let mut anchors: BTreeMap<usize, Anchor> = BTreeMap::new();
    let mut root = None;
    let mut expansion = Expansion {
        nodes: report.nodes,
        bytes: report.total_scalar_bytes,
    };
    for event in Parser::new_from_str(input) {
        let (event, span) = event.map_err(|error| scan_error(path, error))?;
        let fail =
            |message: &str| super::failure(path, span.start.line(), span.start.col() + 1, message);
        validate_tag(&event).map_err(fail)?;
        let merge_key = is_merge_key(&event, &anchors);
        if merge_key && matches!(frames.last(), Some((_, Frame::Map(_, None)))) {
            return Err(fail("YAML merge keys are not allowed"));
        }
        let completed = match event {
            Event::SequenceStart(_, anchor, _) => {
                frames.push((anchor, Frame::Seq(Vec::new())));
                None
            }
            Event::MappingStart(_, anchor, _) => {
                frames.push((anchor, Frame::Map(Map::new(), None)));
                None
            }
            Event::SequenceEnd | Event::MappingEnd => frames
                .pop()
                .map(|(anchor, frame)| (anchor, frame.into_value())),
            Event::Scalar(raw, style, anchor, tag) => {
                if frames.is_empty()
                    && span.start == span.end
                    && style == ScalarStyle::Plain
                    && tag.is_none()
                {
                    return Err(fail("exactly one nonempty YAML document is required"));
                }
                let value =
                    scalar(&raw, style, tag.as_deref()).map_err(|message| fail(&message))?;
                Some((anchor, value))
            }
            Event::Alias(anchor) => {
                let Some(stored) = anchors.get(&anchor) else {
                    return Err(fail("recursive or unknown YAML alias"));
                };
                Some((
                    0,
                    expansion
                        .copy(&stored.value, budget, frames.len())
                        .map_err(|message| fail(&message))?,
                ))
            }
            _ => None,
        };
        let Some((anchor, value)) = completed else {
            continue;
        };
        if anchor != 0 {
            anchors.insert(
                anchor,
                Anchor {
                    value: expansion
                        .copy(&value, budget, 0)
                        .map_err(|message| fail(&message))?,
                    merge_key,
                },
            );
        }
        insert(&mut frames, &mut root, value).map_err(fail)?;
    }
    root.ok_or_else(|| super::failure(path, 0, 0, "exactly one nonempty YAML document is required"))
}

fn insert(
    frames: &mut [(usize, Frame)],
    root: &mut Option<Value>,
    value: Value,
) -> Result<(), &'static str> {
    let Some((_, frame)) = frames.last_mut() else {
        *root = Some(value);
        return Ok(());
    };
    match frame {
        Frame::Seq(values) => values.push(value),
        Frame::Map(values, pending) => match pending.take() {
            Some(key) => {
                if values.insert(key, value).is_some() {
                    return Err("duplicate mapping key");
                }
            }
            None => {
                let Value::String(key) = value else {
                    return Err("mapping keys must be strings");
                };
                *pending = Some(key);
            }
        },
    }
    Ok(())
}

/// Aliases keep whether their scalar was an unquoted, untagged `<<`.
fn is_merge_key(event: &Event<'_>, anchors: &BTreeMap<usize, Anchor>) -> bool {
    match event {
        Event::Scalar(raw, ScalarStyle::Plain, _, None) => raw == "<<",
        Event::Alias(anchor) => anchors.get(anchor).is_some_and(|stored| stored.merge_key),
        _ => false,
    }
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
    ) -> Result<Value, String> {
        let (depth, nodes, bytes) = usage(value);
        if parents.saturating_add(depth) > budget.max_depth {
            return Err(format!(
                "nesting depth exceeds {MAX_NESTING_DEPTH} after alias expansion"
            ));
        }
        self.nodes = self.nodes.saturating_add(nodes);
        self.bytes = self.bytes.saturating_add(bytes);
        if self.nodes > budget.max_nodes || self.bytes > budget.max_total_scalar_bytes {
            return Err("expanded YAML exceeds node or scalar byte budget".to_owned());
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
    super::failure(
        path,
        error.marker().line(),
        error.marker().col() + 1,
        error.to_string(),
    )
}
