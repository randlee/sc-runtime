use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use serde_json::Value;
use tauri::{
    AppHandle, Manager, RunEvent, Runtime,
    plugin::{Builder, TauriPlugin},
};

use crate::Bridge;

const EXIT_IDLE: u8 = 0;
const EXIT_JOINING: u8 = 1;
const EXIT_FINISHED: u8 = 2;

fn start_join<T>(bridge: Option<T>, exit: &AtomicU8) -> Option<(T, Result<u8, u8>)> {
    bridge.map(|bridge| {
        (
            bridge,
            exit.compare_exchange(EXIT_IDLE, EXIT_JOINING, Ordering::AcqRel, Ordering::Acquire),
        )
    })
}

#[tauri::command]
async fn call<R: Runtime>(app: AppHandle<R>, op: String, input: Value) -> Value {
    app.state::<Bridge>().call(&op, input).await
}

/// Plugin `sc`: operation command and graceful exit of the managed [`Bridge`].
/// Application setup must call `app.manage(bridge)` before loading its window.
/// Grant the window `sc:allow-call` in its capabilities.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    let exit = Arc::new(AtomicU8::new(EXIT_IDLE));
    Builder::new("sc")
        .invoke_handler(tauri::generate_handler![call])
        .on_event(move |app, event| {
            let RunEvent::ExitRequested { api, .. } = event else {
                return;
            };
            let Some((_bridge, decision)) = start_join(app.try_state::<Bridge>(), &exit) else {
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
            tauri::async_runtime::spawn(async move {
                let result = app.state::<Bridge>().shutdown().await;
                exit.store(EXIT_FINISHED, Ordering::Release);
                app.exit(i32::from(result.is_err()));
            });
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_bridge_allows_exit_without_starting_join() {
        let exit = AtomicU8::new(EXIT_IDLE);
        assert!(start_join::<()>(None, &exit).is_none());
        assert_eq!(exit.load(Ordering::Acquire), EXIT_IDLE);
        assert!(matches!(
            start_join(Some(()), &exit),
            Some(((), Ok(EXIT_IDLE)))
        ));
        assert!(matches!(
            start_join(Some(()), &exit),
            Some(((), Err(EXIT_JOINING)))
        ));
        exit.store(EXIT_FINISHED, Ordering::Release);
        assert!(matches!(
            start_join(Some(()), &exit),
            Some(((), Err(EXIT_FINISHED)))
        ));
    }
}
