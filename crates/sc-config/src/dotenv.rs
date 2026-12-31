//! Capture a directory's dotenv file without installing process variables.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use sc_error::Error;
use serde_json::Value;

use crate::{EnvSource, Layer, LayerSource, codes};

/// A snapshot of `.env`. Substitutions see only preceding assignments in this file.
pub struct DotEnvSource {
    file: Option<PathBuf>,
    pairs: Vec<(OsString, OsString)>,
    prefix: String,
}

impl DotEnvSource {
    /// Reads `dir/.env` once. A missing file contributes no variables.
    ///
    /// # Errors
    ///
    /// Returns `CFG.READ` for unreadable or non-UTF-8 files and `CFG.PARSE`
    /// for malformed assignments. Diagnostics never contain file contents.
    pub fn new(dir: impl AsRef<Path>) -> Result<Self, Error> {
        let path = dir.as_ref().join(".env");
        if std::fs::metadata(&path).is_ok_and(|meta| !meta.is_file()) {
            return Err(codes::read(path.display()));
        }
        let contents = std::fs::read_to_string(&path);
        Self::capture(path, contents)
    }

    fn capture(path: PathBuf, contents: std::io::Result<String>) -> Result<Self, Error> {
        let (file, pairs) = match contents {
            Ok(text) => {
                let pairs = parse(text.trim_start_matches('\u{feff}')).map_err(|line| {
                    codes::parse(path.display(), line, 0, "invalid dotenv assignment")
                })?;
                (Some(path), pairs)
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (None, Vec::new()),
            Err(_) => return Err(codes::read(path.display())),
        };
        Ok(Self {
            file,
            pairs,
            prefix: String::new(),
        })
    }

    /// Applies the literal prefix when used as a layer. By default all names match.
    #[must_use]
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Returns every captured pair in file order, before prefix filtering.
    pub fn into_pairs(self) -> Vec<(OsString, OsString)> {
        self.pairs
    }
}

impl LayerSource for DotEnvSource {
    fn load(&self, base: &Value) -> Result<Option<Layer>, Error> {
        let Some(path) = &self.file else {
            return Ok(None);
        };
        let source = EnvSource::new(&self.prefix, self.pairs.clone());
        let layer = source.load(base)?.unwrap_or_else(|| {
            Layer::new(
                crate::Source::env(self.prefix.clone()),
                Value::Object(Default::default()),
            )
        });
        Ok(Some(layer.read_from(path.clone())))
    }
}

// dotenvy consults the process before its own bindings. Hide active dollars
// with a NUL (invalid in environment strings), then substitute *after* parsing
// so that a referenced value cannot introduce syntax or another expansion.
fn parse(text: &str) -> Result<Vec<(OsString, OsString)>, usize> {
    let mut pairs = Vec::new();
    let mut record = String::new();
    let mut quote = None;
    let mut start = 1;
    for (index, line) in text.lines().enumerate() {
        if line.contains('\0') {
            return Err(index + 1);
        }
        shield(line, &mut record, &mut quote);
        record.push('\n');
        if quote.is_some() {
            continue;
        }
        for item in dotenvy::from_read_iter(record.as_bytes()) {
            let (key, value) = item.map_err(|_| start)?;
            let value = expand(&value, &pairs).ok_or(start)?;
            pairs.push((key.into(), value.into()));
        }
        record.clear();
        start = index + 2;
    }
    if quote.is_some() {
        return Err(start);
    }
    Ok(pairs)
}

fn shield(line: &str, record: &mut String, quote: &mut Option<char>) {
    let mut chars = line.chars();
    let mut whitespace = true;
    while let Some(c) = chars.next() {
        match (*quote, c) {
            (None, '#') if whitespace => break,
            (Some(q), c) if c == q => *quote = None,
            (None, '\'' | '"') => *quote = Some(c),
            (Some('\''), _) => {}
            (_, '\\') => {
                record.push(c);
                if let Some(next) = chars.next() {
                    record.push(next);
                }
                whitespace = false;
                continue;
            }
            (_, '$') => {
                record.push('\0');
                whitespace = false;
                continue;
            }
            _ => {}
        }
        record.push(c);
        whitespace = c.is_whitespace();
    }
}

fn expand(value: &str, pairs: &[(OsString, OsString)]) -> Option<String> {
    let mut parts = value.split('\0');
    let mut output = parts.next()?.to_owned();
    for part in parts {
        let (name, rest) = if let Some(braced) = part.strip_prefix('{') {
            braced.split_once('}')?
        } else {
            let end = part
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(part.len());
            part.split_at(end)
        };
        if let Some((_, value)) = pairs.iter().rev().find(|(key, _)| key == name) {
            output.push_str(value.to_str()?);
        }
        output.push_str(rest);
    }
    Some(output)
}

impl std::fmt::Debug for DotEnvSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DotEnvSource")
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error as IoError, ErrorKind};

    #[test]
    fn read_errors_retain_only_the_path() {
        for kind in [ErrorKind::PermissionDenied, ErrorKind::UnexpectedEof] {
            let contents = Err(IoError::new(kind, "SENSITIVE"));
            let error = DotEnvSource::capture("project/.env".into(), contents).unwrap_err();
            assert_eq!(error.code(), codes::READ);
            assert!(error.to_string().contains("project/.env"));
            assert!(!format!("{error} {error:?} {:?}", error.fields()).contains("SENSITIVE"));
        }
    }
}
