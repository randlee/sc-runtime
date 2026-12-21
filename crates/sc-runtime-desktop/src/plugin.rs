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

#[tauri::command]
async fn call<R: Runtime>(app: AppHandle<R>, op: String, input: Value) -> Value {
    app.state::<Bridge>().call(&op, input).await
}

/// Plugin `sc`: operation command and graceful exit of the managed [`Bridge`].
/// Application setup must call `app.manage(bridge)` before loading its window.
/// Grant the window `sc:allow-call` in its capabilities.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    // j-0a's three-state guard: idle, joining, then the final exit is allowed.
    let exit = Arc::new(AtomicU8::new(0));
    Builder::new("sc")
        .invoke_handler(tauri::generate_handler![call])
        .on_event(move |app, event| {
            let RunEvent::ExitRequested { api, .. } = event else {
                return;
            };
            match exit.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => api.prevent_exit(),
                Err(1) => {
                    api.prevent_exit();
                    return;
                }
                Err(_) => return,
            }
            let app = app.clone();
            let exit = exit.clone();
            tauri::async_runtime::spawn(async move {
                let result = app.state::<Bridge>().shutdown().await;
                if let Err(error) = &result {
                    eprintln!("{} {}", error.code.as_str(), error.message);
                }
                exit.store(2, Ordering::Release);
                app.exit(i32::from(result.is_err()));
            });
        })
        .build()
}
