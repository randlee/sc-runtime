//! Application-owned widget row description.

use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue};

/// Table containing generated widget rows.
pub const WIDGETS_TABLE: &str = "widgets";

/// Opaque widget identifier stored in the `widgets.id` column.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct WidgetId(String);

impl WidgetId {
    /// Wraps a database-returned identifier without changing its spelling.
    #[must_use]
    pub fn from_column(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the identifier's column text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for WidgetId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl std::fmt::Display for WidgetId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One persisted widget row.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WidgetRow {
    /// Store identity. Equality and lookup are case-sensitive on all engines.
    pub id: WidgetId,
    /// User-visible name.
    pub name: String,
}

impl StorageRow for WidgetRow {
    const TABLE: &'static str = WIDGETS_TABLE;
    const COLUMNS: &'static [&'static str] = &["id", "name"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Text(self.id.as_str().to_owned()),
            StorageValue::Text(self.name.clone()),
        ])
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match <[StorageValue; 2]>::try_from(values) {
            Ok([StorageValue::Text(id), StorageValue::Text(name)]) => Ok(Self {
                id: WidgetId::from_column(id),
                name,
            }),
            _ => Err(StorageError::new(
                StorageErrorKind::SchemaMismatch,
                "STO.SCHEMA_MISMATCH",
                "widget row must contain text id and name columns",
                false,
                "Check that the widgets table columns match the application's row type.",
            )),
        }
    }
}

/// Replaces URL passwords in an engine error without changing other text.
#[must_use]
pub fn redact_url_credentials(message: &str) -> String {
    let mut rest = message;
    let mut output = String::new();
    while let Some(scheme) = rest.find("://") {
        let authority_start = scheme + 3;
        output.push_str(&rest[..authority_start]);
        rest = &rest[authority_start..];
        let end = rest.find(['/', ' ', '\n', '\r', '\t']).unwrap_or(rest.len());
        let authority = &rest[..end];
        if let Some(at) = authority.rfind('@') {
            let user = &authority[..at];
            if let Some(colon) = user.find(':') {
                output.push_str(&user[..=colon]);
                output.push_str("[REDACTED]");
                output.push_str(&authority[at..]);
            } else {
                output.push_str(authority);
            }
        } else {
            output.push_str(authority);
        }
        rest = &rest[end..];
    }
    output.push_str(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::redact_url_credentials;

    #[test]
    fn redacts_passwords_from_postgres_and_mysql_urls() {
        assert_eq!(
            redact_url_credentials(
                "postgres://alice:secret@db/app mysql://root:secret2@db/app"
            ),
            "postgres://alice:[REDACTED]@db/app mysql://root:[REDACTED]@db/app"
        );
    }

    #[test]
    fn leaves_usernames_without_passwords_unchanged() {
        assert_eq!(
            redact_url_credentials("mysql://service@db/app"),
            "mysql://service@db/app"
        );
    }

    #[test]
    fn leaves_non_url_text_and_url_paths_unchanged() {
        assert_eq!(
            redact_url_credentials("connection failed at /var/lib/app; check permissions"),
            "connection failed at /var/lib/app; check permissions"
        );
        assert_eq!(
            redact_url_credentials("postgres://alice:secret@db/app/path"),
            "postgres://alice:[REDACTED]@db/app/path"
        );
    }
}
