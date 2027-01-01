//! The generated application's operation registration.

#[cfg(feature = "general-db")]
use api_types::DeleteRow;
use sc_command::{Built, Ops, Surfaces};
use sc_error::Error;
use serde_json::{Value, json};
use service::Stores;

pub(crate) const fn surfaces() -> Surfaces {
    if crate::MCP_ENABLED {
        Surfaces::ALL
    } else {
        Surfaces::ALL.without_mcp()
    }
}

/// Builds live operations and the routes supplied by consumer extensions.
///
/// # Errors
/// Returns an operation or extension startup error.
pub async fn build_with_scripts(
    stores: Stores,
    #[cfg(feature = "scripts")] scripts: std::sync::Arc<service::scripts::Scripts>,
    #[cfg(feature = "cron")] cron: Option<(crate::cron::Scheduler, Vec<String>)>,
    context: &crate::extensions::Context<'_>,
) -> Result<(Built<crate::Server>, utoipa_axum::router::OpenApiRouter), Error> {
    let doctors = sc_command::Doctors::new(context.doctor.skip_checks.clone());
    let mut ops = registrations(
        Binding::Live(stores.clone()),
        #[cfg(feature = "scripts")]
        Binding::Live(scripts),
        #[cfg(feature = "cron")]
        cron.map(|(scheduler, allow_process)| (Binding::Live(scheduler), allow_process)),
        &doctors,
    )?;
    let routes = crate::extensions::extend(&mut ops, &doctors, &stores, context.config_dir, context.matches, context.drain.clone(), context.extensions).await?;
    Ok((finish(ops)?, routes))
}

/// Describes the enabled HTTP routes and MCP tools without opening stores.
///
/// # Errors
/// Returns an operation error if the registration names conflict.
pub fn describe() -> Result<(utoipa::openapi::OpenApi, Vec<Value>), Error> {
    describe_with_extensions(&crate::extensions())
}

/// Describes operations and routes for the supplied consumer extensions.
///
/// # Errors
/// Returns an operation error if the registration names conflict.
pub fn describe_with_extensions(extensions: &[crate::extensions::Extension]) -> Result<(utoipa::openapi::OpenApi, Vec<Value>), Error> {
    let doctors = sc_command::Doctors::default();
    let mut ops = registrations(
        Binding::Describe,
        #[cfg(feature = "scripts")]
        Binding::Describe,
        #[cfg(feature = "cron")]
        Some((Binding::Describe, Vec::new())),
        &doctors,
    )?;
    let mut extra = Vec::new();
    for extension in extensions { extra.push((extension.describe)(&mut ops)?); }
    let built = finish(ops)?;
    let mut openapi = built.http.get_openapi().clone();
    openapi.merge(crate::routes::ready_openapi());
    for document in extra { openapi.merge(document); }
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
                        return Err(crate::codes::ops_binding_missing());
                    };
                    ($handler)(state, request).await
                }
            }
        })
    };
}

pub(crate) fn registrations(
    stores: Binding<Stores>,
    #[cfg(feature = "scripts")] scripts: Binding<std::sync::Arc<service::scripts::Scripts>>,
    #[cfg(feature = "cron")] cron: Option<(Binding<crate::cron::Scheduler>, Vec<String>)>,
    doctors: &sc_command::Doctors,
) -> Result<Ops<crate::Server>, Error> {
    #[cfg(feature = "cron")]
    if let Some((Binding::Live(scheduler), _)) = &cron { doctors.register(scheduler.clone()); }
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
    if let Some((scheduler, allow_process)) = cron {
        register_cron(&mut ops, scheduler, allow_process);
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
    doctors.add_to(&mut ops)?;
    Ok(ops)
}

fn finish(ops: Ops<crate::Server>) -> Result<Built<crate::Server>, Error> {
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
    allow_process: Vec<String>,
) {
    use crate::cron;
    use api_types::{CRON_ADD, CRON_DISABLE, CRON_ENABLE, CRON_LIST, CRON_REMOVE, CRON_TRIGGER};

    let scheduler_for_add = scheduler.clone();
    let allow_process = std::sync::Arc::new(allow_process);
    ops.add(CRON_ADD, surfaces(), {
        let allow_process = allow_process.clone();
        move |request| {
            let scheduler = scheduler_for_add.clone();
            let allow_process = allow_process.clone();
            async move {
                let Binding::Live(cron) = scheduler else {
                    return Err(crate::codes::ops_binding_missing());
                };
                cron::add(cron, allow_process.as_slice(), request).await
            }
        }
    })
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

    #[cfg(feature = "cron")]
    #[test]
    fn cron_exposes_doctor_without_requiring_ai() {
        let (openapi, _) = super::describe().expect("operation registration");
        let path = sc_command::op_path("system.doctor").expect("valid operation");
        assert!(openapi.paths.paths.contains_key(&path));
    }

    #[test]
    fn ai_operations_follow_the_selected_feature() {
        let (openapi, _) = super::describe().expect("operation registration");
        let path = sc_command::op_path("ai.create").expect("valid operation name");
        assert_eq!(openapi.paths.paths.contains_key(&path), !crate::extensions().is_empty());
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
