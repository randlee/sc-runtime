use super::*;

#[test]
fn ai_help_describes_each_action() {
    let help = command()
        .try_get_matches_from(["app", "ai", "--help"])
        .expect_err("help")
        .to_string();
    assert!(help.contains("Create a session"));
    assert!(help.contains("Read session events after a cursor"));
}

#[test]
fn ai_commands_dispatch_to_their_operation_names() {
    let cases: &[(&[&str], sc_command::OpName)] = &[
        (
            &["ai", "create", "--request-id", "r", "--profile", "p"],
            api_types::ai::AI_CREATE,
        ),
        (
            &[
                "ai",
                "send",
                "--request-id",
                "r",
                "--session-id",
                "1",
                "--text",
                "hello",
            ],
            api_types::ai::AI_SEND,
        ),
        (&["ai", "stop", "--session-id", "1"], api_types::ai::AI_STOP),
        (
            &[
                "ai",
                "decide",
                "--session-id",
                "1",
                "--approval-id",
                "2",
                "--decision-token",
                "t",
                "--decision",
                "approve",
            ],
            api_types::ai::AI_DECIDE,
        ),
        (&["ai", "profiles"], api_types::ai::AI_PROFILES),
        (
            &["ai", "events-after", "--session-id", "1"],
            api_types::ai::AI_EVENTS_AFTER,
        ),
    ];

    let command = command();
    let actual: std::collections::BTreeSet<_> = command
        .find_subcommand("ai")
        .expect("AI group")
        .get_subcommands()
        .map(|leaf| format!("ai.{}", leaf.get_name()))
        .collect();
    let expected: std::collections::BTreeSet<_> = cases
        .iter()
        .filter(|(args, _)| args[0] == "ai")
        .map(|(args, _)| format!("ai.{}", args[1]))
        .collect();
    assert_eq!(actual, expected);

    for (args, expected_name) in cases {
        let args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let Command::Op(operation) = parse(&args).expect("AI CLI command") else {
            panic!("AI CLI command did not produce an operation")
        };
        let matches = operation.extension.expect("extension matches");
        let (operation, _) = request(&matches).expect("typed AI request");
        assert_eq!(
            operation.path,
            sc_command::op_path(expected_name.as_str()).expect("operation path")
        );
    }
}
