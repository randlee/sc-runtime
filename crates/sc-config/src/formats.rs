//! The private format registry, shared by explicit reads and standard stem probes.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ConfigError;

pub(crate) type Parser = fn(&Path, &[u8]) -> Result<Value, ConfigError>;

#[cfg(feature = "toml")]
mod toml;
#[cfg(feature = "yaml")]
mod yaml;

struct Format {
    extension: &'static str,
    feature: &'static str,
    parser: Option<Parser>,
}

#[cfg(any(feature = "yaml", feature = "toml"))]
fn text<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, ConfigError> {
    let text =
        std::str::from_utf8(bytes).map_err(|error| failure(path, 0, 0, error.to_string()))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

// Unknown extensions use the JSON parser directly, preserving historical reads.
const FORMATS: &[Format] = &[
    Format {
        extension: "json",
        feature: "",
        parser: Some(json),
    },
    Format {
        extension: "yaml",
        feature: "yaml",
        #[cfg(feature = "yaml")]
        parser: Some(yaml::parse),
        #[cfg(not(feature = "yaml"))]
        parser: None,
    },
    Format {
        extension: "yml",
        feature: "yaml",
        #[cfg(feature = "yaml")]
        parser: Some(yaml::parse),
        #[cfg(not(feature = "yaml"))]
        parser: None,
    },
    Format {
        extension: "toml",
        feature: "toml",
        #[cfg(feature = "toml")]
        parser: Some(toml::parse),
        #[cfg(not(feature = "toml"))]
        parser: None,
    },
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
    paths.sort_by(|a, b| {
        a.as_os_str()
            .as_encoded_bytes()
            .cmp(b.as_os_str().as_encoded_bytes())
    });
    if paths.len() > 1 {
        return Err(ConfigError::AmbiguousFile { paths });
    }
    Ok(paths.pop())
}

fn json(path: &Path, bytes: &[u8]) -> Result<Value, ConfigError> {
    serde_json::from_slice(bytes)
        .map_err(|error| failure(path, error.line(), error.column(), error.to_string()))
}

fn failure(path: &Path, line: usize, column: usize, message: impl Into<String>) -> ConfigError {
    ConfigError::Parse {
        path: path.to_owned(),
        line,
        column,
        message: message.into(),
    }
}
