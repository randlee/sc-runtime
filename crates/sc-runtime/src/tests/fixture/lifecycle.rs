#![cfg(test)]
//! Application cleanup retains singleton and successful store ownership.

use super::*;

use hexide_testing::HANG_GUARD;

async fn cleanup_blocks_restart(startup_error: bool) {
    let dir = tempfile::tempdir().expect("root");
    let config = rooted_config(dir.path());
    let owner_config = config.clone();
    let (ready, serving) = oneshot::channel();
    let stop = tokio_util::sync::CancellationToken::new();
    let stopping = stop.clone();
    let (worker_tx, worker_rx) = oneshot::channel();
    let (draining, drained) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let store = Arc::new(());
    let store_lifetime = Arc::downgrade(&store);
    let task = tokio::spawn(async move {
        Daemon::builder(&app(), &owner_config)
            .stores(move || async move {
                let worker = tokio::spawn(async move {
                    let _ = released.await;
                });
                worker_tx.send(worker).expect("worker owner");
                if startup_error {
                    Err(crate::tests::store_errors::make(
                        crate::tests::store_errors::OPEN,
                        "failed",
                        "retry",
                        None,
                    ))
                } else {
                    Ok(store)
                }
            })
            .routes(|_| OpenApiRouter::new())
            .shutdown_on(stopping)
            .with_control(RunControl::detached())
            .run_with_cleanup_and_bound(
                move |ep| {
                    let _ = ready.send(ep);
                },
                move || async move {
                    if !startup_error {
                        assert!(
                            store_lifetime.upgrade().is_some(),
                            "stores survive through cleanup"
                        );
                    }
                    let worker = worker_rx.await.expect("started worker");
                    draining.send(()).expect("drain notice");
                    worker.await.expect("worker joined");
                },
            )
            .await
    });
    if !startup_error {
        hexide_testing::await_guarded(serving, &"ready bound")
            .await
            .expect("serving");
        stop.cancel();
    }
    hexide_testing::await_guarded(drained, &"drain bound")
        .await
        .expect("draining");
    let opened = Arc::new(AtomicBool::new(false));
    let opened_second = Arc::clone(&opened);
    let second = Daemon::builder(&app(), &config)
        .stores(move || async move {
            opened_second.store(true, Ordering::SeqCst);
            Ok(())
        })
        .routes(|()| OpenApiRouter::new())
        .with_control(RunControl::detached())
        .run();
    let result = hexide_testing::await_guarded(second, &"contender bound").await;
    assert!(
        matches!(result, Err(ref error) if matches!(crate::RuntimeError::of(error), Some(crate::RuntimeError::LockHeld { .. })))
    );
    assert!(
        !opened.load(Ordering::SeqCst),
        "replacement cannot start its worker while old worker drains"
    );
    release.send(()).expect("release drain");
    let result = hexide_testing::await_guarded(task, &"join bound")
        .await
        .expect("join");
    assert_eq!(result.is_err(), startup_error);
    let stop = tokio_util::sync::CancellationToken::new();
    let replacement = Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .shutdown_on(stop.clone())
        .with_control(RunControl::detached())
        .run_with_cleanup_and_bound(move |_| stop.cancel(), || async {});
    hexide_testing::await_guarded(replacement, &"replacement bind and shutdown guard")
        .await
        .expect("replacement binds after old worker join");
}

#[tokio::test]
async fn cleanup_holds_instance_and_stores_until_worker_joins() {
    cleanup_blocks_restart(false).await;
}

#[tokio::test]
async fn cleanup_holds_instance_after_worker_startup_error() {
    cleanup_blocks_restart(true).await;
}

