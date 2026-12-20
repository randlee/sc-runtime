//! The generated application's operation registration.

use api_types::{CreateWidget, GetWidget, Widget};
#[cfg(feature = "general-db")]
use api_types::{DeleteRow, DeleteWidget, DeletedRow};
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

/// Registers each enabled operation once and returns the native HTTP and MCP routers.
///
/// # Errors
///
/// Returns an operation error if the registration names conflict.
pub fn build(
    stores: Stores,
    #[cfg(feature = "cron")] cron: Option<crate::cron::Scheduler>,
) -> Result<Built<crate::Server>, OpError> {
    #[cfg(feature = "cron")]
    let include_cron = cron.is_some();
    registrations(
        Some(stores),
        #[cfg(feature = "cron")]
        (include_cron, cron),
    )
}

/// Describes the enabled HTTP routes and MCP tools without opening stores.
///
/// # Errors
/// Returns an operation error if the registration names conflict.
pub fn describe() -> Result<(utoipa::openapi::OpenApi, Vec<Value>), OpError> {
    let built = registrations(
        None,
        #[cfg(feature = "cron")]
        (true, None),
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

fn require_binding<T>(binding: Option<T>) -> Result<T, OpError> {
    binding.ok_or_else(|| {
        OpError::from_code(
            ErrorKind::Internal,
            "OPS.BINDING_MISSING",
            "the operation was built for API description only",
        )
    })
}

fn registrations(
    stores: Option<Stores>,
    #[cfg(feature = "cron")] cron: (bool, Option<crate::cron::Scheduler>),
) -> Result<Built<crate::Server>, OpError> {
    let mut ops = Ops::new();
    let store = stores.clone();
    ops.add::<CreateWidget, Widget, _, _>(api_types::WIDGET_CREATE, surfaces(), move |request| {
        let store = store.clone();
        async move { service::create_widget(&require_binding(store)?, request).await }
    });
    let store = stores.clone();
    ops.add::<GetWidget, Option<Widget>, _, _>(api_types::WIDGET_GET, surfaces(), move |request| {
        let store = store.clone();
        async move {
            service::get_widget(&require_binding(store)?, request)
                .await
                .map(Some)
        }
    });
    #[cfg(feature = "general-db")]
    {
        let store = stores.clone();
        ops.add::<DeleteWidget, DeletedRow, _, _>(
            api_types::WIDGET_DELETE,
            surfaces(),
            move |request| {
                let store = store.clone();
                async move { service::delete_widget(&require_binding(store)?, request).await }
            },
        );
        ops.add::<DeleteRow, DeletedRow, _, _>(api_types::DELETE_ROW, surfaces(), move |request| {
            let stores = stores.clone();
            async move {
                service::delete_row(&require_binding(stores)?, &request.table, &request.id).await
            }
        });
    }
    #[cfg(feature = "cron")]
    if let (true, scheduler) = cron {
        register_cron(&mut ops, scheduler);
    }
    ops.build()
}

#[cfg(feature = "cron")]
pub(crate) fn register_cron(
    ops: &mut Ops<crate::Server>,
    scheduler: Option<crate::cron::Scheduler>,
) {
    use crate::cron;
    use api_types::{
        CRON_ADD, CRON_DISABLE, CRON_ENABLE, CRON_LIST, CRON_REMOVE, CRON_TRIGGER, CronAdd, CronId,
        CronList, CronOutput, CronSchedule, CronScheduleId,
    };

    let schedules = scheduler.clone();
    ops.add::<CronAdd, CronScheduleId, _, _>(CRON_ADD, surfaces(), move |request| {
        let schedules = schedules.clone();
        async move { cron::add(require_binding(schedules)?, request).await }
    });
    let schedules = scheduler.clone();
    ops.add::<CronList, Vec<CronSchedule>, _, _>(CRON_LIST, surfaces(), move |request| {
        let schedules = schedules.clone();
        async move { cron::list(require_binding(schedules)?, request).await }
    });
    let schedules = scheduler.clone();
    ops.add::<CronId, (), _, _>(CRON_REMOVE, surfaces(), move |request| {
        let schedules = schedules.clone();
        async move { cron::remove(require_binding(schedules)?, request).await }
    });
    let schedules = scheduler.clone();
    ops.add::<CronId, (), _, _>(CRON_ENABLE, surfaces(), move |request| {
        let schedules = schedules.clone();
        async move { cron::enable(require_binding(schedules)?, request).await }
    });
    let schedules = scheduler.clone();
    ops.add::<CronId, (), _, _>(CRON_DISABLE, surfaces(), move |request| {
        let schedules = schedules.clone();
        async move { cron::disable(require_binding(schedules)?, request).await }
    });
    ops.add::<CronId, CronOutput, _, _>(CRON_TRIGGER, surfaces(), move |request| {
        let scheduler = scheduler.clone();
        async move { cron::trigger(require_binding(scheduler)?, request).await }
    });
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
