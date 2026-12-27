use super::support;

use sc_config::{AppName, ConfigError, FileSource, Layers, StandardContext, StandardLayers};
use serde_json::{Value, json};
use support::{TempDir, write_file};

fn read(dir: &TempDir, name: &str, bytes: impl AsRef<[u8]>) -> Result<Value, sc_error::Error> {
    write_file(dir.path(), name, bytes);
    Layers::new()
        .push(FileSource::new(dir.path().join(name)))
        .load()
}

#[cfg(feature = "yaml")]
fn standard(dir: &TempDir) -> StandardLayers {
    StandardLayers::new(
        StandardContext::new(
            AppName::new("family").unwrap(),
            vec![AppName::new("p").unwrap()],
            vec![],
        )
        .with_home(dir.path()),
    )
}

#[cfg(any(feature = "yaml", feature = "toml"))]
fn parse_error(dir: &TempDir, name: &str, bytes: impl AsRef<[u8]>) -> sc_error::Error {
    let error = read(dir, name, bytes).unwrap_err();
    assert_eq!(error.code().wire(), "CFG.PARSE", "{error}");
    assert!(
        error
            .to_string()
            .contains(&dir.path().join(name).display().to_string())
    );
    error
}

#[cfg(feature = "toml")]
#[test]
fn toml_parse_error_does_not_expose_source_line() {
    let dir = TempDir::new();
    let error = parse_error(
        &dir,
        "secret.toml",
        "valid = 1\nsecret = [SENTINEL_SECRET\n",
    );
    let text = error.to_string();
    assert!(!error.to_json().contains("SENTINEL_SECRET"));
    assert!(!text.contains("SENTINEL_SECRET"), "{text}");
    assert!(!text.contains('\n'), "{text}");
    assert!(
        matches!(sc_config::ConfigError::of(&error).unwrap(), ConfigError::Parse { line: 2, column, .. } if column > 0)
    );
}

