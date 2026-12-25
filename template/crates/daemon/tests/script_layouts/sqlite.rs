#[path = "../support/sqlite.rs"]
mod sqlite;
async fn database(root: &Path) -> Data {
    use sc_script::pyo3::{prelude::*, types::PyModule};
    let path = root.join("application.sqlite");
    Python::attach(|py| {
        let conn = PyModule::import(py, "sqlite3")
            .unwrap()
            .call_method1("connect", (path.to_string_lossy().as_ref(),))
            .unwrap();
        conn.call_method1(
            "execute",
            ("CREATE TABLE widgets (id TEXT PRIMARY KEY, name TEXT NOT NULL)",),
        )
        .unwrap();
        conn.call_method1("execute", ("INSERT INTO widgets VALUES ('one', 'seeded')",))
            .unwrap();
        conn.call_method0("commit").unwrap();
        conn.call_method0("close").unwrap();
    });
    let db = sqlite::open(&path);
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
