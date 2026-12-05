include!("layouts/{{ db | replace: "postgres", "remote" | replace: "mysql", "remote" }}/{{db}}.rs");

#[cfg(feature = "cron-commands")]
pub mod cron_commands;
