# Phase N release notes (unreleased)

## Optional chat sessions

The new `sc-ai` crate stores sessions, runs, approvals and ordered events in
the application's database. It supports Codex app-server sessions and an
optional Ollama HTTP adapter. The generated application enables both adapters
when you select `ai: true`. You choose the profiles available to users.
An empty profile list lets you configure the app before connecting a backend.

The CLI and web panel use the same operations. A client can resume from an
event cursor. On recovery, unfinished runs and pending approvals become
Unknown. Check the outcome before submitting new work. Stopping an Ollama
response closes the stream and preserves committed text. The remote server
may continue computing.

## What changes for existing applications

- **Generation.** Omitting `ai` is equivalent to setting it to `false`.
  A database is required only if you enable AI or another option that
  requires storage. Enabling AI adds a store migration, profile configuration,
  daemon and CLI bindings, and the panel and Nuxt UI dependency for web apps.
- **Invocation.** Jobs can request individual daemon environment variables or
  select a registered source. A working directory alone does not trigger
  file reads. Interactive sessions support line reads, cancellation and
  supervised process cleanup.
- **Configuration.** `sc-config` adds `DotEnvSource` for file snapshots,
  `StandardContext::for_directory` and `DirectoryCache` for applications
  resolving configuration across working directories.
- **Scheduling.** Replace `CronApp::env` with per-schedule environment fields.
  A named source requires a working directory in a Git worktree. Lists
  return environment names and omit saved values.
- **Diagnostics.** Applications can compose checks with `sc_command::Doctors`.
  The generated AI application includes `doctor` and an editable check for
  missing profiles.

Follow the [upgrade guide](../upgrade/phase-n.md) for Rust API changes,
generation options, profile setup and CLI examples.
