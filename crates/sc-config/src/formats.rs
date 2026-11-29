//! The private format registry, shared by explicit reads and standard stem probes.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ConfigError;

#[cfg(feature = "toml")]
mod toml;
#[cfg(feature = "yaml")]
mod yaml;

pub(crate) type Parser = fn(&Path, &[u8]) -> Result<Value, ConfigError>;

struct Format {
    extension: &'static str,
    feature: &'static str,
    parser: Option<Parser>,
}

macro_rules! optional_parser {
    ($feature:literal, $parser:path) => {{
        #[cfg(feature = $feature)]
        {
            Some($parser as Parser)
        }
        #[cfg(not(feature = $feature))]
        {
            None
        }
    }};
}

// This is the only extension/feature/parser inventory. Unknown extensions use
// the first (always enabled) entry's parser, preserving historical JSON reads.
const FORMATS: &[Format] = &[
    Format {
        extension: "json",
        feature: "",
        parser: Some(json),
    },
    Format {
        extension: "yaml",
        feature: "yaml",
        parser: optional_parser!("yaml", yaml::parse),
    },
    Format {
        extension: "yml",
        feature: "yaml",
        parser: optional_parser!("yaml", yaml::parse),
    },
    Format {
        extension: "toml",
        feature: "toml",
        parser: optional_parser!("toml", toml::parse),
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
    serde_json::from_slice(bytes).map_err(|error| ConfigError::Parse {
        path: path.to_owned(),
        line: error.line(),
        column: error.column(),
        message: error.to_string(),
    })
}

#[cfg(any(feature = "yaml", feature = "toml"))]
fn text<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, ConfigError> {
    let text = std::str::from_utf8(bytes).map_err(|error| {
        // Everything before the first invalid byte is valid UTF-8.
        let valid = std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or("");
        let (line, column) = position(valid.strip_prefix('\u{feff}').unwrap_or(valid));
        ConfigError::Parse {
            path: path.to_owned(),
            line,
            column,
            message: error.to_string(),
        }
    })?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// The 1-based line and column of the character that follows `prefix`.
#[cfg(any(feature = "yaml", feature = "toml"))]
fn position(prefix: &str) -> (usize, usize) {
    (
        prefix.bytes().filter(|byte| *byte == b'\n').count() + 1,
        prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
    )
}

/// A failure of the whole file, which has no line or column.
#[cfg(feature = "yaml")]
fn failure(path: &Path, message: impl Into<String>) -> ConfigError {
    ConfigError::Parse {
        path: path.to_owned(),
        line: 0,
        column: 0,
        message: message.into(),
    }
}
