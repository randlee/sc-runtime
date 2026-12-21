# sc-runtime v0.6.0 — Jiff Timestamps in the Scheduler, and Atomic Config Writes

**Released:** December 18, 2026 · **Tag:** `v0.6.0` · **Previous:** `v0.5.2` (December 9, 2026)

[Release](https://github.com/randlee/sc-runtime/releases/tag/v0.6.0)

```toml
sc-runtime             = "0.6.0"
sc-config              = "0.6.0"
sc-transport           = "0.6.0"
sc-command             = "0.6.0"
sc-record-attr         = "0.6.0"
sc-storage             = "0.6.0"
sc-runtime-db-sqlite   = "0.6.0"
sc-runtime-db-sqlx     = "0.6.0"
sc-invoke              = "0.6.0"
monty-invoke           = "0.6.0"
sc-cron                = "0.6.0"
```

All eleven crates share one version; `sc-config-py` 0.6.0 is the Python distribution.

---

## Breaking changes

- **`sc-cron` timestamps are `jiff`.** `sc_cron::Timestamp` is now `jiff::Timestamp` (was `chrono::DateTime<Utc>`). Code that implements `Clock` or does arithmetic on schedule times moves to `jiff`.
- **`sc-cron` parses with `croner` 5.** Seconds are required and the year is optional. Full weekday names such as `Sunday` are now rejected; `L` (last day) and `#` (nth weekday) are now accepted. Check stored schedules before upgrading.
- **`sc-command`: `OpError.details` is `Option<Box<Value>>`** (was `Option<Value>`).

## Config and Python developers

- `sc_config::write_file` writes a config file atomically: it syncs a temporary file before renaming it, preserves the existing permissions and writes through symlinks.
- `sc-config-py` adds `write_file`, with output byte-identical to the Rust writer.
- Configuration keys keep their order. This turns on `preserve_order` for `serde_json`, which Cargo feature unification applies to your whole build.

## Plugin authors and template users

- `rmcp` is pinned to the 3.13 minor series, and the 3.9 compatibility workaround is gone.
- `monty-invoke` moves to Monty 1.7.0.
- `sc-cron`'s `CronError` implements `Display` and `std::error::Error`.
- Generated projects declare the 0.6.0 dependency set.

---

## Upgrading

1. Bump all eleven crates to `0.6.0` together; a mixed set is not supported.
2. Replace `chrono` types at the `sc-cron` boundary with `jiff`.
3. Check cron expressions for full weekday names.
4. Update code that constructs or destructures `OpError.details`.
