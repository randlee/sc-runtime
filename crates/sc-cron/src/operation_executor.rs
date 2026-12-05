//! Controller-owned runtime for physical store work.
use std::{future::Future, pin::Pin};

type Work = Pin<Box<dyn Future<Output = ()> + Send>>;

pub(super) struct Executor(tokio::sync::mpsc::UnboundedSender<Work>);

impl Executor {
    pub(super) fn start() -> std::io::Result<Self> {
        let (send, receive) = tokio::sync::mpsc::unbounded_channel::<Work>();
        let (started, ready) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("sc-cron-store".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                let runtime = match runtime {
                    Ok(runtime) => {
                        let _ = started.send(Ok(()));
                        runtime
                    }
                    Err(error) => {
                        let _ = started.send(Err(error));
                        return;
                    }
                };
                runtime.block_on(run_executor(receive)); // allow: dedicated controller executor thread, not a Tokio worker or request path; holds PhysicalGuard through store completion (ADR-RUN-0023, .97)
            })?;
        ready
            .recv()
            .map_err(|error| std::io::Error::other(error.to_string()))??;
        Ok(Self(send))
    }

    pub(super) fn submit(&self, work: Work) -> Result<(), Work> {
        self.0.send(work).map_err(|error| error.0)
    }
}

async fn run_executor(mut receive: tokio::sync::mpsc::UnboundedReceiver<Work>) {
    let mut tasks = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            work = receive.recv() => match work {
                Some(work) => { tasks.spawn(work); }
                None => break,
            },
            _ = tasks.join_next(), if !tasks.is_empty() => {}
        }
    }
    while tasks.join_next().await.is_some() {}
}
