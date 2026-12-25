//! The generated application's operation registration.

#[cfg(feature = "general-db")]
use api_types::DeleteRow;
use sc_command::{Built, ErrorKind, OpError, Ops, Surfaces};
use serde_json::{Value, json};
use service::Stores;

const fn surfaces() -> Surfaces {
    if crate::MCP_ENABLED {
        Surfaces::ALL
    } else {
        Surfaces::ALL.without_mcp()
    }
}

/// Builds store-backed routers with script metadata only.
/// Live application startup uses `build_with_scripts` with explicit runners.
///
/// # Errors
///
/// Returns an operation error if the registration names conflict.
pub fn build(
    stores: Stores,
    #[cfg(feature = "cron")] cron: Option<crate::cron::Scheduler>,
) -> Result<Built<crate::Server>, OpError> {
    registrations(
        Binding::Live(stores),
        #[cfg(feature = "scripts")]
        Binding::Describe,
        #[cfg(feature = "cron")]
        cron.map(Binding::Live),
    )
}

pub fn build_with_scripts(
    stores: Stores,
    #[cfg(feature = "scripts")] scripts: std::sync::Arc<service::scripts::Scripts>,
    #[cfg(feature = "cron")] cron: Option<crate::cron::Scheduler>,
) -> Result<Built<crate::Server>, OpError> {
    registrations(
        Binding::Live(stores),
        #[cfg(feature = "scripts")]
        Binding::Live(scripts),
        #[cfg(feature = "cron")]
        cron.map(Binding::Live),
    )
}

/// Describes the enabled HTTP routes and MCP tools without opening stores.
///
/// # Errors
/// Returns an operation error if the registration names conflict.
pub fn describe() -> Result<(utoipa::openapi::OpenApi, Vec<Value>), OpError> {
    let built = registrations(
        Binding::Describe,
        #[cfg(feature = "scripts")]
        Binding::Describe,
        #[cfg(feature = "cron")]
        Some(Binding::Describe),
    )?;
    let mut openapi = built.http.get_openapi().clone();
    openapi.merge(crate::routes::ready_openapi());
    let mut tools = built.tools.list_all();
    tools.sort_by(|left, right| left.name.cmp(&right.name));
    let tools = tools
        .into_iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": tool.input_schema,
            })
        })
        .collect();
    Ok((openapi, tools))
}

#[derive(Clone)]
pub(crate) enum Binding<T> {
    Live(T),
    Describe,
}

macro_rules! bind {
    ($binding:expr, $handler:expr) => {
        ({
            let binding = $binding.clone();
            move |request| {
                let binding = binding.clone();
                async move {
                    let Binding::Live(state) = binding else {
                        return Err(OpError::from_code(
                            ErrorKind::Internal,
                            "OPS.BINDING_MISSING",
                            "the operation was built for API description only",
                        ));
                    };
                    ($handler)(state, request).await
                }
            }
        })
    };
}

fn registrations(
    stores: Binding<Stores>,
    #[cfg(feature = "scripts")] scripts: Binding<std::sync::Arc<service::scripts::Scripts>>,
    #[cfg(feature = "cron")] cron: Option<Binding<crate::cron::Scheduler>>,
) -> Result<Built<crate::Server>, OpError> {
    let mut ops = Ops::new();
    ops.add(
        api_types::WIDGET_CREATE,
        surfaces(),
        bind!(stores, async |store: Stores, request| {
            service::create_widget(&store, request).await
        }),
    );
    ops.add(
        api_types::WIDGET_GET,
        surfaces(),
        bind!(stores, async |store: Stores, request| {
            service::get_widget(&store, request).await.map(Some)
        }),
    );
    #[cfg(feature = "general-db")]
    {
        ops.add(
            api_types::WIDGET_DELETE,
            surfaces(),
            bind!(stores, async |store: Stores, request| {
                service::delete_widget(&store, request).await
            }),
        );
        ops.add(
            api_types::DELETE_ROW,
            surfaces(),
            bind!(stores, async |store: Stores, request: DeleteRow| {
                service::delete_row(&store, &request.table, &request.id).await
            }),
        );
    }
    #[cfg(feature = "cron")]
    if let Some(scheduler) = cron {
        register_cron(&mut ops, scheduler);
    }
    #[cfg(feature = "scripts")]
    crate::scripts::register(
        &mut ops,
        surfaces(),
        match scripts {
            Binding::Live(scripts) => Some(scripts),
            Binding::Describe => None,
        },
    );
    let built = ops.build()?;
    #[cfg(feature = "mcp-app")]
    let built = {
        let mut built = built;
        if let Some(route) = built
            .tools
            .map
            .get_mut(sc_command::tool_name(&api_types::WIDGET_GET).as_str())
        {
            route.attr.meta = Some(sc_command::mcp_app::tool_meta(&crate::view::view_uri()));
        }
        built
    };
    Ok(built)
}

#[cfg(feature = "cron")]
pub(crate) fn register_cron(
    ops: &mut Ops<crate::Server>,
    scheduler: Binding<crate::cron::Scheduler>,
) {
    use crate::cron;
    use api_types::{CRON_ADD, CRON_DISABLE, CRON_ENABLE, CRON_LIST, CRON_REMOVE, CRON_TRIGGER};

    ops.add(CRON_ADD, surfaces(), bind!(scheduler, cron::add))
        .add(CRON_LIST, surfaces(), bind!(scheduler, cron::list))
        .add(CRON_REMOVE, surfaces(), bind!(scheduler, cron::remove))
        .add(CRON_ENABLE, surfaces(), bind!(scheduler, cron::enable))
        .add(CRON_DISABLE, surfaces(), bind!(scheduler, cron::disable))
        .add(CRON_TRIGGER, surfaces(), bind!(scheduler, cron::trigger));
}

#[cfg(test)]
mod tests {
    #[test]
    fn ops_build_succeeds() {
        super::describe().expect("all enabled operations register together");
    }
}

#[cfg(all(test, not(feature = "general-db")))]
#[test]
fn openapi_paths_omit_general_delete() {
    let (openapi, _) = describe().expect("operation registration");
    assert!(!openapi.paths.paths.is_empty());
    for name in [api_types::WIDGET_DELETE, api_types::DELETE_ROW] {
        let path = sc_command::op_path(name.as_str()).unwrap();
        assert!(!openapi.paths.paths.contains_key(&path));
    }
}
