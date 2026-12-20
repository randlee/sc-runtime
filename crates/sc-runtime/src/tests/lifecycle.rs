#![cfg(test)]
//! Application cleanup retains singleton and successful store ownership.

use super::*;

use crate::constants::HANG_GUARD;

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
                    Err(RuntimeError::stores_failed(
                        "STORE.OPEN",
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
        tokio::time::timeout(HANG_GUARD, serving)
            .await
            .expect("ready bound")
            .expect("serving");
        stop.cancel();
    }
    tokio::time::timeout(HANG_GUARD, drained)
        .await
        .expect("drain bound")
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
    let result = tokio::time::timeout(HANG_GUARD, second)
        .await
        .expect("contender bound");
    assert!(matches!(result, Err(ref error) if error.kind() == crate::RuntimeErrorKind::LockHeld));
    assert!(
        !opened.load(Ordering::SeqCst),
        "replacement cannot start its worker while old worker drains"
    );
    release.send(()).expect("release drain");
    let result = tokio::time::timeout(HANG_GUARD, task)
        .await
        .expect("join bound")
        .expect("join");
    assert_eq!(result.is_err(), startup_error);
    let _stop = tokio_util::sync::CancellationToken::new();
    let stopping = _stop.clone();
    _stop.cancel();
    Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .shutdown_on(stopping)
        .with_control(RunControl::detached())
        .run()
        .await
        .expect("replacement starts after old worker join");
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
        tokio::time::timeout(HANG_GUARD, run)
            .await
            .expect("cleanup cannot deadlock")
            .is_err()
    );
}

#[tokio::test]
async fn shutdown_on_stops_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = rooted_config(dir.path());
    config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    let token = tokio_util::sync::CancellationToken::new();
    let stop = token.clone();
    let (bound, ready) = oneshot::channel();
    let run = tokio::spawn(async move {
        Daemon::builder(&app(), &config)
            .shutdown_on(token)
            .stores(|| async { Ok(()) })
            .routes(|()| OpenApiRouter::new())
            .with_control(RunControl::detached())
            .run_with_cleanup_and_bound(
                move |endpoint| {
                    let _ = bound.send(endpoint);
                },
                || async {},
            )
            .await
    });
    tokio::time::timeout(HANG_GUARD, ready)
        .await
        .unwrap()
        .unwrap();
    stop.cancel();
    tokio::time::timeout(HANG_GUARD, run)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn cancel_before_bind_stops_after_bind() {
    let dir = tempfile::tempdir().unwrap();
    let config = rooted_config(dir.path());
    let token = tokio_util::sync::CancellationToken::new();
    token.cancel();
    let (bound, ready) = oneshot::channel();
    tokio::time::timeout(
        HANG_GUARD,
        Daemon::builder(&app(), &config)
            .stores(|| async { Ok(()) })
            .shutdown_on(token)
            .routes(|()| OpenApiRouter::new())
            .with_control(RunControl::detached())
            .run_with_cleanup_and_bound(
                move |endpoint| {
                    let _ = bound.send(endpoint);
                },
                || async {},
            ),
    )
    .await
    .unwrap()
    .unwrap();
    ready
        .await
        .expect("bind and callback precede shutdown even when already cancelled");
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
    let (bound, ready) = oneshot::channel();
    let run = tokio::spawn(async move {
        Daemon::builder(&app(), &config)
            .shutdown_on(first)
            .stores(|| async { Ok(()) })
            .routes(|()| OpenApiRouter::new())
            .shutdown_on(second)
            .with_control(RunControl::detached())
            .run_with_cleanup_and_bound(
                move |endpoint| {
                    let _ = bound.send(endpoint);
                },
                || async {},
            )
            .await
    });
    let endpoint = tokio::time::timeout(HANG_GUARD, ready)
        .await
        .unwrap()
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
    tokio::time::timeout(HANG_GUARD, run)
        .await
        .unwrap()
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
    assert_eq!(error.kind(), crate::RuntimeErrorKind::LockHeld);
    assert!(!bound.load(Ordering::SeqCst));
}
