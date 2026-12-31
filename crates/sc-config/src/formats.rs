//! The private format registry, shared by explicit reads and standard stem probes.

use std::path::{Path, PathBuf};

use serde_json::Value;

#[cfg(feature = "toml")]
mod toml;
#[cfg(feature = "yaml")]
mod yaml;

pub(crate) type Parser = fn(&Path, &[u8]) -> Result<Value, sc_error::Error>;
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

fn lookup(path: &Path) -> (&str, Option<&'static Format>) {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    let format = FORMATS
        .iter()
        .find(|row| row.extension.eq_ignore_ascii_case(extension));
    (extension, format)
}

pub(crate) fn parser(path: &Path) -> Result<Parser, sc_error::Error> {
    let (extension, format) = lookup(path);
    match format {
        Some(Format {
            parser: Some(parser),
            ..
        }) => Ok(*parser),
        Some(format) => Err(crate::codes::unsupported_format(
            path.display(),
            extension,
            format.feature,
        )),
        None => Ok(json),
    }
}

pub(crate) fn serialize(path: &Path, value: &Value) -> Result<String, sc_error::Error> {
    let (extension, format) = lookup(path);
    let writer = match format {
        Some(Format {
            serializer: Some(writer),
            ..
        }) => *writer,
        Some(format) => {
            return Err(crate::codes::unsupported_format(
                path.display(),
                extension,
                format.feature,
            ));
        }
        None => json_write,
    };
    writer(value).map_err(|message| crate::codes::write(path.display(), message))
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
    let Some(entries) = value.as_object().filter(|_| !contains_null) else {
        return Err("TOML requires an object root and cannot represent null".to_owned());
    };
    use serde::Serialize as _;
    let mut output = String::new();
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

pub(crate) fn candidates(folder: &Path, stem: &str) -> Vec<PathBuf> {
    FORMATS
        .iter()
        .filter(|row| row.parser.is_some())
        .map(|format| folder.join(format!("{stem}.{}", format.extension)))
        .collect()
}

pub(crate) fn probe(folder: &Path, stem: &str) -> Result<Option<PathBuf>, sc_error::Error> {
    let mut paths = Vec::new();
    for path in candidates(folder, stem) {
        match path.try_exists() {
            Ok(true) => paths.push(path),
            Ok(false) => {}
            Err(source) => return Err(crate::codes::read(path.display()).with_source(source)),
        }
    }
    paths.sort();
    if paths.len() > 1 {
        return Err(crate::codes::ambiguous(&paths));
    }
    Ok(paths.pop())
}

fn json(path: &Path, bytes: &[u8]) -> Result<Value, sc_error::Error> {
    serde_json::from_slice(bytes).map_err(|error| {
        failure(path, error.line(), error.column(), error.to_string()).with_source(error)
    })
}

#[cfg(any(feature = "yaml", feature = "toml"))]
fn text<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, sc_error::Error> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| failure(path, 0, 0, error.to_string()).with_source(error))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

fn failure(path: &Path, line: usize, column: usize, message: impl Into<String>) -> sc_error::Error {
    crate::codes::parse(path.display(), line, column, message.into())
}
