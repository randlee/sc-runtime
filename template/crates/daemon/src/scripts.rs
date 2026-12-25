// Registers the application's plain service handlers on HTTP and MCP.
#[cfg(feature = "python")]
use api_types::scripts::SCRIPT_PYTHON_EXAMPLE;
use api_types::scripts::{SCRIPT_MONTY_EXAMPLE, ScriptExampleReq};
use sc_command::{AccessMode, OpError, Ops, Surfaces, observability::SharedCanonicalLog};
use service::{
    Stores,
    scripts::{AppObjects, Scripts},
};
use std::sync::{Arc, atomic::AtomicU64};

const SCRIPT_NAMES: &[sc_command::OpName] = &[
    SCRIPT_MONTY_EXAMPLE,
    #[cfg(feature = "python")]
    SCRIPT_PYTHON_EXAMPLE,
];

pub fn app(
    stores: &Stores,
    config: serde_json::Value,
    logger: SharedCanonicalLog,
    database: Option<std::path::PathBuf>,
) -> AppObjects {
    AppObjects {
        cache: Arc::new(AtomicU64::new(config["cache"].as_u64().unwrap_or_default())),
        config,
        logger,
        database,
        store_read: stores.script_reader(),
    }
}

pub(crate) fn defaults(stores: &Stores) -> Result<Arc<Scripts>, OpError> {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../../config/default.json")).map_err(|error| {
            OpError::from_code(
                sc_command::ErrorKind::Internal,
                "SCRIPT.CONFIG",
                error.to_string(),
            )
        })?;
    let logger =
        Arc::new(sc_command::observability::NoopCanonicalLog::named_or_default(crate::APP_NAME));
    Scripts::new(app(stores, config["scripts"].clone(), logger, None))
        .map(Arc::new)
        .map_err(|error| {
            OpError::from_code(
                sc_command::ErrorKind::Internal,
                "SCRIPT.STARTUP",
                error.to_string(),
            )
        })
}

pub fn register(
    registry: &mut Ops<crate::Server>,
    surfaces: Surfaces,
    scripts: Option<Arc<Scripts>>,
) {
    let binding = scripts;
    for &name in SCRIPT_NAMES {
        let binding = binding.clone();
        registry.add_with_access(
            name,
            surfaces,
            AccessMode::ReadOnly,
            move |request: ScriptExampleReq| {
                let binding = binding.clone();
                async move {
                    let Some(scripts) = binding else {
                        return Err(OpError::from_code(
                            sc_command::ErrorKind::Internal,
                            "OPS.BINDING_MISSING",
                            "API description only",
                        ));
                    };
                    #[cfg(feature = "python")]
                    if name == SCRIPT_PYTHON_EXAMPLE {
                        return scripts.python_example(request).await;
                    }
                    scripts.monty_example(request).await
                }
            },
        );
    }
}
