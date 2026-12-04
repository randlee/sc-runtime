use sc_storage::{StorageError, StorageErrorKind};
use schema::{WidgetId as StoredWidgetId, WidgetRow};

fn widget_row(name: &str) -> WidgetRow {
    WidgetRow {
        id: StoredWidgetId::from_column(uuid::Uuid::new_v4().to_string()),
        name: name.to_owned(),
    }
}

fn open_error(error: StorageError) -> StoreOpenError {
    StoreOpenError {
        code: "STORE.OPEN",
        cause: error.to_string(),
        recovery: error.recovery().to_owned(),
        detail: error.message().to_owned(),
    }
}

fn store_query(error: StorageError) -> OpError {
    let kind = match error.kind() {
        StorageErrorKind::Constraint | StorageErrorKind::Conflict => ErrorKind::Conflict,
        StorageErrorKind::Timeout | StorageErrorKind::Unavailable | StorageErrorKind::Closed => {
            ErrorKind::Unavailable
        }
        _ => ErrorKind::Internal,
    };
    OpError::from_code(kind, error.code(), error.to_string())
        .with_suggestion(error.recovery())
        .with_details(serde_json::json!({ "code": error.code(), "retryable": error.retryable() }))
}

fn invalid_stored_value(cause: &str) -> OpError {
    widget_error(ErrorKind::Internal, "STORE.QUERY", cause, STORE_RECOVERY)
}

fn text_row(row: WidgetRow) -> Result<RowText, OpError> {
    let id = WidgetId::parse(row.id.as_str())
        .map_err(|_| invalid_stored_value("stored id is invalid"))?;
    let name =
        WidgetName::parse(&row.name).map_err(|_| invalid_stored_value("stored name is invalid"))?;
    Ok(RowText { id, name })
}

#[cfg(test)]
mod store_map_tests {
    use super::*;

    #[test]
    fn invalid_stored_fields_keep_their_errors() {
        let id_error = text_row(WidgetRow {
            id: StoredWidgetId::from_column(""),
            name: "valid".to_owned(),
        })
        .err()
        .expect("empty stored id is rejected");
        assert_eq!(id_error.code.as_str(), "STORE.QUERY");
        assert_eq!(id_error.message, "stored id is invalid");

        let name_error = text_row(WidgetRow {
            id: StoredWidgetId::from_column("id-1"),
            name: "x".repeat(257),
        })
        .err()
        .expect("overlong stored name is rejected");
        assert_eq!(name_error.code.as_str(), "STORE.QUERY");
        assert_eq!(name_error.message, "stored name is invalid");
    }
}
