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

fn text_row(row: WidgetRow) -> Result<RowText, OpError> {
    let id = WidgetId::parse(row.id.as_str()).map_err(|_| {
        widget_error(
            ErrorKind::Internal,
            "STORE.QUERY",
            "stored id is invalid",
            STORE_RECOVERY,
        )
    })?;
    let name = WidgetName::parse(&row.name).map_err(|_| {
        widget_error(
            ErrorKind::Internal,
            "STORE.QUERY",
            "stored name is invalid",
            STORE_RECOVERY,
        )
    })?;
    Ok(RowText { id, name })
}
