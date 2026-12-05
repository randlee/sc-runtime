//! Enforce the explicitly selected upstream SQLite items, including cfg and visibility.
use proc_macro2::{Group, Ident, TokenStream, TokenTree};
use quote::ToTokens;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::Path,
    process::Command,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    revision: String,
    files: Vec<Selection>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    upstream: String,
    target: String,
    items: Vec<String>,
}

fn rename(tokens: TokenStream) -> TokenStream {
    tokens
        .into_iter()
        .map(|token| match token {
            TokenTree::Ident(ident) => match ident.to_string().strip_prefix("Atm") {
                Some(suffix) => {
                    TokenTree::Ident(Ident::new(&format!("Storage{suffix}"), ident.span()))
                }
                None => TokenTree::Ident(ident),
            },
            TokenTree::Group(group) => {
                TokenTree::Group(Group::new(group.delimiter(), rename(group.stream())))
            }
            other => other,
        })
        .collect()
}

fn insert(
    items: &mut BTreeMap<String, TokenStream>,
    name: String,
    tokens: TokenStream,
) -> Result<(), Box<dyn Error>> {
    if items.insert(name.clone(), tokens).is_some() {
        return Err(format!("ambiguous item selector: {name}").into());
    }
    Ok(())
}

fn inventory(source: &str) -> Result<BTreeMap<String, TokenStream>, Box<dyn Error>> {
    let mut items = BTreeMap::new();
    for item in syn::parse_file(source)?.items {
        let selector = match &item {
            syn::Item::Const(x) => Some(format!("const:{}", x.ident)),
            syn::Item::Static(x) => Some(format!("static:{}", x.ident)),
            syn::Item::Enum(x) => Some(format!("enum:{}", x.ident)),
            syn::Item::Struct(x) => Some(format!("struct:{}", x.ident)),
            syn::Item::Type(x) => Some(format!("type:{}", x.ident)),
            syn::Item::Fn(x) => Some(format!("fn:{}", x.sig.ident)),
            syn::Item::Impl(block) => {
                let owner = block.self_ty.to_token_stream().to_string();
                let owner = match &block.trait_ {
                    Some((_, path, _)) => format!("{} for {owner}", path.to_token_stream()),
                    None => owner,
                };
                for member in &block.items {
                    if let syn::ImplItem::Fn(function) = member {
                        // Compare a method in its original impl context: attributes,
                        // generic bounds, trait and self type remain protected too.
                        let mut single = block.clone();
                        single.items = vec![member.clone()];
                        insert(
                            &mut items,
                            format!("method:{owner}::{}", function.sig.ident),
                            single.into_token_stream(),
                        )?;
                    }
                }
                None
            }
            _ => None,
        };
        if let Some(selector) = selector {
            insert(&mut items, selector, item.into_token_stream())?;
        }
    }
    Ok(items)
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: sqlite-copy-check <upstream-repository> <selection.json>".into());
    }
    let manifest_path = Path::new(&args[1]);
    let manifest: Manifest = serde_json::from_str(&fs::read_to_string(manifest_path)?)?;
    if manifest.revision != "08db61f4f4e5057b1f6b77301a9a6766b2224a1d" || manifest.files.is_empty()
    {
        return Err("selection must use the approved upstream revision and contain files".into());
    }
    let copied_root = Path::new("crates/sc-runtime-db-sqlite/src/copied");
    let actual_files: BTreeSet<_> = fs::read_dir(copied_root)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    let selected_files: BTreeSet<_> = manifest
        .files
        .iter()
        .map(|selection| Path::new(&selection.target).to_path_buf())
        .collect();
    if actual_files != selected_files || selected_files.len() != manifest.files.len() {
        return Err(
            "every copied file must have exactly one selection; extra or missing file".into(),
        );
    }
    let mut checked = 0;
    for selection in manifest.files {
        let output = Command::new("git")
            .args([
                "-C",
                &args[0],
                "show",
                &format!("{}:{}", manifest.revision, selection.upstream),
            ])
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "upstream read failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        let upstream = inventory(&String::from_utf8(output.stdout)?)?;
        if selection.items.is_empty() {
            return Err(format!("empty selection: {}", selection.upstream).into());
        }
        let mut expected = TokenStream::new();
        for name in &selection.items {
            let tokens = upstream
                .get(name)
                .ok_or_else(|| format!("missing upstream item {}:{name}", selection.upstream))?;
            expected.extend(rename(tokens.clone()));
            checked += 1;
        }
        let target = Path::new(&selection.target);
        let actual = syn::parse_file(&fs::read_to_string(target)?)?.into_token_stream();
        if actual.to_string() != expected.to_string() {
            return Err(format!("copied item tokens differ: {}", target.display()).into());
        }
    }
    println!("SQLite copy check: {checked} items");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("SQLite copy check failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_changes_identifiers_but_preserves_strings_cfg_and_visibility() {
        let source =
            "#[cfg(test)] pub(crate) fn AtmCall() { let _ = AtmError::new(\"AtmError\"); }";
        let tokens = inventory(source).unwrap().remove("fn:AtmCall").unwrap();
        let expected =
            "#[cfg(test)] pub(crate) fn StorageCall() { let _ = StorageError::new(\"AtmError\"); }";
        assert_eq!(
            rename(tokens).to_string(),
            syn::parse_file(expected)
                .unwrap()
                .into_token_stream()
                .to_string()
        );
    }

    #[test]
    fn changed_visibility_or_cfg_is_a_token_difference() {
        let original = "#[cfg(test)] pub(crate) struct Core { value: u64 }";
        let tokens = syn::parse_file(original)
            .unwrap()
            .into_token_stream()
            .to_string();
        for changed in [
            original.replace("pub(crate)", "pub"),
            original.replace("#[cfg(test)]", ""),
        ] {
            assert_ne!(
                tokens,
                syn::parse_file(&changed)
                    .unwrap()
                    .into_token_stream()
                    .to_string()
            );
        }
    }

    #[test]
    fn method_selection_retains_impl_bounds() {
        let source = "impl<T: Send> Core<T> { pub(crate) fn run(&self) {} fn other(&self) {} }";
        let map = inventory(source).unwrap();
        let selected = map["method:Core < T >::run"].to_string();
        assert!(selected.contains("T : Send"));
        assert!(!selected.contains("other"));
    }
}
