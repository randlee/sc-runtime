# Phase-l intent

Make sc-runtime a framework for rapid Monty, Python and Rust integrated apps (ANC-001, ANC-018): a consumer serves an endpoint, on the CLI, HTTP and MCP, whose body is a Monty or Python script (ANC-002, ANC-018). Monty is the preferred kind: in-process, small, fast to start, with no environment to manage.

The consumer prototypes in script and ports hot endpoints to Rust with the same contract and tests (ANC-007). Registration is typed, one Rust line per endpoint (ANC-003). Scripts reach the app through one host API: storage with typed CRUD and custom queries in the same pipeline (ANC-004, ANC-011, ANC-012), config with a declared access level (ANC-013), and injected logging, with a Monty example that logs through sc-observability (ANC-005, ANC-019), with Monty-Python parity throughout (ANC-020). Timeout and cancel apply, with adjustable concurrency (ANC-015) and hot reload (ANC-014).

Python runs per call or on worker pools, never embedded (ANC-008), in a consumer-controlled environment with uv as the default (ANC-009). A scaffolded Python helper ships, plus a consumer-built wheel for calling Rust from Python (ANC-010). Testing is easy from day one (ANC-006). The template generates Python and Monty examples with tests (ANC-016, ANC-018), in a new crate, sc-script (ANC-017).

Later phases: config-only endpoints, OpenTelemetry, outbound HTTP, scheduling and streaming. First consumer: trus.
