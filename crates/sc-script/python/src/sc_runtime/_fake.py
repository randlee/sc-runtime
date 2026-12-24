"""In-memory fake host with the semantics of ``sc_script::testing::MemoryHost``
behind ``GuardedHost::dispatch`` (read-write, config read-write).

Mirrored rules: transactions run on a copy swapped in only if every step
succeeds; a single integer key is generated on insert (next id = max seen + 1);
duplicate insert is a ``storage`` error; ``like`` supports ``%`` only; a key of
the wrong width or with a null part is ``invalid_argument``; missing store,
table or named query is ``not_found``; named queries return stubbed results.
"""

from __future__ import annotations

import copy
import functools
import json
import math
from typing import Any

from ._host import INVALID_PARAMS, METHODS, HostBase, HostError

# Storage values are tagged tuples so equality matches Rust's StorageValue:
# Integer(1) != Real(1.0), and bool is stored as an integer.
NULL = ("null", None)


def _invalid(message: str) -> HostError:
    return HostError("invalid_argument", message, INVALID_PARAMS)


def _not_found(what: str, name: str) -> HostError:
    return HostError("not_found", f"{what} `{name}` not found")


def to_storage(value: Any) -> tuple:
    if value is None:
        return NULL
    if isinstance(value, bool):
        return ("int", int(value))
    if isinstance(value, int):
        if not -(2**63) <= value < 2**63:
            raise _invalid("integer exceeds i64")
        return ("int", value)
    if isinstance(value, float):
        return ("real", value)
    if isinstance(value, str):
        return ("text", value)
    if isinstance(value, (bytes, bytearray)):
        return ("blob", bytes(value))
    if isinstance(value, list):
        if not all(isinstance(b, int) and not isinstance(b, bool) and 0 <= b <= 255 for b in value):
            raise _invalid("blob must be an array of bytes")
        return ("blob", bytes(value))
    raise _invalid("objects are not storage values")


def to_json(value: tuple) -> Any:
    tag, inner = value
    if tag == "blob":
        return list(inner)
    if tag == "real" and not math.isfinite(inner):
        return None
    return inner


def _compare(left: tuple, right: tuple) -> int | None:
    (lt, lv), (rt, rv) = left, right
    numeric = ("int", "real")
    if lt in numeric and rt in numeric:
        if lt == "real" and math.isnan(lv) or rt == "real" and math.isnan(rv):
            return None
        a, b = (float(lv), float(rv)) if lt != rt else (lv, rv)
    elif lt == rt and lt in ("text", "blob"):
        a, b = lv, rv
    else:
        return None
    return (a > b) - (a < b)


def _like(text: str, pattern: str) -> bool:
    if "%" not in pattern:
        return text == pattern
    head, rest = pattern.split("%", 1)
    if not text.startswith(head):
        return False
    tail = text[len(head):]
    return any(_like(tail[at:], rest) for at in range(len(tail) + 1))


_OPS = ("eq", "ne", "lt", "le", "gt", "ge", "in", "like", "is_null", "is_not_null")


def _terms(filter_: list | None) -> list:
    terms = []
    for term in filter_ or []:
        if not isinstance(term, dict) or set(term) - {"col", "op", "value"} or "col" not in term:
            raise _invalid(f"malformed filter term {term!r}")
        op = term.get("op")
        if op not in _OPS:
            raise _invalid(f"unknown filter op `{op}`")
        value = term.get("value")
        if op == "in":
            if not isinstance(value, list):
                raise _invalid("`in` takes an array")
            values = [to_storage(v) for v in value]
        elif op in ("is_null", "is_not_null"):
            values = []
        else:
            values = [to_storage(value)]
        terms.append((term["col"], op, values))
    return terms


def _matches(row: dict, terms: list) -> bool:
    for column, op, values in terms:
        value = row.get(column, NULL)
        first = values[0] if values else NULL
        ordering = _compare(value, first)
        if op == "eq":
            ok = ordering == 0
        elif op == "ne":
            ok = ordering is not None and ordering != 0
        elif op == "lt":
            ok = ordering == -1
        elif op == "le":
            ok = ordering is not None and ordering <= 0
        elif op == "gt":
            ok = ordering == 1
        elif op == "ge":
            ok = ordering is not None and ordering >= 0
        elif op == "in":
            ok = any(_compare(value, candidate) == 0 for candidate in values)
        elif op == "like":
            ok = value[0] == "text" and first[0] == "text" and _like(value[1], first[1])
        elif op == "is_null":
            ok = value == NULL
        else:
            ok = value != NULL
        if not ok:
            return False
    return True


