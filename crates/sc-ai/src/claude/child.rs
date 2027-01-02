//! The sole Claude process launch path, through the supervised session API.
use sc_error::Error;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

const CLAUDE_LINE_LIMIT: usize = 8 * 1024 * 1024;

pub(super) struct Child {
    session: sc_invoke::Session,
}

impl Child {
    pub(super) async fn spawn(
        spec: &sc_invoke::LaunchSpec,
        env: sc_invoke::Env,
        cancel: CancellationToken,
    ) -> Result<Self, Error> {
        let session = sc_invoke::spawn_session_with(
            spec,
            env,
            cancel,
            sc_invoke::SessionOptions::new().with_line_limit(CLAUDE_LINE_LIMIT),
        )
        .await?;
        Ok(Self { session })
    }

    pub(super) async fn send(&mut self, line: &str) -> Result<(), Error> {
        self.session.send_line(line).await
    }

    pub(super) async fn next(&mut self) -> Result<Option<Value>, Error> {
        self.session
            .next_line()
            .await?
            .map(|line| {
                serde_json::from_str(&line)
                    .map_err(|error| crate::error::backend_unavailable("claude").with_source(error))
            })
            .transpose()
    }

    pub(super) async fn terminate(&mut self) -> Result<(), Error> {
        self.session.terminate().await
    }

    pub(super) async fn wait(&mut self) -> Result<sc_invoke::SessionExit, Error> {
        self.session.wait().await
    }
}
