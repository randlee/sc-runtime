// Store layout helpers. Storage failures already use sc-error and pass through.

pub use schema::redact_url_credentials;

fn text_row(row: schema::WidgetRow) -> Result<RowText, sc_error::Error> {
    let id = WidgetId::parse(row.id.as_str())
        .map_err(|_| schema::StoreError::query("the stored id is not a widget id"))?;
    let name = WidgetName::try_from(row.name)
        .map_err(|_| schema::StoreError::query("the stored name is longer than the widget name limit"))?;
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
                
        })
    })
}
