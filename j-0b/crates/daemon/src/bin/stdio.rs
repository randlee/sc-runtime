//! Scratch-only stdio entry using the HTTP daemon's exact WidgetServer.
use rmcp::ServiceExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var_os("J0B_DATABASE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("sc-runtime-j0b-stdio.db"));
    let stores = service::Stores::open(path)
        .await
        .map_err(|error| std::io::Error::other(format!("{error:?}")))?;
    let server = daemon::mcp::WidgetServer::new(stores);
    let service = server.serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}
