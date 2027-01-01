//! The generated application's operation registration.

#[cfg(feature = "general-db")]
use api_types::DeleteRow;
use sc_command::{Built, Ops, Surfaces};
use sc_error::Error;
use serde_json::{Value, json};
use service::Stores;

const fn surfaces() -> Surfaces {
    if crate::MCP_ENABLED {
        Surfaces::ALL
    } else {
        Surfaces::ALL.without_mcp()
    }
}

pub fn build_with_scripts(
    stores: Stores,
    #[cfg(feature = "scripts")] scripts: std::sync::Arc<service::scripts::Scripts>,
    #[cfg(feature = "cron")] cron: Option<(crate::cron::Scheduler, Vec<String>)>,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} ai: crate::ai::Service,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} doctors: sc_command::Doctors,
) -> Result<Built<crate::Server>, Error> {
    registrations(
        Binding::Live(stores),
        #[cfg(feature = "scripts")]
        Binding::Live(scripts),
        #[cfg(feature = "cron")]
        cron.map(|(scheduler, allow_process)| {
            (Binding::Live(scheduler), allow_process)
        }),
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        Some((Binding::Live(ai), doctors)),
    )
}

/// Describes the enabled HTTP routes and MCP tools without opening stores.
///
/// # Errors
/// Returns an operation error if the registration names conflict.
pub fn describe() -> Result<(utoipa::openapi::OpenApi, Vec<Value>), Error> {
    let built = registrations(
        Binding::Describe,
        #[cfg(feature = "scripts")]
        Binding::Describe,
        #[cfg(feature = "cron")]
        Some((Binding::Describe, Vec::new())),
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        Some((Binding::Describe, sc_command::Doctors::default())),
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
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} ai: Option<(Binding<crate::ai::Service>, sc_command::Doctors)>,
) -> Result<Built<crate::Server>, Error> {
    {% if ai %}#[cfg(any(feature = "ai", feature = "cron"))]{% else %}#[cfg(feature = "cron")]{% endif %}
    let doctors = {
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        let doctors = ai.as_ref().map(|(_, doctors)| doctors.clone()).unwrap_or_default();
        {% if ai %}#[cfg(not(feature = "ai"))]{% else %}#[cfg(feature = "cron")]{% endif %}
        let doctors = sc_command::Doctors::default();
        #[cfg(feature = "cron")]
        if let Some((Binding::Live(scheduler), _)) = &cron {
            doctors.register(scheduler.clone());
        }
        doctors
    };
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
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    if let Some((ai, _)) = ai {
        register_ai(&mut ops, surfaces(), ai)?;
    }
    {% if ai %}#[cfg(any(feature = "ai", feature = "cron"))]{% else %}#[cfg(feature = "cron")]{% endif %}
    doctors.add_to(&mut ops)?;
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

{% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
#[derive(serde::Serialize, utoipa::ToSchema, schemars::JsonSchema)]
#[serde(transparent)]
struct AiProfiles(Vec<sc_ai::ProfileView>);

{% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
fn register_ai(
    ops: &mut Ops<crate::Server>,
    surfaces: Surfaces,
    ai: Binding<crate::ai::Service>,
) -> Result<(), Error> {
    use api_types::ai::{AI_CREATE, AI_DECIDE, AI_EVENTS_AFTER, AI_PROFILES, AI_SEND, AI_STOP};
    use sc_command::AccessMode::{ReadOnly, ReadWrite};

    macro_rules! bind {
        ($name:expr, $mode:expr, $request:ty, $method:ident) => {
            let ai = ai.clone();
            ops.add_with_access($name, surfaces, $mode, move |request: $request| {
                let ai = ai.clone();
                async move {
                    let Binding::Live(state) = ai else {
                        return Err(crate::codes::ops_binding_missing());
                    };
                    state.$method(request).await
                }
            });
        };
    }

    bind!(AI_CREATE, ReadWrite, sc_ai::CreateRequest, create);
    bind!(AI_SEND, ReadWrite, sc_ai::SendRequest, send);
    bind!(AI_STOP, ReadWrite, sc_ai::StopRequest, stop);
    bind!(AI_DECIDE, ReadWrite, sc_ai::DecideRequest, decide);
    bind!(AI_EVENTS_AFTER, ReadOnly, sc_ai::EventsAfterRequest, events_after);

    let ai = ai.clone();
    ops.add_with_access(AI_PROFILES, surfaces, ReadOnly, move |(): ()| {
        let ai = ai.clone();
        async move {
            let Binding::Live(state) = ai else {
                return Err(crate::codes::ops_binding_missing());
            };
            state.profiles(()).await.map(AiProfiles)
        }
    });
    Ok(())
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
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        assert!(openapi.paths.paths.contains_key(&path));
        {% if ai %}#[cfg(not(feature = "ai"))]{% endif %}
        assert!(!openapi.paths.paths.contains_key(&path));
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
