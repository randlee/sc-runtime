//! REQ-RUN-0714 (D16). Compare the documented codes with the actual catalog.
#[test]
fn documented_codes_match_catalog() {
    let name = env!("CARGO_PKG_NAME");
    let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let path = match name {
        "sc-runtime" | "sc-runtime-desktop" | "sc-transport" => docs.join(name).join("errors.md"),
        _ => docs.join("errors").join(format!("{name}.md")),
    };
    let page = std::fs::read_to_string(path).expect("published error-code document");
    let mut documented: Vec<_> = page
        .lines()
        .filter_map(|line| {
            line.strip_prefix("- `")
                .or_else(|| line.strip_prefix("| `"))
        })
        .map(|row| row.split_once('`').expect("code in backticks").0)
        .collect();
    let mut declared: Vec<_> = super::CATALOG
        .errors
        .iter()
        .map(|entry| entry.code.wire())
        .collect();
    documented.sort_unstable();
    declared.sort_unstable();
    assert_eq!(documented, declared);
}
