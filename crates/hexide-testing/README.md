# hexide-testing

Test tools for patterns the Hexide architecture documents (the hexide
repository's `docs/`). It holds only what a Hexide document endorses; the first
is the deterministic-tests guideline (`docs/guidelines/deterministic-tests.md`).
Shared by sc-runtime's crates and by consumers; use it only as a dev-dependency.

- `HANG_GUARD`: the one hang-guard constant (1800 s). It ends a hung test and is
  never a pass/fail decision on a slow host.
- `virtual_time()`: an injected clock (`Now`) and wait (`Wait`) that advance only
  when the test waits.
- `recv_guarded`: receive with the hang guard as the only deadline; a failure
  reports the state captured so far.
- `await_guarded` (feature `tokio`): the same for a future, on tokio's own clock.
- `child`: a `Command` with exactly the declared environment, nothing inherited.

Helpers join only when the same helper is used in two places. The crate is
built in sc-runtime and moves to the hexide repository after its first publish.
