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
    upstream_files: Vec<String>,
    files: Vec<Selection>,
    #[serde(default)]
    defect_fixes: Vec<DefectFix>,
    #[serde(default)]
    omissions: Vec<Omission>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    upstream: String,
    target: String,
    items: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Omission {
    upstream: String,
    items: Vec<String>,
    reason: String,
}

fn check_omissions(repository: &str, manifest: &Manifest) -> Result<(), Box<dyn Error>> {
    let selected: BTreeSet<_> = manifest
        .files
        .iter()
        .flat_map(|file| {
            file.items
                .iter()
                .map(|item| (file.upstream.as_str(), item.as_str()))
        })
        .collect();
    let mut omitted = BTreeSet::new();
    for omission in &manifest.omissions {
        if omission.reason.trim().is_empty() || omission.items.is_empty() {
            return Err("an omission needs explicit items and its approved reason".into());
        }
        let originals = upstream_items(repository, &manifest.revision, &omission.upstream)?;
        for item in &omission.items {
            let key = (omission.upstream.as_str(), item.as_str());
            if !originals.contains_key(item) || selected.contains(&key) || !omitted.insert(key) {
                return Err(format!(
                    "missing, selected or duplicate omission: {}:{item}",
                    omission.upstream
                )
                .into());
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DefectFix {
    #[serde(default)]
    qualification_group: Option<String>,
    #[serde(default)]
    replaced_items: Vec<String>,
    upstream: String,
    target: String,
    item: String,
    test: String,
    evidence_revision: String,
    fixed_item: String,
    decision: String,
    upstream_log: String,
    fixed_log: String,
    remove_when: String,
}

fn named_tests(items: &[syn::Item], name: &str) -> usize {
    items
        .iter()
        .map(|item| match item {
            syn::Item::Fn(function) => usize::from(
                function.sig.ident == name
                    && function.attrs.iter().any(|attr| {
                        attr.path()
                            .segments
                            .last()
                            .is_some_and(|segment| segment.ident == "test")
                    }),
            ),
            syn::Item::Mod(module) => module
                .content
                .as_ref()
                .map_or(0, |(_, items)| named_tests(items, name)),
            _ => 0,
        })
        .sum()
}

fn upstream_items(
    repository: &str,
    revision: &str,
    path: &str,
) -> Result<BTreeMap<String, TokenStream>, Box<dyn Error>> {
    let output = Command::new("git")
        .args(["-C", repository, "show", &format!("{revision}:{path}")])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "upstream read failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    inventory(&String::from_utf8(output.stdout)?)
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
            syn::Item::Trait(x) => Some(format!("trait:{}", x.ident)),
            syn::Item::Fn(x) => Some(format!("fn:{}", x.sig.ident)),
            syn::Item::Impl(block) => {
                let owner = block.self_ty.to_token_stream().to_string();
                let owner = match &block.trait_ {
                    Some((_, path, _)) => format!("{} for {owner}", path.to_token_stream()),
                    None => owner,
                };
                for member in &block.items {
                    let selector = match member {
                        syn::ImplItem::Fn(x) => Some(format!("method:{owner}::{}", x.sig.ident)),
                        syn::ImplItem::Const(x) => {
                            Some(format!("associated-const:{owner}::{}", x.ident))
                        }
                        syn::ImplItem::Type(x) => {
                            Some(format!("associated-type:{owner}::{}", x.ident))
                        }
                        _ => None,
                    };
                    if let Some(selector) = selector {
                        // Compare a method in its original impl context: attributes,
                        // generic bounds, trait and self type remain protected too.
                        let mut single = block.clone();
                        single.items = vec![member.clone()];
                        insert(&mut items, selector, single.into_token_stream())?;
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

fn check_classifications(repository: &str, manifest: &Manifest) -> Result<(), Box<dyn Error>> {
    let mut classes = BTreeMap::new();
    let mut classify = |path, item, class| -> Result<(), Box<dyn Error>> {
        if classes.insert((path, item), class).is_some() {
            return Err(format!("upstream item classified twice: {path}:{item}").into());
        }
        Ok(())
    };
    for file in &manifest.files {
        for item in &file.items {
            classify(file.upstream.as_str(), item.as_str(), "copied")?;
        }
    }
    for omission in &manifest.omissions {
        for item in &omission.items {
            classify(omission.upstream.as_str(), item.as_str(), "omitted")?;
        }
    }
    for defect in &manifest.defect_fixes {
        let class = if defect.qualification_group.is_some() {
            "qualification-group"
        } else {
            "defect-fix"
        };
        classify(defect.upstream.as_str(), defect.item.as_str(), class)?;
        if !defect.replaced_items.is_empty() && defect.qualification_group.is_none() {
            return Err("replaced support items require a qualified coupled group".into());
        }
        let current = inventory(&fs::read_to_string(&defect.target)?)?;
        for item in &defect.replaced_items {
            if current.contains_key(item) {
                return Err(format!("replaced item still exists: {item}").into());
            }
            classify(
                defect.upstream.as_str(),
                item.as_str(),
                "qualification-group",
            )?;
        }
    }
    let paths: BTreeSet<_> = manifest.upstream_files.iter().map(String::as_str).collect();
    if paths.is_empty() || paths.len() != manifest.upstream_files.len() {
        return Err("named upstream files must be nonempty and unique".into());
    }
    if classes.keys().any(|(path, _)| !paths.contains(path)) {
        return Err("classification names an undeclared upstream file".into());
    }
    for path in &paths {
        let original = upstream_items(repository, &manifest.revision, path)?;
        let missing: Vec<_> = original
            .keys()
            .filter(|item| !classes.contains_key(&(*path, item.as_str())))
            .collect();
        if !missing.is_empty() {
            return Err(format!("unclassified upstream items in {path}: {missing:?}").into());
        }
        for (declared_path, item) in classes.keys() {
            if declared_path == path && !original.contains_key(*item) {
                return Err(format!("classification has no upstream item: {path}:{item}").into());
            }
        }
    }
    let mut counts = BTreeMap::new();
    for class in classes.values() {
        *counts.entry(class).or_insert(0usize) += 1;
    }
    println!(
        "SQLite classifications: {counts:?}; total={}, files={}",
        classes.len(),
        paths.len()
    );
    Ok(())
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
    check_omissions(&args[0], &manifest)?;
    check_classifications(&args[0], &manifest)?;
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
        let upstream = upstream_items(&args[0], &manifest.revision, &selection.upstream)?;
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
    for defect in &manifest.defect_fixes {
        if defect.decision != "needs Rand/upstream" {
            return Err("a defect record is not approval to change copied code".into());
        }
        for log in [&defect.upstream_log, &defect.fixed_log] {
            if !Path::new(log).is_file() {
                return Err(format!("missing defect qualification log: {log}").into());
            }
        }
        let original = upstream_items(&args[0], &manifest.revision, &defect.upstream)?;
        let original = original
            .get(&defect.item)
            .ok_or("defect has no upstream counterpart")?;
        let source = fs::read_to_string(&defect.target)?;
        let current = inventory(&source)?;
        let current = current
            .get(&defect.item)
            .ok_or("missing declared defect item")?;
        let fixed = syn::parse_file(&defect.fixed_item)?
            .into_token_stream()
            .to_string();
        if current.to_string() != fixed
            || current.to_string() == rename(original.clone()).to_string()
        {
            return Err(format!(
                "defect item changed or no longer differs from upstream: {}",
                defect.item
            )
            .into());
        }
        let test_name = defect
            .test
            .rsplit("::")
            .next()
            .ok_or("missing regression name")?;
        if named_tests(&syn::parse_file(&source)?.items, test_name) != 1 {
            return Err(format!("expected one declared regression test: {}", defect.test).into());
        }
        println!(
            "PENDING {}: defect-fix {} in {} qualified by {} at {} (not ratified)",
            defect.decision,
            defect.item,
            defect
                .qualification_group
                .as_deref()
                .unwrap_or("single-item swap"),
            defect.test,
            defect.evidence_revision
        );
        println!(
            "Qualification logs: {}, {}; remove when {}",
            defect.upstream_log, defect.fixed_log, defect.remove_when
        );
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

    #[test]
    fn inventory_covers_contract_traits_and_associated_constants() {
        let source = "pub trait Lane: Send { fn run(&self); } impl<T: Send> Core<T> { const NONE: usize = usize::MAX; }";
        let map = inventory(source).unwrap();
        assert_eq!(map.len(), 2);
        assert!(map["trait:Lane"].to_string().contains("fn run"));
        let constant = map["associated-const:Core < T >::NONE"].to_string();
        assert!(constant.contains("T : Send"));
        assert!(constant.contains("usize :: MAX"));
    }
}
