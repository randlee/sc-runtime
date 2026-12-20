use std::process::ExitCode;

use daemon::composition::{endpoint, start};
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
    let bridge = Bridge::attach_or_host(endpoint(None)?, |shutdown, on_bound| {
        start(None, shutdown, on_bound)
    })
    .await
    .map_err(|error| {
        daemon::agent_error::format_agent_error(
            error.code.as_str(),
            error.message,
            error
                .suggested_action
                .as_deref()
                .unwrap_or("check daemon configuration and retry"),
        )
    })?;
    app.manage(bridge);
    let window = app
        .config()
        .app
        .windows
        .first()
        .ok_or("DESKTOP.WINDOW main window configuration is missing")?;
    WebviewWindowBuilder::from_config(app, window)
        .and_then(WebviewWindowBuilder::build)
        .map_err(|error| format!("DESKTOP.WINDOW {error}"))?;
    Ok(())
}
