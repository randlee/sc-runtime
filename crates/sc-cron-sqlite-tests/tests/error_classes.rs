// D46/C1: sc-command owns the descriptions of the shared service classes.
#[test]
fn shared_class_descriptions_match_command() {
    let conflicts = sc_error::conflicting_classes(&[
        sc_command::codes::CATALOG,
        sc_invoke::codes::CATALOG,
        sc_storage::codes::CATALOG,
        sc_transport::codes::CATALOG,
        sc_config::codes::CATALOG,
    ]);
    assert!(conflicts.is_empty(), "conflicting classes: {conflicts:?}");
}
