use super::support::{TempDir, environment, write_file};
use sc_config::{AppName, Slot, Source, StandardContext, StandardLayers, ValueSource};
use serde_json::json;
use std::fs;

fn context() -> StandardContext {
    StandardContext::new(
        AppName::new("sc").unwrap(),
        vec![AppName::new("tool").unwrap()],
        environment(&[("ONE_X", "1"), ("TWO_X", "2"), ("EXACT", "3")]),
    )
}

fn stack(context: StandardContext) -> StandardLayers {
    StandardLayers::new(context)
        .defaults(json!({"default":true}))
        .project()
        .local()
        .env(["ONE_", "TWO_"])
        .alias("EXACT", ["y"])
        .insert(
            Slot::User,
            ValueSource::new(
                Source::custom("extra", "custom"),
                json!({"from_insert":true}),
            ),
        )
        .flags(json!({"flag":true}))
        .accepts(&AppName::new("tool").unwrap(), [["project"], ["local"]])
}

#[test]
fn one_declaration_resolves_each_project_with_its_own_local_override() {
    let first = TempDir::new();
    let second = TempDir::new();
    let context = context().with_project_root(first.path());
    let declared = stack(context.clone());
    for (dir, number) in [(&first, 1), (&second, 2)] {
        let folder = dir.path().join(".sc");
        fs::create_dir(&folder).unwrap();
        write_file(
            &folder,
            "tool.json",
            json!({"project":number,"local":0}).to_string(),
        );
        write_file(
            &folder,
            "tool.local.json",
            json!({"local":number}).to_string(),
        );
        let resolved = declared.for_directory(dir.path()).resolve().unwrap();
        let direct = stack(context.for_directory(dir.path())).resolve().unwrap();
        assert_eq!(resolved.value, direct.value);
        assert_eq!(
            resolved.value,
            json!({"default":true,"from_insert":true,"project":number,"local":number,"x":2,"y":3,"flag":true})
        );
        assert_eq!(
            resolved.files(),
            &[folder.join("tool.json"), folder.join("tool.local.json")]
        );
    }
    write_file(
        &second.path().join(".sc"),
        "tool.json",
        r#"{"forbidden":true}"#,
    );
    assert_eq!(
        declared
            .for_directory(second.path())
            .resolve()
            .unwrap_err()
            .code()
            .wire(),
        "CFG.UNKNOWN_KEY"
    );
    assert_eq!(declared.resolve().unwrap().value["project"], 1);
}

#[test]
fn candidates_include_absent_stems_and_only_enabled_formats() {
    let dir = TempDir::new();
    let system = dir.path().join("system");
    let user = dir.path().join("user");
    let project = dir.path().join(".sc");
    fs::create_dir(&user).unwrap();
    write_file(&user, "tool.json", "{}");
    let layers = StandardLayers::new(context().with_system_dir(&system).with_home(&user))
        .system()
        .user()
        .project()
        .local()
        .for_directory(dir.path());
    let mut expected = Vec::new();
    for folder in [&system, &user, &project] {
        for stem in ["tool", "tool.local"] {
            expected.push(folder.join(format!("{stem}.json")));
            #[cfg(feature = "yaml")]
            for ext in ["yaml", "yml"] {
                expected.push(folder.join(format!("{stem}.{ext}")));
            }
            #[cfg(feature = "toml")]
            expected.push(folder.join(format!("{stem}.toml")));
        }
    }
    assert_eq!(layers.candidate_paths(), expected);
    assert_eq!(layers.resolve().unwrap().files(), &[user.join("tool.json")]);
}
