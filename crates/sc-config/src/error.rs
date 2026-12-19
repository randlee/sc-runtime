use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use crate::provenance::Source;

/// Failure from application-name construction or configuration loading.
///
/// Each variant carries the path or variable that caused it. [`Self::code`]
/// is the stable code for that failure. [`Self::recovery`] is the next step
/// for the caller.
#[derive(Debug)]
#[non_exhaustive]
pub enum ConfigError {
    /// A configuration file could not be written.
    Write {
        /// Intended destination.
        path: PathBuf,
        /// Serialization or I/O error.
        message: String,
    },
    /// A required configuration file is absent.
    MissingDefault {
        /// Full path that was looked up.
        path: PathBuf,
    },
    /// A configuration file exists but cannot be read.
    Read {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O failure.
        source: std::io::Error,
    },
    /// A configuration file is not valid in its format, including content that is not UTF-8.
    Parse {
        /// Path of the file that failed to parse.
        path: PathBuf,
        /// 1-based line reported by the parser, or 0 when unavailable.
        line: usize,
        /// 1-based column reported by the parser, or 0 when unavailable.
        column: usize,
        /// Parser message.
        message: String,
    },
    /// Multiple enabled files exist for one stem in a folder.
    AmbiguousFile {
        /// Every competing path, sorted by encoded bytes.
        paths: Vec<PathBuf>,
    },
    /// The path names a format whose feature is disabled.
    UnsupportedFormat {
        /// Path requested, even when the file is absent.
        path: PathBuf,
        /// Extension as supplied by the caller.
        extension: String,
        /// Cargo feature needed for the file format.
        feature: &'static str,
    },
    /// An environment override path exceeds 64 segments, is empty, or meets a non-object.
    Override {
        /// Full environment variable name.
        variable: String,
    },
    /// The merged document does not deserialize into the caller's type.
    Deserialize {
        /// Message from the JSON deserializer.
        message: String,
        /// Files that were read, in read order.
        files: Vec<PathBuf>,
        /// Environment variables that were applied, in application order.
        variables: Vec<String>,
    },
    /// The application name failed the construction predicate.
    InvalidName {
        /// The rejected name.
        name: String,
    },
    /// A prefix-matching environment entry is not valid Unicode.
    NonUnicode {
        /// Variable name, which may itself be non-Unicode.
        variable: OsString,
    },
    /// A file holds a key outside the paths its source accepts.
    UnknownKey {
        /// Path of the file holding the key.
        path: PathBuf,
        /// The offending key path.
        key: String,
    },
    /// A consumer-defined source failed.
    SourceFailed {
        /// The source that failed.
        origin: Source,
        /// Message from that source.
        message: String,
    },
}

