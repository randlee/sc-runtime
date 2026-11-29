"""Strictly typed use of every production export; checked against the wheel."""
import sc_config


def describe(error: sc_config.Error) -> str:
    fields = (
        error.path, error.line, error.column, error.message, error.variable,
        error.files, error.variables, error.key, error.paths, error.extension,
        error.feature, error.origin, error.name, error.source,
    )
    recovery: str | None = error.recovery
    return f"{error.kind} {error.code}: {error}; {recovery}; {fields}"


def inspect(result: sc_config.Result) -> None:
    if result.is_ok():
        value = result.value
        assert value == result.unwrap()
        rows = result.provenance
        if rows is not None:
            for path, kind, name in rows:
                print(path, kind, name)
    if result.is_err():
        error = result.error
        if error is not None:
            print(describe(error))
        try:
            result.unwrap()
        except sc_config.ConfigError as failure:
            print(describe(failure.error))


inspect(sc_config.load_standard(
    "sc", ["tool"], project_root=".", home=".", system_dir=".",
    environment={}, env_prefixes=["TOOL_"], aliases={"TOOL_X": ["x"]},
    accepts={"tool": [["x"]]}, defaults={"x": 1}, flags={"x": 2},
))
inspect(sc_config.load_files([], environment={}, env_prefixes=[], defaults={"x": 1}))
for variant in sc_config.ERROR_VARIANTS:
    print(variant)
