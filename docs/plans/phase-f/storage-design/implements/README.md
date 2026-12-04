# sitr pointer files

One file per record. Each names the record, the language, the source files the query runs on, and one tree-sitter query. The acceptance line of the record passes when the query matches at least once in the named files.

The queries are raw tree-sitter text. They run through the Python API `sc_agent.sitr.query` of the package `sc-decidr` 0.4.1. The `sitr` command (0.3.6) runs named queries only and cannot run them.

From the repository root, for one record:

```sh
uv run --quiet --with sc-decidr==0.4.1 python - docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0013.toml <<'PY'
import pathlib, sys, tomllib
import sc_agent.sitr as sitr

p = tomllib.loads(pathlib.Path(sys.argv[1]).read_text())
total = 0
for f in p["files"]:
    env = sitr.query(p["language"], pathlib.Path(f).read_text(), p["query"])
    if not env["ok"]:
        sys.exit(f"{p['record']}: {f}: {env['error']['message']}")
    total += len(env["value"])
print(p["record"], "matches:", total)
sys.exit(0 if total else 1)
PY
```

The command exits 0 when the query matches at least once, and 1 when it matches nothing, a file is missing, or the query does not compile.

The `files` entries of the eight `REQ-DBSQ` files are real paths in `crates/sc-runtime-db-sqlite`. The `files` entry of `REQ-DBSX-0002.toml` is a planned path: the crate `sc-runtime-db-sqlx` does not exist yet.

A query can show that a construct is present. It cannot count matches or show that a construct is absent, so `REQ-DBSQ-0012.toml` does not fail on a second `Connection::open` and `REQ-DBSQ-0013.toml` does not fail on a second reader open without the read-only flag.
