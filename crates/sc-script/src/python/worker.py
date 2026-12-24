# Minimal sc-script Python worker loop (wire protocol: see the module docs of
# `sc_script::python`). Started as `python -u -c <this file>`; the full
# `sc_runtime` helper package replaces it later and must speak the same protocol.
#
# Script convention of this minimal loop: the script is exec'd with the globals
# `input` (the request), `host(method, params)`, one function per host method
# (`store_get(params)` or `store_get(**params)`), `log(message, level, **fields)`
# and `HostError`; the response is the global `result`.
import json
import os
import sys
import traceback

_METHODS = (
    "store_get", "store_select", "store_count", "query", "transaction",
    "config_get", "config_set", "trace_context",
)

# Keep the protocol channel private: stray prints and child processes write to
# stderr, and the script sees an empty stdin.
_out = os.fdopen(os.dup(1), "w", buffering=1, encoding="utf-8", newline="\n")
_in = os.fdopen(os.dup(0), "r", encoding="utf-8", newline="\n")
os.dup2(2, 1)
_null = os.open(os.devnull, os.O_RDONLY)
os.dup2(_null, 0)
os.close(_null)
sys.stdout = sys.stderr

_seq = 0


class HostError(Exception):
    """A host call failed; `code`, `message` and `data` come from the host."""

    def __init__(self, code, message, data):
        super().__init__(message)
        self.code = code
        self.message = message
        self.data = data


def _send(message):
    line = json.dumps(message, separators=(",", ":"), allow_nan=False)
    _out.write(line + "\n")
    _out.flush()


def _recv():
    line = _in.readline()
    if not line:
        return None
    return json.loads(line)


def host(method, params=None):
    global _seq
    _seq += 1
    _send({"jsonrpc": "2.0", "id": _seq, "method": method,
           "params": {} if params is None else params})
    reply = _recv()
    if reply is None:
        sys.exit(0)
    if reply.get("id") != _seq:
        raise RuntimeError("host reply out of order")
    if "error" in reply:
        error = reply["error"]
        raise HostError(error.get("code"), error.get("message"), error.get("data"))
    return reply.get("result")


def log(message, level="info", **fields):
    _send({"jsonrpc": "2.0", "method": "log",
           "params": {"level": level, "message": message, "fields": fields}})


def _binding(method):
    def call(params=None, **kwargs):
        return host(method, kwargs if params is None else params)
    call.__name__ = method
    return call


def _run(params):
    source = params["source"]
    scope = {
        "__name__": "__sc_script__",
        "__file__": source["path"],
        "input": params["input"],
        "host": host,
        "log": log,
        "HostError": HostError,
    }
    for method in _METHODS:
        scope[method] = _binding(method)
    exec(compile(source["text"], source["path"], "exec"), scope)
    return scope.get("result")


while True:
    request = _recv()
    if request is None:
        break
    try:
        if request.get("method") != "run":
            _send({"jsonrpc": "2.0", "id": request.get("id"),
                   "error": {"code": -32601, "message": "unknown method"}})
            continue
        outcome = {"jsonrpc": "2.0", "id": request["id"], "result": _run(request["params"])}
        _send(outcome)
    except Exception as error:
        _send({"jsonrpc": "2.0", "id": request.get("id"),
               "error": {"code": -32000, "message": "%s: %s" % (type(error).__name__, error),
                         "data": {"traceback": traceback.format_exc()}}})
