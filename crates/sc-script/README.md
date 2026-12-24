# sc-script

Serve a Monty (or, later, Python) script as a typed operation. The consumer
implements `ScriptHost`; sc-script routes script host calls to it, enforces the
endpoint's access mode and config level, and bounds each call with a timeout,
a concurrency cap and cancellation.

```rust
use sc_command::AccessMode;
use sc_command::OpName;
use sc_script::{Script, ScriptEndpoint};
use std::time::Duration;

const NAME: OpName = match OpName::new("widget.count") {
    Some(name) => name,
    None => panic!("invalid op name"),
};

let endpoint: ScriptEndpoint<serde_json::Value, serde_json::Value> =
    ScriptEndpoint::new(NAME, Script::monty("scripts/widget_count.py"))
        .access(AccessMode::ReadOnly)
        .timeout(Duration::from_secs(5));
assert_eq!(endpoint.name().as_str(), "widget.count");
assert_eq!(endpoint.access_mode(), AccessMode::ReadOnly);
```

MIT licensed.
