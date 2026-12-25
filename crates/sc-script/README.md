# sc-script

Declares the source, access metadata and call timeout of application script endpoints.

```rust
use sc_command::{AccessMode, OpName};
use sc_script::{Script, ScriptEndpoint, DEFAULT_TIMEOUT};

let name = OpName::new("example.script").expect("valid operation name");
let endpoint = ScriptEndpoint::new(name, Script::Monty("scripts/example.py".into()));
assert_eq!(endpoint.access, AccessMode::ReadOnly);
assert_eq!(endpoint.timeout, DEFAULT_TIMEOUT);
```
