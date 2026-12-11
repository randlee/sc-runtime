//! Rust-side reference for the Python/Rust byte-identity acceptance test.

use std::{error::Error, io, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args_os().nth(1).ok_or("expected output path")?;
    let value = serde_json::from_reader(io::stdin().lock())?;
    sc_config::write_file(Path::new(&path), &value)?;
    Ok(())
}
