//! Consumer extension hooks for daemon arguments, operations, and routes.

use std::{future::Future, path::Path, pin::Pin};
use sc_command::{Doctors, Ops};
use sc_error::Error;
use tokio_util::sync::CancellationToken;
use utoipa_axum::router::OpenApiRouter;

/// One consumer extension's argument, description, and live composition hooks.
pub struct Extension {
    /// Add arguments to the daemon command.
    pub args: fn(clap::Command) -> clap::Command,
    /// Register operation descriptions without opening stores.
    pub describe: fn(&mut Ops<crate::Server>) -> Result<utoipa::openapi::OpenApi, Error>,
    /// Register live operations and checks, and return extra routes.
    pub compose: for<'a> fn(
        &'a mut Ops<crate::Server>, &'a Doctors, &'a service::Stores,
        &'a Path, &'a clap::ArgMatches, CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<OpenApiRouter, Error>> + Send + 'a>>,
}

/// Add registered extension arguments to the daemon command.
#[must_use]
pub fn extension_args(mut command: clap::Command) -> clap::Command {
    for extension in crate::extensions() { command = (extension.args)(command); }
    command
}

/// Run the registered consumer composition hooks.
///
/// # Errors
/// Returns an extension's startup error.
pub async fn extend(
    ops: &mut Ops<crate::Server>, doctors: &Doctors, stores: &service::Stores,
    config_dir: &Path, matches: &clap::ArgMatches, drain: CancellationToken,
) -> Result<OpenApiRouter, Error> {
    let mut routes = OpenApiRouter::new();
    for extension in crate::extensions() {
        routes = routes.merge((extension.compose)(ops, doctors, stores, config_dir, matches, drain.clone()).await?);
    }
    Ok(routes)
}
