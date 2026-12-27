async fn open_temp() -> Result<service::Stores, sc_error::Error> {
    Ok(service::Stores::open().await)
}