class _Table:
    def __init__(self, key: list[str]):
        self.key = list(key)
        self.rows: list[dict] = []
        self.next_id = 1

    def key_of(self, row: dict) -> list:
        return [row.get(column, NULL) for column in self.key]

    def position(self, key: list) -> int | None:
        if len(key) != len(self.key) or NULL in key:
            raise _invalid("invalid key width or NULL part")
        for at, row in enumerate(self.rows):
            if self.key_of(row) == key:
                return at
        return None

    def complete(self, row: dict) -> dict:
        if len(self.key) == 1:
            column = self.key[0]
            if row.get(column, NULL) == NULL:
                row[column] = ("int", self.next_id)
            if row[column][0] == "int":
                self.next_id = max(self.next_id, row[column][1] + 1)
        if NULL in self.key_of(row):
            raise _invalid("row is missing a key column")
        return row


def _row(mapping: Any) -> dict:
    if not isinstance(mapping, dict):
        raise _invalid("row must be an object")
    return {column: to_storage(value) for column, value in mapping.items()}


def _row_json(row: dict) -> dict:
    return {column: to_json(row[column]) for column in sorted(row)}


def _require(params: Any, required: tuple, optional: tuple = ()) -> dict:
    if not isinstance(params, dict):
        raise _invalid("params must be an object")
    missing = [k for k in required if k not in params]
    unknown = [k for k in params if k not in required + optional]
    if missing or unknown:
        raise _invalid(f"missing {missing} / unknown {unknown} params")
    return params


