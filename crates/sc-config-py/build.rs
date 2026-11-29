//! Derive the public kind inventory from the dependency's actual Rust enum.
//! Reading the dependency path from Cargo.toml also works in maturin's sdist,
//! which can relocate path dependencies. No nested Cargo invocation is needed.

use std::error::Error;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let manifest: toml::Value = toml::from_str(&std::fs::read_to_string(root.join("Cargo.toml"))?)?;
    let dependency = manifest
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .and_then(|table| {
            table.values().find(|value| {
                value.get("package").and_then(toml::Value::as_str) == Some("sc-config")
            })
        })
        .and_then(|value| value.get("path"))
        .and_then(toml::Value::as_str)
        .ok_or("sc-config's path dependency is missing")?;
    let path = root.join(dependency).join("src/error.rs");
    println!("cargo:rerun-if-changed={}", path.display());
    println!("cargo:rerun-if-changed=Cargo.toml");
    let syntax = syn::parse_file(&std::fs::read_to_string(path)?)?;
    let variants: Vec<String> = syntax
        .items
        .into_iter()
        .find_map(|item| match item {
            syn::Item::Enum(item) if item.ident == "ConfigError" => Some(
                item.variants
                    .into_iter()
                    .map(|variant| variant.ident.to_string())
                    .collect(),
            ),
            _ => None,
        })
        .ok_or("ConfigError enum is missing from sc-config")?;
    let output = PathBuf::from(std::env::var("OUT_DIR")?).join("error_variants.rs");
    std::fs::write(
        output,
        format!("pub const ERROR_VARIANTS: &[&str] = &{variants:?};\n"),
    )?;
    Ok(())
}
