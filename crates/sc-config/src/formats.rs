//! The private format registry, shared by explicit reads and standard stem probes.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ConfigError;

#[cfg(feature = "toml")]
mod toml;
#[cfg(feature = "yaml")]
mod yaml;

pub(crate) type Parser = fn(&Path, &[u8]) -> Result<Value, ConfigError>;
type Serializer = fn(&Value) -> Result<String, String>;

struct Format {
    extension: &'static str,
    feature: &'static str,
    parser: Option<Parser>,
    serializer: Option<Serializer>,
}

macro_rules! row {
    ($extension:literal, $feature:literal, $parser:path, $serializer:path) => {
        Format {
            extension: $extension,
            feature: $feature,
            #[cfg(feature = $feature)]
            parser: Some($parser),
            #[cfg(feature = $feature)]
            serializer: Some($serializer),
            #[cfg(not(feature = $feature))]
            parser: None,
            #[cfg(not(feature = $feature))]
            serializer: None,
        }
    };
}

// This is the only extension/feature/parser inventory. Unknown extensions use
// the JSON parser directly, preserving historical JSON reads.
const FORMATS: &[Format] = &[
    Format {
        extension: "json",
        feature: "",
        parser: Some(json),
        serializer: Some(json_write),
    },
    row!("yaml", "yaml", yaml::parse, yaml_write),
    row!("yml", "yaml", yaml::parse, yaml_write),
    row!("toml", "toml", toml::parse, toml_write),
];

pub(crate) fn parser(path: &Path) -> Result<Parser, ConfigError> {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    let format = FORMATS
        .iter()
        .find(|row| row.extension.eq_ignore_ascii_case(extension));
    match format {
        Some(Format {
            parser: Some(parser),
            ..
        }) => Ok(*parser),
        Some(format) => Err(ConfigError::UnsupportedFormat {
            path: path.to_owned(),
            extension: extension.to_owned(),
            feature: format.feature,
        }),
        None => Ok(json),
    }
}

pub(crate) fn serialize(path: &Path, value: &Value) -> Result<String, ConfigError> {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    let format = FORMATS
        .iter()
        .find(|row| row.extension.eq_ignore_ascii_case(extension));
    let writer = match format {
        Some(Format {
            serializer: Some(writer),
            ..
        }) => *writer,
        Some(format) => {
            return Err(ConfigError::UnsupportedFormat {
                path: path.to_owned(),
                extension: extension.to_owned(),
                feature: format.feature,
            });
        }
        None => json_write,
    };
    writer(value).map_err(|message| ConfigError::Write {
        path: path.to_owned(),
        message,
    })
}

fn json_write(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|error| error.to_string())
}

#[cfg(feature = "yaml")]
fn yaml_write(value: &Value) -> Result<String, String> {
    serde_saphyr::to_string(value).map_err(|error| error.to_string())
}

#[cfg(feature = "toml")]
fn toml_write(value: &Value) -> Result<String, String> {
    let mut pending = vec![value];
    let mut contains_null = false;
    while let Some(value) = pending.pop() {
        match value {
            Value::Null => {
                contains_null = true;
                break;
            }
            Value::Array(values) => pending.extend(values),
            Value::Object(values) => pending.extend(values.values()),
            _ => {}
        }
    }
    if !value.is_object() || contains_null {
        return Err("TOML requires an object root and cannot represent null".to_owned());
    }
    use serde::Serialize as _;
    let mut output = String::new();
    let Some(entries) = value.as_object() else {
        return Err("TOML requires an object root".to_owned());
    };
    for (key, value) in entries {
        let mut encoded_key = String::new();
        key.serialize(::toml::ser::ValueSerializer::new(&mut encoded_key))
            .map_err(|error| error.to_string())?;
        let mut encoded = String::new();
        value
            .serialize(::toml::ser::ValueSerializer::new(&mut encoded))
            .map_err(|error| error.to_string())?;
        output.push_str(&encoded_key);
        output.push_str(" = ");
        output.push_str(&encoded);
        output.push('\n');
    }
    Ok(output)
}

pub(crate) fn probe(folder: &Path, stem: &str) -> Result<Option<PathBuf>, ConfigError> {
    let mut paths = Vec::new();
    for format in FORMATS.iter().filter(|row| row.parser.is_some()) {
        let path = folder.join(format!("{stem}.{}", format.extension));
        match path.try_exists() {
            Ok(true) => paths.push(path),
            Ok(false) => {}
            Err(source) => return Err(ConfigError::Read { path, source }),
        }
    }
    paths.sort();
    if paths.len() > 1 {
        return Err(ConfigError::AmbiguousFile { paths });
    }
    Ok(paths.pop())
}

fn json(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    serde_json::from_slice(bytes)
        .map_err(|error| failure(path, error.line(), error.column(), error.to_string()))
}

#[cfg(any(feature = "yaml", feature = "toml"))]
fn text<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, ConfigError> {
    let text =
        std::str::from_utf8(bytes).map_err(|error| failure(path, 0, 0, error.to_string()))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

fn failure(path: &Path, line: usize, column: usize, message: impl Into<String>) -> ConfigError {
    ConfigError::Parse {
        path: path.to_owned(),
        line,
        column,
        message: message.into(),
    }
}
