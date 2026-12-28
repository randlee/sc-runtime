//! Configuration failures. Parser and source messages are display arguments,
//! never typed detail parameters (REQ-RUN-0707).
use sc_error::{Error, Field};
use std::path::PathBuf;

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        NOT_FOUND = "The named item does not exist.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
    }
    /// Configuration failure classification (REQ-CFG-0004, REQ-CFG-0009).
    #[non_exhaustive]
    pub enum ConfigError;

    WRITE(path, message) wire "CFG.WRITE"
        => UNAVAILABLE, Error, "cannot write {path}: {message}",
           "For a TOML path, remove null values and pass an object as the root; otherwise make the directory writable and write again. The original file is unchanged.";
    MISSING_DEFAULT(path) wire "CFG.MISSING_DEFAULT"
        => NOT_FOUND, Error, "required configuration file not found: {path}",
           "Create that file and load again.";
    READ(path) wire "CFG.READ"
        => UNAVAILABLE, Error, "cannot read {path}",
           "Make the file readable, or replace a directory at that path with a file.";
    PARSE(path, line: usize, column: usize, message) wire "CFG.PARSE"
        => INVALID_INPUT, Error, "invalid configuration in {path} at line {line} column {column}: {message}",
           "Fix the file at the reported line and column. The file must be UTF-8.";
    AMBIGUOUS_FILE(matches) wire "CFG.AMBIGUOUS_FILE"
        => INVALID_INPUT, Error, "competing configuration files: {matches}",
           "Keep one file per stem; delete or rename the others.";
    UNSUPPORTED_FORMAT(path, extension, feature) wire "CFG.UNSUPPORTED_FORMAT"
        => INVALID_INPUT, Error, "unsupported format for {path} with extension {extension}; enable feature `{feature}`",
           "Enable the named Cargo feature, or use an enabled format.";
    OVERRIDE(variable) wire "CFG.OVERRIDE"
        => INVALID_INPUT, Error, "cannot apply environment variable {variable} (maximum 64 segments)",
           "Use at most 64 non-empty path segments, and avoid walking through a non-object value.";
    DESERIALIZE(message) wire "CFG.DESERIALIZE"
        => INVALID_INPUT, Error, "configuration does not match the requested type: {message}",
           "Align the merged JSON with the requested type. The error lists the files and variables that were applied.";
    INVALID_NAME(name) wire "CONFIG.INVALID_NAME"
        => INVALID_INPUT, Error, "application name `{name}` is invalid",
           "Use 1 to 64 bytes of ASCII letters, digits, '-', and '_'.";
    NON_UNICODE(variable) wire "CFG.NON_UNICODE"
        => INVALID_INPUT, Error, "environment variable {variable} is not valid Unicode",
           "Give the variable a Unicode name and value. Names that match no prefix or alias are ignored.";
    UNKNOWN_KEY(path, key) wire "CFG.UNKNOWN_KEY"
        => INVALID_INPUT, Error, "key {key} in {path} is not accepted",
           "Remove the key from that file, or set it where it is accepted.";
    SOURCE_FAILED(origin, message) wire "CFG.SOURCE"
        => UNAVAILABLE, Error, "source {origin} failed: {message}",
           "Follow the message from that source.";
}

fn paths(files: &[PathBuf]) -> Vec<String> {
    files.iter().map(|p| p.display().to_string()).collect()
}

fn list(values: Vec<String>) -> Field {
    Field::List(values.into_iter().map(Field::Text).collect())
}

pub(crate) fn ambiguous(files: &[PathBuf]) -> Error {
    let names = paths(files);
    ambiguous_file(names.join(", ")).with_field("paths", list(names))
}

pub(crate) fn decode(error: serde_json::Error, files: &[PathBuf], variables: Vec<String>) -> Error {
    let files = paths(files);
    let message = format!(
        "{error}; files: {}; variables: {}",
        files.join(", "),
        variables.join(", ")
    );
    deserialize(message)
        .with_field("files", list(files))
        .with_field("variables", list(variables))
        .with_source(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    // REQ-CFG-0004, REQ-CFG-0022
    #[test]
    fn override_recovery_names_the_limit() {
        assert!(
            OVERRIDE
                .hint()
                .contains(&crate::constants::MAX_NESTING_DEPTH.to_string())
        );
    }

    // REQ-CFG-0022, REQ-CFG-0023
    #[test]
    fn display_is_the_cause_and_recovery_is_a_separate_hint() {
        for error in [
            missing_default("missing.json"),
            parse("bad.json", 2, 3, "bad value"),
        ] {
            assert_eq!(
                error.to_string(),
                ConfigError::of(&error).unwrap().to_string()
            );
            assert_eq!(error.fields().hints, [error.code().hint()]);
            assert!(!error.code().hint().is_empty());
        }
    }
}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;
