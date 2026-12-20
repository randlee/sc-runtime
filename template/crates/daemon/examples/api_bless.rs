//! Writes the generated project's API snapshots.

use std::{fs, io, path::Path};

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

fn write(path: &Path, text: &str, only_missing: bool) -> io::Result<()> {
    if only_missing && path.exists() {
        return Ok(());
    }
    let staging = tempfile::tempdir_in(snapshots::api_dir())?;
    let snapshot = staging.path().join("snapshot");
    fs::write(&snapshot, text)?;
    if only_missing {
        match fs::hard_link(snapshot, path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            result => result,
        }
    } else {
        fs::rename(snapshot, path)
    }
}
