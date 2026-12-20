use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use sc_transport::{AppName, Client};
use tauri::{Manager, RunEvent, async_runtime};
use tokio_util::sync::CancellationToken;

type HostTask = async_runtime::JoinHandle<Result<(), String>>;

struct Host {
    stop: CancellationToken,
    task: Mutex<Option<HostTask>>,
    exit: AtomicU8,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let endpoint = std::env::var("SPIKE_ENDPOINT")?;
    let root = PathBuf::from(std::env::var_os("SPIKE_ROOT").ok_or("SPIKE_ROOT required")?);
    std::fs::create_dir_all(&root)?;
    let client = Client::new(endpoint.parse()?)?;
    let attached = async_runtime::block_on(client.get::<serde_json::Value>("/health")).is_ok();

    let mut builder = tauri::Builder::default()
        .manage(client)
        .plugin(tauri_plugin_sc::init());
    if attached {
        eprintln!("ATTACHED");
    } else {
        let mut config: daemon::AppConfig =
            serde_json::from_str(include_str!("../../../config/default.json"))?;
        config.daemon.endpoint_flag = Some(endpoint);
        config.daemon.transport.instance_root = Some(root.clone());
        let name = AppName::new(daemon::APP_NAME)?;
        let log =
            daemon::observability::Observability::init(daemon::APP_NAME, &config.logging, root)
                .map_err(|error| error.to_string())?;
        builder = builder.setup(move |app| {
            let stop = CancellationToken::new();
            let host_stop = stop.clone();
            let handle = app.handle().clone();
            let task = async_runtime::spawn(async move {
                let result = daemon::composition::run_with_shutdown(
                    &config,
                    &name,
                    &log,
                    Some(host_stop.clone()),
                )
                .await;
                eprintln!("DAEMON_RUN={result:?}");
                let result = daemon::agent_error::finish(result, log.shutdown());
                if !host_stop.is_cancelled() {
                    // A daemon signal or startup failure also closes the shell.
                    handle.exit(i32::from(result.is_err()));
                }
                result
            });
            app.manage(Host {
                stop,
                task: Mutex::new(Some(task)),
                exit: AtomicU8::new(0),
            });
            Ok(())
        });
    }

    let app = builder.build(tauri::generate_context!())?;
    app.run(|app, event| {
        if matches!(event, RunEvent::Ready) && std::env::var_os("SPIKE_STDIN_CLOSE").is_some() {
            let window = app
                .get_webview_window("main")
                .expect("main window at Ready");
            std::thread::spawn(move || {
                let mut input = String::new();
                if std::io::stdin().read_line(&mut input).is_ok() && input.trim() == "close" {
                    window.close().expect("request native window close");
                }
            });
        }
        let RunEvent::ExitRequested { api, .. } = event else {
            return;
        };
        let Some(host) = app.try_state::<Host>() else {
            return;
        };
        match host
            .exit
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => api.prevent_exit(),
            Err(1) => {
                api.prevent_exit();
                return;
            }
            Err(_) => return,
        }
        {
            host.stop.cancel();
            let task = host.task.lock().unwrap().take().unwrap();
            let app = app.clone();
            async_runtime::spawn(async move {
                let result = task.await;
                eprintln!("HOST_JOIN={result:?}");
                app.state::<Host>().exit.store(2, Ordering::Release);
                app.exit(i32::from(!matches!(result, Ok(Ok(())))));
            });
        }
    });
    Ok(())
}