class FakeHost(HostBase):
    """In-memory host for pytest. Build it like ``MemoryHost``::

        FakeHost().table("main", "widgets", ["id"]).config("greeting", "hello")
    """

    def __init__(self, trace: dict | None = None):
        self.stores: dict[str, dict[str, _Table]] = {}
        self.queries: dict[tuple[str, str], Any] = {}
        self.config_entries: dict[str, tuple[Any, bool]] = {}
        self.events: list[dict] = []
        self.calls: list[tuple[str, dict]] = []
        self._trace = trace or {"request_id": None, "trace_id": None,
                                "span_id": None, "parent_span_id": None}

    # builders (mirror MemoryHost)
    def table(self, store: str, table: str, key: list[str]) -> "FakeHost":
        self.stores.setdefault(store, {})[table] = _Table(key)
        return self

    def stub_query(self, store: str, name: str, result: Any) -> "FakeHost":
        self.queries[(store, name)] = copy.deepcopy(result)
        return self

    def config(self, key: str, value: Any) -> "FakeHost":
        self.config_entries[key] = (value, False)
        return self

    def secret(self, key: str, value: Any) -> "FakeHost":
        self.config_entries[key] = (value, True)
        return self

    def rows(self, store: str, table: str) -> list[dict]:
        found = self.stores.get(store, {}).get(table)
        return [_row_json(row) for row in found.rows] if found else []

    def config_value(self, key: str) -> Any:
        entry = self.config_entries.get(key)
        return None if entry is None else entry[0]

    # dispatch
    def call(self, method: str, params: dict) -> Any:
        # Round-trip through JSON so a test sees exactly what the wire carries.
        params = json.loads(json.dumps(params))
        self.calls.append((method, params))
        if method not in METHODS:
            raise _invalid(f"unknown host method `{method}`")
        return json.loads(json.dumps(getattr(self, f"_do_{method}")(params)))

    def _store(self, name: str) -> dict:
        if name not in self.stores:
            raise _not_found("store", name)
        return self.stores[name]

    @staticmethod
    def _table(tables: dict, name: str) -> _Table:
        if name not in tables:
            raise _not_found("table", name)
        return tables[name]

    def _do_store_get(self, p: dict) -> Any:
        _require(p, ("store", "table", "key"))
        table = self._table(self._store(p["store"]), p["table"])
        at = table.position([to_storage(v) for v in p["key"]])
        return None if at is None else _row_json(table.rows[at])

    def _do_store_select(self, p: dict) -> list:
        _require(p, ("store", "table"), ("filter", "order", "limit", "offset"))
        terms = _terms(p.get("filter"))
        order = []
        for item in p.get("order") or []:
            column, direction = item
            if direction not in ("asc", "desc"):
                raise _invalid(f"unknown direction `{direction}`")
            order.append((column, direction))
        table = self._table(self._store(p["store"]), p["table"])
        rows = [row for row in table.rows if _matches(row, terms)]

        def cmp(a: dict, b: dict) -> int:
            for column, direction in order:
                if column in a and column in b:
                    result = _compare(a[column], b[column]) or 0
                    if result:
                        return -result if direction == "desc" else result
            return 0

        rows.sort(key=functools.cmp_to_key(cmp))
        offset = p.get("offset") or 0
        rows = rows[offset:]
        if p.get("limit") is not None:
            rows = rows[: p["limit"]]
        return [_row_json(row) for row in rows]

    def _do_store_count(self, p: dict) -> int:
        _require(p, ("store", "table"), ("filter",))
        terms = _terms(p.get("filter"))
        table = self._table(self._store(p["store"]), p["table"])
        return sum(1 for row in table.rows if _matches(row, terms))

    def _do_query(self, p: dict) -> Any:
        _require(p, ("store", "name"), ("params",))
        if (p["store"], p["name"]) not in self.queries:
            raise _not_found("query", p["name"])
        return self.queries[(p["store"], p["name"])]

    def _apply(self, tables: dict, store: str, step: Any) -> dict:
        if not isinstance(step, dict):
            raise _invalid("step must be an object")
        op = step.get("op")
        if op == "insert":
            _require(step, ("op", "table", "row"))
            table = self._table(tables, step["table"])
            row = table.complete(_row(step["row"]))
            key = table.key_of(row)
            if table.position(key) is not None:
                raise HostError("storage", "duplicate key")
            table.rows.append(row)
            return {"op": "insert", "key": [to_json(v) for v in key]}
        if op == "upsert":
            _require(step, ("op", "table", "row"))
            table = self._table(tables, step["table"])
            row = table.complete(_row(step["row"]))
            at = table.position(table.key_of(row))
            if at is None:
                table.rows.append(row)
            else:
                table.rows[at] = row
            return {"op": "upsert"}
        if op == "delete":
            _require(step, ("op", "table", "key"))
            table = self._table(tables, step["table"])
            at = table.position([to_storage(v) for v in step["key"]])
            if at is not None:
                del table.rows[at]
            return {"op": "delete", "deleted": at is not None}
        if op == "delete_where":
            _require(step, ("op", "table"), ("filter",))
            terms = _terms(step.get("filter"))
            table = self._table(tables, step["table"])
            before = len(table.rows)
            table.rows = [row for row in table.rows if not _matches(row, terms)]
            return {"op": "delete_where", "count": before - len(table.rows)}
        if op == "query":
            _require(step, ("op", "name"), ("params",))
            if (store, step["name"]) not in self.queries:
                raise _not_found("query", step["name"])
            return {"op": "query", "result": self.queries[(store, step["name"])]}
        raise _invalid(f"unknown step op `{op}`")

    def _do_transaction(self, p: dict) -> list:
        _require(p, ("store", "steps"))
        tables = self._store(p["store"])
        scratch = copy.deepcopy(tables)
        outcomes = [self._apply(scratch, p["store"], step) for step in p["steps"]]
        self.stores[p["store"]] = scratch
        return outcomes

    def _do_config_get(self, p: dict) -> Any:
        _require(p, ("key",))
        return self.config_value(p["key"])

    def _do_config_set(self, p: dict) -> None:
        _require(p, ("key", "value"))
        self.config_entries[p["key"]] = (p["value"], False)
        return None

    def _do_log(self, p: dict) -> None:
        _require(p, ("message",), ("level", "fields"))
        level = p.get("level", "info")
        if level not in ("trace", "debug", "info", "warn", "warning", "error"):
            raise _invalid(f"unknown log level `{level}`")
        self.events.append({"level": "warn" if level == "warning" else level,
                            "message": p["message"], "fields": p.get("fields") or {}})
        return None

    def _do_trace_context(self, p: dict) -> dict:
        _require(p, ())
        return dict(self._trace)
