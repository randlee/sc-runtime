## REQ-RT-0015: `DaemonConfig` is deserialisable

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

`DaemonConfig` is a public struct of `sc-runtime` and is `#[non_exhaustive]`. Field `transport` is `sc_transport::TransportConfig`, flattened by serde, and carries `endpoint`, `instance_root`, and `tcp_port`. Field `endpoint_flag` is `Option<String>`, the `--endpoint` text the project's `main` already parsed. `SC_ENDPOINT` is not a field. Field `allowed_hosts` is `Vec<String>` ([REQ-RT-0011](../REQ-RT-0011/requirements.md)) and field `ui_dir` is `Option<PathBuf>` ([REQ-RT-0013](../REQ-RT-0013/requirements.md)); both default to empty. `DaemonConfig` does not request a second listener. A project's CLI cannot name `DaemonConfig`, because the CLI does not depend on `sc-runtime`. It uses `TransportConfig` from `sc-transport` with default features. `DaemonConfig` embeds that type.

**MUST statements:**

- `DaemonConfig` MUST implement `serde::Deserialize`.

### Rationale

The project loads `DaemonConfig` as the `daemon` section of its own config (`cfg.daemon`) through `sc-config`, which deserialises with serde, and passes it to `Daemon::builder` ([REQ-RT-0001](../REQ-RT-0001/requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test deserialises a `DaemonConfig` from a JSON document with `serde_json` (a dev-dependency) and passes it to `Daemon::builder`; it compiles, which shows `DaemonConfig: serde::Deserialize`.

---
