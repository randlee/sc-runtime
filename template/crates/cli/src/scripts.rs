// Pure argument-to-request construction for the script examples.
use api_types::scripts::{SCRIPT_MONTY_EXAMPLE, SCRIPT_PYTHON_EXAMPLE, ScriptExampleReq};
use sc_command::{AccessMode, OpName};

#[derive(clap::Subcommand, Debug)]
pub enum ScriptAction {
    #[command(name = crate::word(SCRIPT_MONTY_EXAMPLE, false), about = AccessMode::ReadOnly.as_str())]
    Monty(ScriptExampleReq),
    #[command(name = crate::word(SCRIPT_PYTHON_EXAMPLE, false), about = AccessMode::ReadOnly.as_str())]
    Python(ScriptExampleReq),
}

impl ScriptAction {
    pub fn request(self) -> (OpName, Result<serde_json::Value, serde_json::Error>) {
        match self {
            Self::Monty(request) => (SCRIPT_MONTY_EXAMPLE, serde_json::to_value(request)),
            Self::Python(request) => (SCRIPT_PYTHON_EXAMPLE, serde_json::to_value(request)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_use_the_shared_types_and_access_mode() {
        for (action, expected) in [
            (
                ScriptAction::Monty(ScriptExampleReq { name: "Ada".into() }),
                SCRIPT_MONTY_EXAMPLE,
            ),
            (
                ScriptAction::Python(ScriptExampleReq { name: "Ada".into() }),
                SCRIPT_PYTHON_EXAMPLE,
            ),
        ] {
            let (name, body) = action.request();
            assert_eq!(name, expected);
            assert_eq!(body.unwrap(), serde_json::json!({"name": "Ada"}));
        }
        let mut command = crate::command();
        for name in ["monty_example", "python_example"] {
            let help = command
                .find_subcommand_mut("script")
                .unwrap()
                .find_subcommand_mut(name)
                .unwrap()
                .render_help()
                .to_string();
            assert!(help.contains(AccessMode::ReadOnly.as_str()));
        }
    }
}
