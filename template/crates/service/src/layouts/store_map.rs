// Maps `schema::StoreError` into the service error types.
//
// Store layouts include this file. The no-database layout does not. The
// comment is `//` because this file is included after `common.rs`.

pub use schema::redact_url_credentials;

fn store_code(code: schema::StoreCode) -> sc_error::Code {
    match code {
        schema::StoreCode::Connection => codes::STORE_CONNECTION,
        schema::StoreCode::Query => codes::STORE_QUERY,
        schema::StoreCode::Migration => codes::STORE_MIGRATION,
        schema::StoreCode::NotFound => codes::STORE_NOT_FOUND,
        schema::StoreCode::Conflict => codes::STORE_CONFLICT,
        schema::StoreCode::Unavailable => codes::STORE_UNAVAILABLE,
        schema::StoreCode::Membership => codes::STORE_MEMBERSHIP,
        _ => codes::STORE_QUERY,
    }
}

fn open_error(err: schema::StoreError) -> StoreOpenError {
    let code = store_code(err.code).wire();
    let recovery = err.code.remediation();
    let detail = err.to_string();
    StoreOpenError {
        code,
        cause: err.message,
        recovery,
        detail,
    }
}

fn store_query(err: schema::StoreError) -> sc_error::Error {
    let code = store_code(err.code);
    let error = sc_error::Error::from_code(code, err.message)
        .with_field("code", code.wire())
        .with_field("retryable", err.code.is_retryable());
    let recovery = err.code.remediation();
    if recovery == code.hint() {
        error
    } else {
        error.with_hint(recovery)
    }
}

fn text_row(row: schema::WidgetRow) -> Result<RowText, sc_error::Error> {
    let id = WidgetId::parse(row.id.as_str())
        .map_err(|_| widget_error(codes::store_query, "the stored id is not a widget id"))?;
    let name = WidgetName::try_from(row.name).map_err(|_| {
        widget_error(
            codes::store_query,
            "the stored name is longer than the widget name limit",
        )
    })?;
    Ok(RowText { id, name })
}

#[cfg(test)]
#[test]
fn stored_blank_widget_name_can_be_read() {
    let row = schema::WidgetRow {
        id: schema::WidgetId::from_column("legacy"),
        name: " ".to_owned(),
    };
    assert_eq!(text_row(row).expect("read legacy row").name.as_str(), " ");
}

#[cfg(feature = "scripts")]
fn store_count<S: schema::EngineStore + Clone + 'static>(store: S) -> monty_invoke::AsyncHostFn {
    std::sync::Arc::new(move |_, _| {
        let store = store.clone();
        Box::pin(async move {
            store
                .read_rows(&schema::TableName::widgets())
                .await
                .map(|rows| serde_json::json!(rows.len()))
                .map_err(scripts::host_error)
        })
    })
}
