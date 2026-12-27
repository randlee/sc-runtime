from collections.abc import Sequence as _Sequence
from os import PathLike as _PathLike
from typing import Literal as _Literal, TypedDict as _TypedDict, TypeAlias as _TypeAlias

_Json: _TypeAlias = None | bool | int | float | str | list[_Json] | dict[str, _Json]
_Path: _TypeAlias = str | _PathLike[str]
# JSON arrays are heterogeneous: each row is [list[str], str, str].
_Row: _TypeAlias = list[list[str] | str]

class _ScError:
    @property
    def code(self) -> str: ...
    @property
    def class_(self) -> str: ...
    @property
    def severity(self) -> str: ...
    @property
    def message(self) -> str: ...
    @property
    def details(self) -> dict[str, _Json]: ...
    @property
    def hints(self) -> list[str]: ...
    def to_json(self) -> str: ...

class _Success(_TypedDict):
    ok: _Literal[True]
    value: _Json
    provenance: list[_Row]

class _Failure(_TypedDict):
    ok: _Literal[False]
    error: _ScError

_LoadResult: _TypeAlias = _Success | _Failure

def load_standard(
    family: str,
    products: _Sequence[str],
    *,
    project_root: _Path | None = None,
    home: _Path | None = None,
    system_dir: _Path | None = None,
    environment: dict[str, str] | None = None,
    env_prefixes: _Sequence[str] | None = None,
    aliases: dict[str, _Sequence[str]] | None = None,
    accepts: dict[str, _Sequence[_Sequence[str]]] | None = None,
    defaults: object = None,
    flags: object = None,
) -> _LoadResult: ...
def load_files(
    files: _Sequence[tuple[_Path, bool]],
    *,
    environment: dict[str, str] | None = None,
    env_prefixes: _Sequence[str] | None = None,
    defaults: object = None,
) -> _LoadResult:
    """Merge defaults, files in caller order, then env_prefixes in caller order.

    Later sources override earlier ones; optional missing files are skipped.
    """
    ...

def write_file(path: _Path, value: object) -> _LoadResult:
    """Write JSON-compatible data; success has value None and empty provenance."""
    ...