impl ConfigError {
    /// Returns the cause text without its code or recovery advice.
    pub fn cause(&self) -> String {
        struct Cause<'a>(&'a ConfigError);
        impl fmt::Display for Cause<'_> {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt_cause(formatter)
            }
        }
        Cause(self).to_string()
    }

    /// Returns the stable code for this failure.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Write { .. } => "CFG.WRITE",
            Self::MissingDefault { .. } => "CFG.MISSING_DEFAULT",
            Self::Read { .. } => "CFG.READ",
            Self::Parse { .. } => "CFG.PARSE",
            Self::AmbiguousFile { .. } => "CFG.AMBIGUOUS_FILE",
            Self::UnsupportedFormat { .. } => "CFG.UNSUPPORTED_FORMAT",
            Self::Override { .. } => "CFG.OVERRIDE",
            Self::Deserialize { .. } => "CFG.DESERIALIZE",
            Self::InvalidName { .. } => "APP.INVALID_NAME",
            Self::NonUnicode { .. } => "CFG.NON_UNICODE",
            Self::UnknownKey { .. } => "CFG.UNKNOWN_KEY",
            Self::SourceFailed { .. } => "CFG.SOURCE",
        }
    }

    /// Returns the recovery step for this failure.
    pub fn recovery(&self) -> &'static str {
        match self {
            Self::Write { .. } => {
                "For a TOML path, remove null values and pass an object as the root; otherwise make the directory writable and write again. The original file is unchanged."
            }
            Self::MissingDefault { .. } => "Create that file and load again.",
            Self::Read { .. } => {
                "Make the file readable, or replace a directory at that path with a file."
            }
            Self::Parse { .. } => {
                "Fix the file at the reported line and column. The file must be UTF-8."
            }
            Self::AmbiguousFile { .. } => "Keep one file per stem; delete or rename the others.",
            Self::UnsupportedFormat { .. } => {
                "Enable the named Cargo feature, or use an enabled format."
            }
            Self::Override { .. } => {
                "Use at most 64 non-empty path segments, and avoid walking through a non-object value."
            }
            Self::Deserialize { .. } => {
                "Align the merged JSON with the requested type. The error lists the files and variables that were applied."
            }
            Self::InvalidName { .. } => {
                "Use 1 to 64 bytes of ASCII letters, digits, '-', and '_' ."
            }
            Self::NonUnicode { .. } => {
                "Give the variable a Unicode name and value. Names that match no prefix or alias are ignored."
            }
            Self::UnknownKey { .. } => {
                "Remove the key from that file, or set it where it is accepted."
            }
            Self::SourceFailed { .. } => "Follow the message from that source.",
        }
    }

    fn fmt_cause(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write { path, message } => {
                write!(formatter, "cannot write {}: {message}", path.display())
            }
            Self::MissingDefault { path } => write!(
                formatter,
                "required configuration file not found: {}",
                path.display(),
            ),
            Self::Read { path, source } => {
                write!(formatter, "cannot read {}: {source}", path.display(),)
            }
            Self::Parse {
                path,
                line,
                column,
                message,
            } => write!(
                formatter,
                "invalid configuration in {} at line {line} column {column}: {message}",
                path.display(),
            ),
            Self::AmbiguousFile { paths } => write!(
                formatter,
                "competing configuration files: {}",
                join_list(paths.iter().map(|path| path.display())),
            ),
            Self::UnsupportedFormat {
                path,
                extension,
                feature,
            } => write!(
                formatter,
                "unsupported format for {} with extension {extension}; enable feature `{feature}`",
                path.display(),
            ),
            Self::Override { variable } => {
                write!(formatter, "cannot apply environment variable {variable}",)
            }
            Self::Deserialize {
                message,
                files,
                variables,
            } => write!(
                formatter,
                "configuration does not match the requested type: {message}; files: {}; variables: {}",
                join_list(files.iter().map(|path| path.display())),
                join_list(variables.iter()),
            ),
            Self::InvalidName { name } => {
                write!(formatter, "application name `{name}` is invalid",)
            }
            Self::NonUnicode { variable } => write!(
                formatter,
                "environment variable {} is not valid Unicode",
                variable.to_string_lossy(),
            ),
            Self::UnknownKey { path, key } => {
                write!(formatter, "key {key} in {} is not accepted", path.display(),)
            }
            Self::SourceFailed { origin, message } => {
                write!(formatter, "source {origin} failed: {message}",)
            }
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: ", self.code())?;
        self.fmt_cause(formatter)?;
        write!(formatter, "; {}", self.recovery())
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn join_list(items: impl IntoIterator<Item = impl fmt::Display>) -> String {
    items
        .into_iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::ConfigError;

    #[test]
    fn override_recovery_names_the_limit() {
        let error = ConfigError::Override {
            variable: "TEST".into(),
        };
        assert!(
            error
                .recovery()
                .contains(&crate::constants::MAX_NESTING_DEPTH.to_string())
        );
    }

    #[test]
    fn cause_is_display_without_code_and_recovery() {
        let errors = [
            ConfigError::MissingDefault {
                path: "missing.json".into(),
            },
            ConfigError::Parse {
                path: "bad.json".into(),
                line: 2,
                column: 3,
                message: "bad value".into(),
            },
        ];
        for error in errors {
            assert_eq!(
                format!("{}: {}; {}", error.code(), error.cause(), error.recovery()),
                error.to_string()
            );
        }
    }
}
