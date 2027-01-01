//! Saved schedule diagnostics. [REQ-CRON-0126, ANC-014]
use crate::{Cron, Schedule, validate_repo_cwd};
use sc_command::{Doctor, DoctorLevel, Finding};
use sc_invoke::{Env, EnvSourceName, EnvSources};
use sc_storage::{Transactional, Writer};
use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
};

/// Register with `doctors.register(cron.clone())` to check every stored job,
/// including disabled jobs, without invoking it or revealing environment values.
impl<S: Writer<Schedule> + Transactional + 'static> Doctor for Cron<S> {
    fn name(&self) -> &str {
        "cron"
    }

    fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
        Box::pin(async move {
            let Ok(rows) = self.list().await else {
                return vec![Finding {
                    level: DoctorLevel::Error,
                    message: "Cron could not read saved schedules.".into(),
                    hint: "Check access to the schedule store.".into(),
                }];
            };
            let mut findings = Vec::new();
            for row in &rows {
                let problems = inspect(row, self.invokers.env_sources()).await;
                if !problems.is_empty() {
                    findings.push(Finding {
                        level: DoctorLevel::Error,
                        message: format!(
                            "Cron job {} ({}): {}",
                            row.name,
                            row.id.get(),
                            problems.join(", ")
                        ),
                        hint:
                            "Check the saved directory, source registration and parent environment."
                                .into(),
                    });
                }
            }
            if findings.is_empty() {
                findings.push(Finding {
                    level: DoctorLevel::Ok,
                    message: format!("Cron checked {} saved schedules.", rows.len()),
                    hint: String::new(),
                });
            }
            findings
        })
    }
}

async fn inspect(row: &Schedule, sources: &EnvSources) -> Vec<String> {
    let mut problems = Vec::new();
    let spec = &row.job.spec;
    if let Some(name) = row.env_source.as_deref().filter(|name| *name != "map") {
        let selected = EnvSourceName::new(name)
            .ok()
            .filter(|key| sources.get(key).is_some());
        if selected.is_none() {
            problems.push("environment source is not registered".into());
        }
        match validate_repo_cwd(spec).await {
            Err(_) => problems.push("cwd is missing or outside a Git work tree".into()),
            Ok(cwd) => {
                if let Some(source) = selected
                    && sources
                        .resolve(
                            &row.job.kind,
                            Some(Path::new(&cwd)),
                            Some(&source),
                            &[],
                            &row.env,
                            &Env::new(),
                        )
                        .await
                        .is_err()
                {
                    problems.push("environment source could not be read".into());
                }
            }
        }
    } else if let Some(cwd) = spec.get("cwd").filter(|value| !value.is_null()) {
        let path = PathBuf::from(cwd.as_str().unwrap_or_default());
        if !path.is_absolute()
            || !tokio::task::spawn_blocking(move || path.is_dir())
                .await
                .unwrap_or(false)
        {
            problems.push("cwd is missing or not an absolute directory".into());
        }
    }
    for key in &row.env_passthrough {
        if key.is_empty() || key.contains(['=', '\0']) {
            problems.push("invalid passthrough name".into());
        } else if std::env::var(key).is_err() {
            problems.push(format!("parent variable {key} is missing or not Unicode"));
        }
    }
    problems
}
