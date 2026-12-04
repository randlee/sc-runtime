//! The private format registry, shared by explicit reads and standard stem probes.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ConfigError;

pub(crate) type Parser = fn(&Path, &[u8]) -> Result<Value, ConfigError>;

struct Format {
    extension: &'static str,
    feature: &'static str,
    parser: Option<Parser>,
}

macro_rules! row {
    ($extension:literal, $feature:literal, $parser:path) => {
        Format {
            extension: $extension,
            feature: $feature,
            #[cfg(feature = $feature)]
            parser: Some($parser),
            #[cfg(not(feature = $feature))]
            parser: None,
        }
    };
}

// This is the only extension/feature/parser inventory: a format is named once,
// by its feature, module and extensions. The invocation declares the format's
// cfg-gated module, its rows and the shared text decoder, which is compiled only
// when some listed feature is on. Unknown extensions use the JSON parser
// directly, preserving historical JSON reads.
macro_rules! formats {
    ($($feature:literal => $module:ident: [$($extension:literal),+]);+ $(;)?) => {
        $(
            #[cfg(feature = $feature)]
            mod $module;
        )+

        const FORMATS: &[Format] = &[
            Format {
                extension: "json",
                feature: "",
                parser: Some(json),
            },
            $($(row!($extension, $feature, $module::parse),)+)+
        ];

        #[cfg(any($(feature = $feature),+))]
        fn text<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, ConfigError> {
            let text = std::str::from_utf8(bytes)
                .map_err(|error| failure(path, 0, 0, error.to_string()))?;
            Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
        }
    };
}

formats! {
    "yaml" => yaml: ["yaml", "yml"];
    "toml" => toml: ["toml"];
}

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
