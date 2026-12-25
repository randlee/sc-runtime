async fn database(root: &Path) -> Data {
    let path = root.join("application.sqlite");
    let store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .unwrap();
    store_sqlite::insert_widget(&store, "seeded").await.unwrap();
    let db = store.database();
    let reader: monty_invoke::AsyncHostFn = Arc::new(move |_, _| {
        let db = db.clone();
        Box::pin(async move {
            sc_storage::Reader::<store_sqlite::WidgetRow>::count(&db, &sc_storage::Filter::all())
                .await
                .map(|count| json!(count))
                .map_err(|error| monty_invoke::InvokeError {
                    kind: monty_invoke::ErrorKind::Panicked,
                    message: error.to_string(),
                })
        })
    });
    Data {
        path: Some(path),
        reader: Some(reader),
        rows: 1,
    }
}
