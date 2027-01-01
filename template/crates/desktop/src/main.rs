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
    let bridge = Bridge::attach_or_host(
        endpoint(None).map_err(|error| error.to_string())?,
        |stop, bound| {
            start(
                None,
                daemon::extension_args(clap::Command::new("desktop"))
                    .get_matches_from(["desktop"]),
                stop,
                bound,
            )
        },
    )
    .await
    .map_err(|error| {
        let fields = error.fields();
        api_types::agent_line(
            error.code().wire(),
            error.message(),
            fields
                .hints
                .first()
                .map(String::as_str)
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
