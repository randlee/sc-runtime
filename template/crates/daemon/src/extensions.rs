//! Consumer extension hooks for daemon arguments, operations, and routes.

use std::{future::Future, path::Path, pin::Pin, sync::Arc};
use sc_command::{Doctors, Ops};
use sc_error::Error;
use tokio_util::sync::CancellationToken;
use utoipa_axum::router::OpenApiRouter;

/// A consumer's asynchronous live composition hook.
pub type Compose = dyn for<'a> Fn(
        &'a mut Ops<crate::Server>, &'a Doctors, &'a service::Stores,
        &'a Path, &'a clap::ArgMatches, CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<OpenApiRouter, Error>> + Send + 'a>> + Send + Sync;

/// One consumer extension's argument, description, and live composition hooks.
#[derive(Clone)]
pub struct Extension {
    /// Add arguments to the daemon command.
    pub args: fn(clap::Command) -> clap::Command,
    /// Register operation descriptions without opening stores.
    pub describe: fn(&mut Ops<crate::Server>) -> Result<utoipa::openapi::OpenApi, Error>,
    /// Register live operations and checks, and return extra routes.
    pub compose: Arc<Compose>,
    /// Apply the extension's middleware to the combined routes.
    pub wrap: fn(OpenApiRouter, &[String]) -> OpenApiRouter,
}

/// Shared runtime inputs used when composing consumer extensions.
pub struct Context<'a> {
    /// Directory containing the application's configuration layers.
    pub config_dir: &'a Path,
    /// Parsed daemon and extension command-line arguments.
    pub matches: &'a clap::ArgMatches,
    /// Cancellation token for draining extension work.
    pub drain: CancellationToken,
    /// Shared doctor configuration.
    pub doctor: crate::DoctorConfig,
    /// Extensions selected by the application.
    pub extensions: &'a [Extension],
    /// Host allow-list used by the runtime.
    pub allowed_hosts: &'a [String],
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
    config_dir: &Path, matches: &clap::ArgMatches, drain: CancellationToken, extensions: &[Extension],
) -> Result<OpenApiRouter, Error> {
    let mut routes = OpenApiRouter::new();
    for extension in extensions {
        routes = routes.merge((extension.compose)(ops, doctors, stores, config_dir, matches, drain.clone()).await?);
    }
    Ok(routes)
}

/// Apply consumer middleware to the combined operation and extension routes.
#[must_use]
pub fn wrap(mut router: OpenApiRouter, hosts: &[String], extensions: &[Extension]) -> OpenApiRouter {
    for extension in extensions { router = (extension.wrap)(router, hosts); }
    router
}
