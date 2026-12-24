"""Host calls over JSON-RPC 2.0 lines and the worker loop. See the package docstring."""

from __future__ import annotations

import json
import sys
from typing import Any, Callable, TextIO

METHODS = (
    "store_get",
    "store_select",
    "store_count",
    "query",
    "transaction",
    "config_get",
    "config_set",
    "log",
    "trace_context",
)

PARSE_ERROR = -32700
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602
SCRIPT_ERROR = -32000


class HostError(Exception):
    """A host call failed. ``kind`` names the error class (``not_found``,
    ``invalid_argument``, ``storage``, ``access_denied``, ...)."""

    def __init__(self, kind: str, message: str, code: int = SCRIPT_ERROR):
        super().__init__(message)
        self.kind = kind
        self.message = message
        self.code = code


def _drop_none(**params: Any) -> dict:
    return {k: v for k, v in params.items() if v is not None}


class HostBase:
    """The nine host methods, each mapped to ``call(method, params)``."""

    def call(self, method: str, params: dict) -> Any:  # pragma: no cover - abstract
        raise NotImplementedError

    def store_get(self, store: str, table: str, key: list) -> dict | None:
        return self.call("store_get", {"store": store, "table": table, "key": list(key)})

    def store_select(self, store: str, table: str, filter: list | None = None,
                     order: list | None = None, limit: int | None = None,
                     offset: int | None = None) -> list:
        return self.call("store_select", _drop_none(
            store=store, table=table, filter=filter, order=order, limit=limit, offset=offset))

    def store_count(self, store: str, table: str, filter: list | None = None) -> int:
        return self.call("store_count", _drop_none(store=store, table=table, filter=filter))

    def query(self, store: str, name: str, params: Any = None) -> Any:
        return self.call("query", _drop_none(store=store, name=name, params=params))

    def transaction(self, store: str, steps: list) -> list:
        return self.call("transaction", {"store": store, "steps": list(steps)})

    def config_get(self, key: str) -> Any:
        return self.call("config_get", {"key": key})

    def config_set(self, key: str, value: Any) -> None:
        return self.call("config_set", {"key": key, "value": value})

    def log(self, message: str, level: str = "info", **fields: Any) -> None:
        return self.call("log", {"level": level, "message": message, "fields": fields})

    def trace_context(self) -> dict:
        return self.call("trace_context", {})


def _write(out: TextIO, message: dict) -> None:
    out.write(json.dumps(message, separators=(",", ":")) + "\n")
    out.flush()


class Host(HostBase):
    """Host calls sent as JSON-RPC requests on ``out``; replies read from ``inp``."""

    def __init__(self, inp: TextIO, out: TextIO):
        self._inp = inp
        self._out = out
        self._next = 0

    def call(self, method: str, params: dict) -> Any:
        if method not in METHODS:
            raise HostError("invalid_argument", f"unknown host method `{method}`", INVALID_PARAMS)
        if method == "log":
            _write(self._out, {"jsonrpc": "2.0", "method": "log", "params": params})
            return None
        self._next += 1
        call_id = f"w{self._next}"
        _write(self._out, {"jsonrpc": "2.0", "id": call_id, "method": method, "params": params})
        line = self._inp.readline()
        if not line:
            raise HostError("host", f"host closed the pipe before replying to {method}")
        reply = json.loads(line)
        if reply.get("id") != call_id:
            raise HostError("host", f"reply id {reply.get('id')!r} does not match {call_id!r}")
        if "error" in reply:
            error = reply["error"]
            kind = (error.get("data") or {}).get("kind", "host")
            raise HostError(kind, error.get("message", ""), error.get("code", SCRIPT_ERROR))
        return reply.get("result")


Handler = Callable[[Any, HostBase], dict]


def _error(call_id: Any, code: int, message: str, kind: str) -> dict:
    return {"jsonrpc": "2.0", "id": call_id,
            "error": {"code": code, "message": message, "data": {"kind": kind}}}


def run_once(handler: Handler, params: dict, host: HostBase) -> dict:
    """Runs ``handler`` for one ``run`` request; returns ``{"result"}`` or ``{"error"}``."""
    try:
        output = handler(params.get("input"), host)
    except HostError as error:
        return {"error": {"code": error.code, "message": error.message,
                          "data": {"kind": error.kind}}}
    except Exception as error:  # the script's own failure becomes a run error
        return {"error": {"code": SCRIPT_ERROR, "message": f"{type(error).__name__}: {error}",
                          "data": {"kind": "script"}}}
    if not isinstance(output, dict):
        return {"error": {"code": SCRIPT_ERROR,
                          "message": f"handler returned {type(output).__name__}, expected dict",
                          "data": {"kind": "script"}}}
    return {"result": [output]}


def serve(handler: Handler, inp: TextIO | None = None, out: TextIO | None = None) -> None:
    """Worker loop: answer ``run`` requests on ``inp`` until EOF."""
    inp = sys.stdin if inp is None else inp
    out = sys.stdout if out is None else out
    host = Host(inp, out)
    while True:
        line = inp.readline()
        if not line:
            return
        if not line.strip():
            continue
        try:
            request = json.loads(line)
        except json.JSONDecodeError as error:
            _write(out, _error(None, PARSE_ERROR, str(error), "invalid_argument"))
            continue
        call_id = request.get("id")
        if request.get("method") != "run":
            if call_id is not None:
                _write(out, _error(call_id, METHOD_NOT_FOUND,
                                   f"unknown method `{request.get('method')}`", "invalid_argument"))
            continue
        reply = run_once(handler, request.get("params") or {}, host)
        _write(out, {"jsonrpc": "2.0", "id": call_id, **reply})