#[test]
fn unknown_extensions_and_json_duplicates_keep_existing_behavior() {
    let dir = TempDir::new();
    for name in ["a", "a.conf", "a.JSON"] {
        assert_eq!(
            read(&dir, name, r#"{"a":1,"a":2}"#).unwrap(),
            json!({"a":2})
        );
    }
}

#[test]
fn disabled_formats_fail_before_optional_missing_check() {
    let dir = TempDir::new();
    let disabled = [
        ("yaml", "yaml", cfg!(feature = "yaml")),
        ("yml", "yaml", cfg!(feature = "yaml")),
        ("toml", "toml", cfg!(feature = "toml")),
    ];
    for (extension, feature, enabled) in disabled {
        if enabled {
            continue;
        }
        for present in [false, true] {
            let extension = extension.to_ascii_uppercase();
            let path = dir.path().join(format!("{present}.{extension}"));
            if present {
                std::fs::write(&path, "{}").unwrap();
            }
            let error = Layers::new()
                .push(FileSource::new(&path).optional())
                .load::<Value>()
                .unwrap_err();
            assert_eq!(error.code().wire(), "CFG.UNSUPPORTED_FORMAT");
            assert!(error.to_string().contains(feature));
            assert!(error.to_string().contains(&path.display().to_string()));
            match sc_config::ConfigError::of(&error).unwrap() {
                ConfigError::UnsupportedFormat {
                    path: actual,
                    extension: actual_ext,
                    feature: actual_feature,
                } => {
                    assert_eq!(actual, path.to_string_lossy());
                    assert_eq!(actual_ext, extension);
                    assert_eq!(actual_feature, feature);
                }
                other => panic!("{other}"),
            }
        }
    }
}

#[test]
fn loader_keeps_its_json_names() {
    let dir = TempDir::new();
    write_file(dir.path(), "default.yaml", "a: 1");
    assert!(matches!(
        ConfigError::of(&support::load_value(dir.path(), "p", &[]).unwrap_err()),
        Some(ConfigError::MissingDefault { .. })
    ));
    write_file(dir.path(), "default.json", r#"{"a":2}"#);
    write_file(dir.path(), "local.toml", "a = 3");
    assert_eq!(
        support::load_value(dir.path(), "p", &[]).unwrap(),
        json!({"a":2})
    );
}

#[test]
fn project_ignores_disabled_extensions() {
    let dir = TempDir::new();
    let folder = dir.path().join(".family");
    std::fs::create_dir(&folder).unwrap();
    write_file(&folder, "p.json", r#"{"a":2}"#);
    if !cfg!(feature = "yaml") {
        write_file(&folder, "p.yaml", "a: 3");
        write_file(&folder, "p.yml", "a: 4");
    }
    if !cfg!(feature = "toml") {
        write_file(&folder, "p.toml", "a = 5");
    }
    let context = StandardContext::new(
        AppName::new("family").unwrap(),
        vec![AppName::new("p").unwrap()],
        vec![],
    )
    .with_project_root(dir.path());
    assert_eq!(
        StandardLayers::new(context)
            .project()
            .load::<Value>()
            .unwrap(),
        json!({"a":2})
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_core_schema_bom_and_case_insensitive_extensions() {
    let dir = TempDir::new();
    let value = read(&dir, "a.YmL", "\u{feff}country: NO\nflag: yes\nid: 0123\nwhen: 2001-12-14\na: ~\nb: null\nc: true\nd: -0123\n").unwrap();
    assert_eq!(
        value,
        json!({"country":"NO","flag":"yes","id":123,"when":"2001-12-14","a":null,"b":null,"c":true,"d":-123})
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_empty_nested_collections_and_anchors_preserve_shape() {
    let dir = TempDir::new();
    for (input, expected) in [
        (
            "empty_sequence: &s []\nempty_mapping: &m {}\nnested: [*s, *m, {a: [[], {}]}]\n",
            json!({"empty_sequence":[],"empty_mapping":{},"nested":[[],{},{"a":[[],{}]}]}),
        ),
        (
            "[&s [], &m {}, {nested: [*s, *m]}]",
            json!([[],{}, {"nested":[[],{}]}]),
        ),
    ] {
        assert_eq!(read(&dir, "collections.yaml", input).unwrap(), expected);
    }
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_rejects_disallowed_documents_and_values() {
    let dir = TempDir::new();
    for input in [
        "",
        " # only a comment\n",
        "---\n",
        "a: 1\n---\nb: 2",
        "a: 1\na: 2",
        "a: {b: 1, b: 2}",
        "a: &a {x: 1}\nb: {<<: *a}",
        "a: !!binary SGk=",
        "a: !!timestamp 2001-12-14",
        "a: !!seq scalar",
        "a: !!map scalar",
        "a: !custom hi",
        "1: a",
        "true: a",
        "[a]: b",
        "a: .inf",
        "a: -.inf",
        "a: +.Inf",
        "a: .NaN",
        "a: .NAN",
        "a: .nan",
        "a: 18446744073709551616",
        "a: -9223372036854775809",
        "a: 0x10000000000000000",
        "a: !!int 18446744073709551616",
    ] {
        parse_error(&dir, "bad.yaml", input);
    }
    for input in [
        "null",
        "~",
        "\"\"",
        "---\n\"\"\n",
        "!!str",
        "a: null",
        "a: \"18446744073709551616\"",
        "a: !!str 18446744073709551616",
        "a: 18446744073709551615\nb: -9223372036854775808",
    ] {
        assert!(read(&dir, "ok.yaml", input).is_ok(), "{input}");
    }
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_alias_and_depth_boundaries_are_exact() {
    let dir = TempDir::new();
    for aliases in [64, 65] {
        let input = format!("a: &a 1\nb: [{}]", vec!["*a"; aliases].join(","));
        if aliases == 64 {
            assert!(read(&dir, "a.yaml", input).is_ok());
        } else {
            parse_error(&dir, "a.yaml", input);
        }
    }
    for depth in [64, 65] {
        let input = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
        if depth == 64 {
            assert!(read(&dir, "a.yaml", input).is_ok());
        } else {
            parse_error(&dir, "a.yaml", input);
        }
        let input = format!("{}0{}", "{a: ".repeat(depth), "}".repeat(depth));
        if depth == 64 {
            assert!(read(&dir, "a.yaml", input).is_ok());
        } else {
            parse_error(&dir, "a.yaml", input);
        }
        // Alias expansion adds depth that is not visible in the raw event stream.
        let input = format!(
            "a: &a [0]\nb: {}*a{}",
            "[".repeat(depth - 2),
            "]".repeat(depth - 2)
        );
        if depth == 64 {
            assert!(read(&dir, "a.yaml", input).is_ok());
        } else {
            parse_error(&dir, "a.yaml", input);
        }
    }
}

#[cfg(feature = "toml")]
#[test]
fn toml_dates_bom_and_rejections() {
    let dir = TempDir::new();
    assert_eq!(
        read(
            &dir,
            "a.ToMl",
            "\u{feff}d = 1979-05-27T07:32:00Z\ndate = 1979-05-27\ntime = 07:32:00\n"
        )
        .unwrap(),
        json!({"d":"1979-05-27T07:32:00Z","date":"1979-05-27","time":"07:32:00"})
    );
    for input in [
        "a = 1\na = 2",
        "a = nan",
        "a = inf",
        "a = -inf",
        "a = 18446744073709551616",
    ] {
        parse_error(&dir, "bad.toml", input);
    }
    for depth in [64, 65] {
        // The document table is one nesting level.
        let input = format!("a = {}0{}", "[".repeat(depth - 1), "]".repeat(depth - 1));
        if depth == 64 {
            assert!(read(&dir, "a.toml", input).is_ok());
        } else {
            parse_error(&dir, "a.toml", input);
        }
        let input = format!("{} = 0", vec!["a"; depth].join("."));
        if depth == 64 {
            assert!(read(&dir, "a.toml", input).is_ok());
        } else {
            parse_error(&dir, "a.toml", input);
        }
    }
}

#[cfg(feature = "toml")]
#[test]
fn toml_integers_cover_i64_and_u64_and_reject_beyond() {
    let dir = TempDir::new();
    assert_eq!(
        read(
            &dir,
            "a.toml",
            "min = -9223372036854775808\n\
             imax = 9223372036854775807\n\
             above = 9223372036854775808\n\
             umax = 18446744073709551615\n\
             grouped = +18_446_744_073_709_551_615\n\
             hex = 0xFFFF_FFFF_FFFF_FFFF\n\
             oct = 0o1777777777777777777777\n\
             bin = 0b1000000000000000000000000000000000000000000000000000000000000000\n\
             nested = [{ v = 18446744073709551615 }]\n\
             f = 1.5\n"
        )
        .unwrap(),
        json!({
            "min": i64::MIN,
            "imax": i64::MAX,
            "above": 9_223_372_036_854_775_808_u64,
            "umax": u64::MAX,
            "grouped": u64::MAX,
            "hex": u64::MAX,
            "oct": u64::MAX,
            "bin": 9_223_372_036_854_775_808_u64,
            "nested": [{"v": u64::MAX}],
            "f": 1.5,
        })
    );
    for (input, expected_column) in [
        ("a = 1\nb = 18446744073709551616", 5),
        ("a = 1\nb = -9223372036854775809", 5),
        ("a = 1\nb = 0x10000000000000000", 5),
        ("a = 1\nb = [1, 18446744073709551616]", 9),
        ("a = 1\nb = 1e999", 5),
        ("a = 1\nb = nan", 5),
    ] {
        match ConfigError::of(&parse_error(&dir, "bad.toml", input)).unwrap() {
            ConfigError::Parse { line, column, .. } => {
                assert_eq!((line, column), (2, expected_column), "{input}");
            }
            other => panic!("{other}"),
        }
    }
}

#[cfg(any(feature = "yaml", feature = "toml"))]
#[test]
fn non_utf8_and_parser_locations_are_typed() {
    let dir = TempDir::new();
    let cases = [
        ("yaml", cfg!(feature = "yaml"), "a: 1\nb: [}"),
        ("toml", cfg!(feature = "toml"), "a = 1\nb = }"),
    ];
    for (ext, enabled, malformed) in cases {
        if !enabled {
            continue;
        }
        let name = format!("a.{ext}");
        match ConfigError::of(&parse_error(&dir, &name, [0xff, 0xfe])).unwrap() {
            ConfigError::Parse { line, column, .. } => assert_eq!((line, column), (0, 0)),
            other => panic!("{other}"),
        }
        let error = parse_error(&dir, &name, malformed);
        match sc_config::ConfigError::of(&error).unwrap() {
            ConfigError::Parse { line, column, .. } => {
                assert_eq!(line, 2);
                assert!(column > 0);
            }
            other => panic!("{other}"),
        }
    }
}

#[cfg(feature = "yaml")]
#[test]
fn standard_ambiguity_lists_all_paths_and_local_stems_remain_distinct() {
    let dir = TempDir::new();
    for names in [["p.json", "p.yaml"], ["p.yaml", "p.yml"]] {
        for name in names {
            write_file(dir.path(), name, "{}");
        }
        let error = standard(&dir).user().load::<Value>().unwrap_err();
        assert_eq!(error.code().wire(), "CFG.AMBIGUOUS_FILE");
        let mut expected: Vec<_> = names.iter().map(|name| dir.path().join(name)).collect();
        expected.sort();
        for path in &expected {
            assert!(error.to_string().contains(&path.display().to_string()));
        }
        assert_eq!(
            ConfigError::of(&error).unwrap().to_string(),
            error.to_string()
        );
        match sc_config::ConfigError::of(&error).unwrap() {
            ConfigError::AmbiguousFile { .. } => assert_eq!(
                support::detail_list(&error, "paths"),
                expected
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
            ),
            other => panic!("{other}"),
        }
        for name in names {
            std::fs::remove_file(dir.path().join(name)).unwrap();
        }
    }
    write_file(dir.path(), "p.yaml", "a: 1\nb: 1");
    write_file(dir.path(), "p.local.json", r#"{"a":2}"#);
    assert_eq!(
        standard(&dir).user().load::<Value>().unwrap(),
        json!({"a":2,"b":1})
    );
}

#[cfg(all(feature = "yaml", feature = "toml"))]
#[test]
fn formats_share_merge_provenance_accepts_and_deserialization() {
    let dir = TempDir::new();
    let documents = [
        ("a.json", r#"{"a":{"b":1,"c":[true,"x"]},"d":2}"#),
        ("a.yaml", "a: {b: 1, c: [true, x]}\nd: 2"),
        ("a.toml", "d = 2\n[a]\nb = 1\nc = [true, 'x']"),
    ];
    let mut expected = None;
    for (name, text) in documents {
        write_file(dir.path(), name, text);
        let path = dir.path().join(name);
        let resolved = Layers::new()
            .push(FileSource::new(&path))
            .push(sc_config::ValueSource::new(
                sc_config::Source::flag("flags"),
                json!({"a":{"b":3}}),
            ))
            .resolve()
            .unwrap();
        let rows: Vec<_> = resolved
            .rows()
            .into_iter()
            .map(|row| {
                if row.source.kind == sc_config::SourceKind::File {
                    assert_eq!(row.source, sc_config::Source::file(&path));
                }
                (row.path, row.value, row.source.kind)
            })
            .collect();
        assert_eq!(
            resolved.deserialize::<Value>().unwrap(),
            json!({"a":{"b":3,"c":[true,"x"]},"d":2})
        );
        if let Some(expected) = &expected {
            assert_eq!(&rows, expected);
        } else {
            expected = Some(rows);
        }
        let error = Layers::new()
            .push(FileSource::new(&path).accepts([["a"]]))
            .load::<Value>()
            .unwrap_err();
        assert!(
            matches!(sc_config::ConfigError::of(&error).unwrap(), ConfigError::UnknownKey { key, .. } if key == "d")
        );
    }
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_aliases_and_core_tags_preserve_exact_values() {
    let dir = TempDir::new();
    assert_eq!(read(&dir, "a.yaml", "a: &a {x: 0123}\nb: *a\nc: !!int '0123'\nd: !!str 0123\ne: !!float 1\nf: !!bool true\ng: !!null null\nh: \"\"\ni: |\n  quoted text\n").unwrap(),
        json!({"a":{"x":123},"b":{"x":123},"c":123,"d":"0123","e":1.0,"f":true,"g":null,"h":"","i":"quoted text\n"}));
    for input in [
        "a: !!bool invalid",
        "a: !!seq scalar",
        "a: !!map scalar",
        "a: !!int nope",
        "a: !!str [b]",
        "a: !!str {b: c}",
        "a: &a [*a]",
        "---\n---\n",
        "a: 1\n---\n",
    ] {
        parse_error(&dir, "bad.yaml", input);
    }
}

#[cfg(all(feature = "yaml", feature = "toml"))]
#[test]
fn project_probes_every_enabled_extension_and_all_competing_paths() {
    let dir = TempDir::new();
    let folder = dir.path().join(".family");
    std::fs::create_dir(&folder).unwrap();
    let context = || {
        StandardContext::new(
            AppName::new("family").unwrap(),
            vec![AppName::new("p").unwrap()],
            vec![],
        )
        .with_project_root(dir.path())
    };
    for (name, value) in [
        ("p.json", "{}"),
        ("p.yaml", "{}"),
        ("p.yml", "{}"),
        ("p.toml", ""),
    ] {
        write_file(&folder, name, value);
    }
    let error = StandardLayers::new(context())
        .project()
        .load::<Value>()
        .unwrap_err();
    match sc_config::ConfigError::of(&error).unwrap() {
        ConfigError::AmbiguousFile { .. } => assert_eq!(
            support::detail_list(&error, "paths"),
            ["p.json", "p.toml", "p.yaml", "p.yml"]
                .map(|name| folder.join(name).display().to_string())
        ),
        other => panic!("{other}"),
    }
    for name in ["p.json", "p.yaml", "p.yml"] {
        std::fs::remove_file(folder.join(name)).unwrap();
    }
    write_file(&folder, "p.toml", "a = 1\n");
    write_file(&folder, "p.local.yaml", "a: 2\n");
    assert_eq!(
        StandardLayers::new(context())
            .local()
            .project()
            .load::<Value>()
            .unwrap(),
        json!({"a":2})
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_plain_strings_do_not_get_reparsed_as_documents() {
    let dir = TempDir::new();
    assert_eq!(
        read(
            &dir,
            "a.yaml",
            "a: ---\nb: ...\nc: 1e2\nd: 1.0\ne: -0.5\nf: 0xFF\ng: 0o77\nh: NaN\ni: e\nj: .\nk: .iNF\nl: .nAn\nm: ++.inf\nn: -0x10\no: +0o77\n"
        )
        .unwrap(),
        json!({"a":"---","b":"...","c":100.0,"d":1.0,"e":-0.5,"f":255,"g":63,"h":"NaN","i":"e","j":".","k":".iNF","l":".nAn","m":"++.inf","n":"-0x10","o":"+0o77"})
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_anchor_retention_is_bounded_without_alias_uses() {
    let dir = TempDir::new();
    // Each enclosing anchor retains another copy of the same large sequence.
    // Raw input stays below the node/depth limits and contains no alias uses.
    let mut input = (0..62).map(|i| format!("&a{i} [")).collect::<String>();
    input.push_str(&vec!["0"; 5_000].join(","));
    input.push_str(&"]".repeat(62));
    let error = read(&dir, "anchors.yaml", input)
        .expect_err("retained anchor copies must share the YAML allocation budget");
    assert_eq!(error.code().wire(), "CFG.PARSE");
    assert!(
        matches!(sc_config::ConfigError::of(&error).unwrap(), ConfigError::Parse { message, .. } if message.contains("budget"))
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_nested_anchor_copies_preserve_values_within_budget() {
    let dir = TempDir::new();
    let value = read(
        &dir,
        "anchors.yaml",
        "a: &outer [&inner [1, 2]]\nb: *outer\nc: *inner\n",
    )
    .unwrap();
    assert_eq!(value, json!({"a": [[1, 2]], "b": [[1, 2]], "c": [1, 2]}));
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_expansion_is_bounded_before_copying_alias_values() {
    let dir = TempDir::new();
    let mut input = String::from("a0: &a0 [0]\n");
    for i in 1..20 {
        input.push_str(&format!("a{i}: &a{i} [*a{}, *a{}]\n", i - 1, i - 1));
    }
    let error = parse_error(&dir, "bomb.yaml", input);
    assert!(error.to_string().contains("budget"));
}

#[test]
fn enabled_formats_reject_directories_even_when_optional() {
    let dir = TempDir::new();
    for (ext, enabled) in [
        ("json", true),
        ("yaml", cfg!(feature = "yaml")),
        ("toml", cfg!(feature = "toml")),
    ] {
        if !enabled {
            continue;
        }
        let path = dir.path().join(format!("directory.{ext}"));
        std::fs::create_dir(&path).unwrap();
        let error = Layers::new()
            .push(FileSource::new(&path).optional())
            .load::<Value>()
            .unwrap_err();
        assert!(matches!(
            sc_config::ConfigError::of(&error).unwrap(),
            ConfigError::Read { .. }
        ));
        assert!(error.to_string().contains(&path.display().to_string()));
    }
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_limit_messages_name_the_rule() {
    let dir = TempDir::new();
    let message =
        |input: String| match ConfigError::of(&parse_error(&dir, "a.yaml", input)).unwrap() {
            ConfigError::Parse { message, .. } => message.to_owned(),
            other => panic!("{other}"),
        };
    assert_eq!(
        message(format!("{}1{}", "[".repeat(65), "]".repeat(65))),
        "nesting depth exceeds 64"
    );
    assert_eq!(
        message(format!("a: &a 1\nb: [{}]", vec!["*a"; 65].join(","))),
        "YAML alias count exceeds 64"
    );
    assert_eq!(
        message("a: 1\n---\nb: 2\n".to_owned()),
        "YAML document count exceeds 1"
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_plain_merge_key_aliases_are_rejected() {
    let dir = TempDir::new();
    for (input, expected_line) in [
        ("a: &m <<\n*m : {b: 2}\n", 2),
        ("a: &m <<\nnested:\n  *m : {b: 2}\n", 3),
    ] {
        let error = parse_error(&dir, "alias.yaml", input);
        assert!(error.to_string().contains("merge"));
        assert!(
            matches!(sc_config::ConfigError::of(&error).unwrap(), ConfigError::Parse { line, column, .. }
            if line == expected_line && column > 0)
        );
    }
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_quoted_merge_key_aliases_remain_strings() {
    let dir = TempDir::new();
    for spelling in ["'<<'", "\"<<\"", "!!str <<"] {
        let input = format!("a: &m {spelling}\n*m : {{b: 2}}\n");
        assert_eq!(
            read(&dir, "alias.yaml", input).unwrap(),
            json!({"a":"<<","<<":{"b":2}})
        );
    }
    assert_eq!(
        read(&dir, "alias.yaml", "a: &m <<\nb: *m\n").unwrap(),
        json!({"a":"<<","b":"<<"})
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_merge_key_is_only_the_unquoted_spelling_and_bare_tags_are_rejected() {
    let dir = TempDir::new();
    // REQ-CFG-0012 item 4: `<<` as a merge key is `Parse`; a string key spelled
    // `<<` is an ordinary key.
    for input in ["<<: {b: 2}\n", "a: 1\n<<: {b: 2}\n", "a: {<<: {b: 2}}\n"] {
        let error = parse_error(&dir, "a.yaml", input);
        let Some(ConfigError::Parse { message, .. }) = ConfigError::of(&error) else {
            panic!("{input}");
        };
        assert_eq!(message, "YAML merge keys are not allowed", "{input}");
    }
    for (input, value) in [
        ("\"<<\": 1\n", json!({"<<": 1})),
        ("'<<': 1\n", json!({"<<": 1})),
        ("!!str <<: 1\n", json!({"<<": 1})),
        ("v: <<\n", json!({"v": "<<"})),
        ("[<<]\n", json!(["<<"])),
    ] {
        assert_eq!(read(&dir, "a.yaml", input).unwrap(), value, "{input}");
    }
    // Item 4: a tag other than a core-schema tag is `Parse`; bare `!` and `!!merge` are two.
    for input in [
        "p: ! true\n",
        "q: ! [1]\n",
        "r: ! {d: 1}\n",
        "! 1: a\n",
        "!!merge <<: {b: 2}\n",
    ] {
        let error = parse_error(&dir, "a.yaml", input);
        let Some(ConfigError::Parse { message, .. }) = ConfigError::of(&error) else {
            panic!("{input}");
        };
        assert_eq!(message, "only YAML core-schema tags are allowed", "{input}");
    }
}

#[cfg(all(feature = "toml", feature = "yaml"))]
#[test]
fn toml_and_yaml_reads_preserve_source_key_order() {
    let dir = TempDir::new();
    for (name, contents) in [
        (
            "order.toml",
            "z = 1\ny = 2\nx = 3\n[nested]\nc = 4\na = 5\n",
        ),
        ("order.yaml", "z: 1\ny: 2\nx: 3\nnested:\n  c: 4\n  a: 5\n"),
    ] {
        let value = read(&dir, name, contents).unwrap();
        let keys: Vec<_> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["z", "y", "x", "nested"], "{name}");
        let nested: Vec<_> = value["nested"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(nested, ["c", "a"], "{name}");
    }
}
