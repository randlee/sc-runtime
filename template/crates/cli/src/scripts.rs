// Pure argument-to-request construction for the script examples.
use api_types::scripts::{MONTY_EXAMPLE, SCRIPT_MONTY_EXAMPLE, ScriptExampleReq};
#[cfg(feature = "python")]
use api_types::scripts::{PYTHON_EXAMPLE, SCRIPT_PYTHON_EXAMPLE};
use sc_command::OpName;

#[derive(clap::Subcommand, Debug)]
pub enum ScriptAction {
    #[command(name = crate::word(SCRIPT_MONTY_EXAMPLE, false), about = MONTY_EXAMPLE.help)]
    Monty(ScriptExampleReq),
    #[cfg(feature = "python")]
    #[command(name = crate::word(SCRIPT_PYTHON_EXAMPLE, false), about = PYTHON_EXAMPLE.help)]
    Python(ScriptExampleReq),
}

impl ScriptAction {
    pub fn request(self) -> (OpName, Result<serde_json::Value, serde_json::Error>) {
        match self {
            Self::Monty(request) => (SCRIPT_MONTY_EXAMPLE, serde_json::to_value(request)),
            #[cfg(feature = "python")]
            Self::Python(request) => (SCRIPT_PYTHON_EXAMPLE, serde_json::to_value(request)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_command::AccessMode;

    fn request_and_help(action: ScriptAction, expected: OpName, word: &str) {
        let (name, body) = action.request();
        assert_eq!(name, expected);
        assert_eq!(body.unwrap(), serde_json::json!({"name":"Ada"}));
        let mut command = crate::command();
        let help = command
            .find_subcommand_mut("script")
            .unwrap()
            .find_subcommand_mut(word)
            .unwrap()
            .render_help()
            .to_string();
        assert!(help.contains(AccessMode::ReadOnly.as_str()));
        let spec = api_types::scripts::SCRIPT_EXAMPLES
            .iter()
            .find(|spec| spec.name == expected)
            .unwrap();
        assert!(help.contains(spec.help));
    }

    #[test]
    fn monty_command_uses_the_shared_type_and_access_mode() {
        request_and_help(
            ScriptAction::Monty(ScriptExampleReq { name: "Ada".into() }),
            SCRIPT_MONTY_EXAMPLE,
            "monty_example",
        );
        #[cfg(not(feature = "python"))]
        assert!(
            crate::command()
                .find_subcommand("script")
                .unwrap()
                .find_subcommand("python_example")
                .is_none()
        );
    }

    #[cfg(feature = "python")]
    #[test]
    fn python_command_uses_the_shared_type_and_access_mode() {
        request_and_help(
            ScriptAction::Python(ScriptExampleReq { name: "Ada".into() }),
            SCRIPT_PYTHON_EXAMPLE,
            "python_example",
        );
    }
}