#[tokio::test]
async fn early_error_drops_unused_startup_sender_before_cleanup() {
    let dir = tempfile::tempdir().expect("root");
    let mut config = rooted_config(dir.path());
    config.endpoint_flag = Some("not-an-endpoint".to_owned());
    let (sender, receiver) = oneshot::channel::<()>();
    let run = Daemon::builder(&app(), &config)
        .stores(move || async move {
            let _ = sender.send(());
            Ok(())
        })
        .routes(|()| OpenApiRouter::new())
        .with_control(RunControl::detached())
        .run_with_cleanup(move || async move {
            assert!(
                receiver.await.is_err(),
                "unused startup closure must drop first"
            );
        });
    assert!(
        hexide_testing::await_guarded(run, &"cleanup cannot deadlock")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn shutdown_during_store_open_binds_before_cleanup_and_releases_lock() {
    let dir = tempfile::tempdir().expect("root");
    let config = rooted_config(dir.path());
    let stop = tokio_util::sync::CancellationToken::new();
    let (entered, mut opening) = oneshot::channel();
    let (release, held) = oneshot::channel::<()>();
    let (cleaned, mut cleanup) = oneshot::channel();
    let (bound, mut ready) = oneshot::channel();
    let run = Daemon::builder(&app(), &config)
        .stores(move || async move {
            entered.send(()).expect("store-open witness");
            held.await.expect("test holds store startup");
            Ok(())
        })
        .routes(|()| OpenApiRouter::new())
        .shutdown_on(stop.clone())
        .with_control(RunControl::detached())
        .run_with_cleanup_and_bound(
            move |endpoint| bound.send(endpoint).expect("bound witness"),
            move || async move {
                ready.try_recv().expect("binding precedes cleanup");
                cleaned.send(()).expect("cleanup witness");
            },
        );
    let mut run = std::pin::pin!(run);
    assert!(futures_util::poll!(run.as_mut()).is_pending());
    opening
        .try_recv()
        .expect("stores reached the controlled wait");
    assert!(
        crate::lock::acquire(dir.path()).is_err(),
        "startup holds the lock"
    );

    stop.cancel();
    assert!(futures_util::poll!(run.as_mut()).is_pending());
    assert!(!release.is_closed(), "shutdown retains pending store setup");
    assert!(matches!(
        cleanup.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    assert!(
        crate::lock::acquire(dir.path()).is_err(),
        "startup still owns lock"
    );
    release.send(()).expect("allow stores to finish");
    hexide_testing::await_guarded(run.as_mut(), &"released startup and cleanup guard")
        .await
        .expect("clean shutdown");
    cleanup
        .try_recv()
        .expect("cleanup completed before returning");
    assert!(
        crate::lock::acquire(dir.path()).is_ok(),
        "shutdown releases the lock"
    );
}

fn spawn_run(
    config: DaemonConfig,
    token: tokio_util::sync::CancellationToken,
    replacement: Option<tokio_util::sync::CancellationToken>,
) -> (
    tokio::task::JoinHandle<Result<(), sc_error::Error>>,
    oneshot::Receiver<sc_transport::Endpoint>,
) {
    let (bound, ready) = oneshot::channel();
    let run = tokio::spawn(async move {
        let builder = Daemon::builder(&app(), &config)
            .shutdown_on(token)
            .stores(|| async { Ok(()) })
            .routes(|()| OpenApiRouter::new())
            .with_control(RunControl::detached());
        let builder = match replacement {
            Some(token) => builder.shutdown_on(token),
            None => builder,
        };
        builder
            .run_with_cleanup_and_bound(
                move |endpoint| {
                    let _ = bound.send(endpoint);
                },
                || async {},
            )
            .await
    });
    (run, ready)
}

#[tokio::test]
async fn shutdown_on_stops_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = rooted_config(dir.path());
    config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    let stop = tokio_util::sync::CancellationToken::new();
    let (run, ready) = spawn_run(config, stop.clone(), None);
    hexide_testing::await_guarded(ready, &"shutdown_on_stops_run")
        .await
        .unwrap();
    stop.cancel();
    hexide_testing::await_guarded(run, &"shutdown_on_stops_run")
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn cancelled_token_starts_shutdown_after_bind() {
    let dir = tempfile::tempdir().unwrap();
    let config = rooted_config(dir.path());
    let token = tokio_util::sync::CancellationToken::new();
    token.cancel();
    let (run, mut ready) = spawn_run(config, token, None);
    hexide_testing::await_guarded(run, &"shutdown hang guard")
        .await
        .expect("run task")
        .expect("clean shutdown");
    ready
        .try_recv()
        .expect("pre-cancelled token still reports binding");
    assert!(dir.path().join("daemon.lock").exists());
    assert!(
        crate::lock::acquire(dir.path()).is_ok(),
        "cleanup releases lock"
    );
}

#[tokio::test]
async fn shutdown_on_second_call_replaces_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = rooted_config(dir.path());
    config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    let first = tokio_util::sync::CancellationToken::new();
    first.cancel();
    let second = tokio_util::sync::CancellationToken::new();
    let stop = second.clone();
    let (run, ready) = spawn_run(config, first, Some(second));
    let endpoint = hexide_testing::await_guarded(ready, &"shutdown_on_second_call_replaces_first")
        .await
        .unwrap();
    let sc_transport::Endpoint::Tcp(addr) = endpoint else {
        panic!("TCP");
    };
    let body: serde_json::Value = reqwest::Client::builder()
        .timeout(HANG_GUARD)
        .build()
        .unwrap()
        .get(format!("http://{addr}/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        body["ok"], true,
        "the first cancelled token must no longer stop this daemon"
    );
    stop.cancel();
    hexide_testing::await_guarded(run, &"shutdown_on_second_call_replaces_first")
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn on_bound_not_called_when_lock_held() {
    let dir = tempfile::tempdir().unwrap();
    let config = rooted_config(dir.path());
    let _lock = crate::lock::acquire(dir.path()).unwrap();
    let bound = Arc::new(AtomicBool::new(false));
    let observed = bound.clone();
    let error = Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .with_control(RunControl::detached())
        .run_with_cleanup_and_bound(
            move |_| {
                observed.store(true, Ordering::SeqCst);
            },
            || async {},
        )
        .await
        .unwrap_err();
    assert!(matches!(
        crate::RuntimeError::of(&error),
        Some(crate::RuntimeError::LockHeld { .. })
    ));
    assert!(!bound.load(Ordering::SeqCst));
}
