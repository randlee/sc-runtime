async fn open_temp() -> Result<service::Stores, sc_error::Error> {
    let dir = tempfile::tempdir().expect("db dir");
    let stores = service::Stores::open(dir.path().join("{{project-name}}.db")).await?;
    std::mem::forget(dir);
    Ok(stores)
}
