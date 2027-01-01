//! Optional expected tables supplied by generated store extensions.

use std::path::Path;

pub fn extra_tables(path: &Path) -> Vec<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => panic!("cannot read membership fixture {}: {error}", path.display()),
    }
}
