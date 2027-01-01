//! Saved schedule diagnostics. [REQ-CRON-0126, ANC-014]
use crate::{Cron, CwdRule, Schedule, cwd_rule, validate_cwd};
use sc_command::{Doctor, DoctorLevel, Finding};
use sc_invoke::{Env, EnvSourceName, EnvSources};
use sc_storage::{Transactional, Writer};
use std::{future::Future, path::Path, pin::Pin};

/// Register with `doctors.register(cron.clone())` to check every stored job,
/// including disabled jobs, without invoking it or revealing environment values.
impl<S: Writer<Schedule> + Transactional + 'static> Doctor for Cron<S> {
    fn name(&self) -> &str {
        "cron"
    }

    fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
        Box::pin(async move {
            let Ok(rows) = self.rows().await else {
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
    match cwd_rule(spec, row.env_source.as_deref()) {
        CwdRule::WorkTree(name) => {
            let selected = EnvSourceName::new(name)
                .ok()
                .filter(|key| sources.get(key).is_some());
            if selected.is_none() {
                problems.push("environment source is not registered".into());
            }
            match validate_cwd(spec, true).await {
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
        }
        CwdRule::Directory if validate_cwd(spec, false).await.is_err() => {
            problems.push("cwd is missing or not an absolute directory".into())
        }
        CwdRule::Directory | CwdRule::Unspecified => {}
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
