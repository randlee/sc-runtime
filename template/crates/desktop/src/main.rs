use std::process::ExitCode;

use daemon::{
    agent_error::format_agent_error,
    composition::{endpoint, start},
};
use sc_runtime_desktop::{Bridge, plugin};
use tauri::{Manager, WebviewWindowBuilder};

fn main() -> ExitCode {
    let result = tauri::Builder::default()
        .plugin(plugin())
        .setup(|app| {
            let app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = open(&app).await {
                    eprintln!("{error}");
                    app.exit(1);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("DESKTOP.RUN {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn open(app: &tauri::AppHandle) -> Result<(), String> {
    let bridge = Bridge::attach_or_host(endpoint(None)?, |stop, bound| start(None, stop, bound))
        .await
        .map_err(|error| {
            format_agent_error(
                error.code.as_str(),
                &error.message,
                error
                    .suggested_action()
                    .unwrap_or("inspect the bridge failure and retry"),
            )
        })?;
    app.manage(bridge);
    let windows = &app.config().app.windows;
    let window = windows
        .first()
        .ok_or("DESKTOP.WINDOW missing main window")?;
    WebviewWindowBuilder::from_config(app, window)
        .and_then(WebviewWindowBuilder::build)
        .map_err(|error| format!("DESKTOP.WINDOW {error}"))?;
    Ok(())
}
