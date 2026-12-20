//! Writes the generated project's API snapshots.

use std::io::Write;

#[path = "../tests/support/snapshots.rs"]
mod snapshots;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let only_missing = std::env::args()
        .skip(1)
        .any(|argument| argument == "--if-missing");
    let root = snapshots::api_dir();
    let openapi_file = root.join("openapi.json");
    let tools_file = root.join("mcp-tools.json");
    if only_missing && openapi_file.is_file() && (!daemon::MCP_ENABLED || tools_file.is_file()) {
        return Ok(());
    }
    let (openapi, tools) = snapshots::snapshots()?;
    std::fs::create_dir_all(&root)?;
    write(&openapi_file, &openapi, only_missing)?;
    if let Some(tools) = tools {
        write(&tools_file, &tools, only_missing)?;
    }
    Ok(())
}

fn write(path: &std::path::Path, text: &str, only_missing: bool) -> std::io::Result<()> {
    let mut temporary = tempfile::NamedTempFile::new_in(snapshots::api_dir())?;
    temporary.write_all(text.as_bytes())?;
    if only_missing {
        match temporary.persist_noclobber(path) {
            Ok(_) => Ok(()),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error.error),
        }
    } else {
        temporary
            .persist(path)
            .map(|_| ())
            .map_err(|error| error.error)
    }
}
