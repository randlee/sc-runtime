use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use serde_json::Value;
use tauri::{
    Manager, RunEvent, Runtime, State,
    plugin::{Builder, TauriPlugin},
};

use crate::Bridge;

const EXIT_IDLE: u8 = 0;
const EXIT_JOINING: u8 = 1;
const EXIT_FINISHED: u8 = 2;

fn start_join(managed: bool, exit: &AtomicU8) -> Option<Result<u8, u8>> {
    managed.then(|| {
        exit.compare_exchange(EXIT_IDLE, EXIT_JOINING, Ordering::AcqRel, Ordering::Acquire)
    })
}

fn requested_exit_code(shutdown_failed: bool, requested_code: Option<i32>) -> i32 {
    if shutdown_failed {
        1
    } else {
        requested_code.unwrap_or(0)
    }
}

#[tauri::command]
async fn call(bridge: State<'_, Bridge>, op: String, input: Value) -> Result<Value, String> {
    Ok(bridge.call(&op, input).await)
}

/// Plugin `sc`: operation command and graceful exit of the managed [`Bridge`].
/// Application setup must call `app.manage(bridge)` before loading its window.
/// Grant the window `sc:allow-call` in its capabilities.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    let exit = Arc::new(AtomicU8::new(EXIT_IDLE));
    Builder::new("sc")
        .invoke_handler(tauri::generate_handler![call])
        .on_event(move |app, event| {
            let RunEvent::ExitRequested { api, code, .. } = event else {
                return;
            };
            let Some(decision) = start_join(app.try_state::<Bridge>().is_some(), &exit) else {
                return;
            };
            match decision {
                Ok(_) => api.prevent_exit(),
                Err(EXIT_JOINING) => {
                    api.prevent_exit();
                    return;
                }
                Err(_) => return,
            }
            let app = app.clone();
            let exit = exit.clone();
            let code = *code;
            tauri::async_runtime::spawn(async move {
                let result = app.state::<Bridge>().shutdown().await;
                exit.store(EXIT_FINISHED, Ordering::Release);
                app.exit(requested_exit_code(result.is_err(), code));
            });
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn call_without_managed_bridge_is_rejected_by_tauri() {
        let app = tauri::test::mock_builder()
            .invoke_handler(tauri::generate_handler![call])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("mock app");
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("mock webview");
        let result = tauri::test::get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: "call".into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(windows) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .expect("URL"),
                body: tauri::ipc::InvokeBody::Json(json!({"op": "widget.echo", "input": {}})),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.to_owned(),
            },
        );
        let error = result.expect_err("missing managed state is a Tauri error");
        assert!(error.to_string().contains("state"), "{error}");
    }

    #[test]
    fn missing_bridge_allows_exit_without_starting_join() {
        let exit = AtomicU8::new(EXIT_IDLE);
        assert!(start_join(false, &exit).is_none());
        assert_eq!(exit.load(Ordering::Acquire), EXIT_IDLE);
        assert!(matches!(start_join(true, &exit), Some(Ok(EXIT_IDLE))));
        assert!(matches!(start_join(true, &exit), Some(Err(EXIT_JOINING))));
        exit.store(EXIT_FINISHED, Ordering::Release);
        assert!(matches!(start_join(true, &exit), Some(Err(EXIT_FINISHED))));
    }

    #[test]
    fn shutdown_failure_overrides_exit_code_and_success_preserves_it() {
        assert_eq!(requested_exit_code(false, Some(7)), 7);
        assert_eq!(requested_exit_code(false, None), 0);
        assert_eq!(requested_exit_code(true, Some(7)), 1);
    }
}
