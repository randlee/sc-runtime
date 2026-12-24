"""serve() end to end over in-memory pipes.

The worker's stdin is pre-filled with every line the host will send, in the
order the protocol fixes (calls are strictly sequential), so no thread, sleep
or timing is involved. The replies are produced by a FakeHost from the
requests the worker wrote, checked line by line afterwards.
"""

import io
import json

from sc_runtime import serve
from sc_runtime.pytest_plugin import make_case_host


def handler(input, host):
    host.log("start", qty=input["qty"])
    out = host.transaction("main", [{"op": "insert", "table": "widgets",
                                     "row": {"name": "gear", "qty": input["qty"]}}])
    row = host.store_get("main", "widgets", out[0]["key"])
    return {"row": row, "greeting": host.config_get("greeting")}


def line(obj):
    return json.dumps(obj) + "\n"


def run_request(id_, input):
    return {"jsonrpc": "2.0", "id": id_, "method": "run",
            "params": {"endpoint": "widgets.add", "path": "add.py", "hash": "00", "input": input}}


def test_serve_runs_a_handler_through_host_calls():
    fake = make_case_host()
    # Replies the host will give, computed from the same calls the handler makes.
    expected_calls = [
        ("transaction", {"store": "main", "steps": [{"op": "insert", "table": "widgets",
                                                     "row": {"name": "gear", "qty": 3}}]}),
        ("store_get", {"store": "main", "table": "widgets", "key": [1]}),
        ("config_get", {"key": "greeting"}),
    ]
    replies = [fake.call(m, p) for m, p in expected_calls]
    inp = io.StringIO(
        line(run_request(1, {"qty": 3}))
        + "".join(line({"jsonrpc": "2.0", "id": f"w{i + 1}", "result": r}) for i, r in enumerate(replies))
        + line(run_request(2, {"qty": 1}))
        + line({"jsonrpc": "2.0", "id": "w4", "error": {"code": -32000, "message": "denied",
                                                       "data": {"kind": "access_denied"}}})
        + line({"jsonrpc": "2.0", "id": 3, "method": "nope"})
    )
    out = io.StringIO()
    serve(handler, inp, out)
    sent = [json.loads(l) for l in out.getvalue().splitlines()]

    assert sent[0] == {"jsonrpc": "2.0", "method": "log",
                       "params": {"level": "info", "message": "start", "fields": {"qty": 3}}}
    for i, (method, params) in enumerate(expected_calls):
        assert sent[1 + i] == {"jsonrpc": "2.0", "id": f"w{i + 1}", "method": method, "params": params}
    assert sent[4] == {"jsonrpc": "2.0", "id": 1, "result": [
        {"row": {"id": 1, "name": "gear", "qty": 3}, "greeting": "hello"}]}
    # Second run: the host refuses the transaction; the error reaches the run response.
    assert sent[5]["method"] == "log"
    assert sent[6]["id"] == "w4" and sent[6]["method"] == "transaction"
    assert sent[7] == {"jsonrpc": "2.0", "id": 2, "error": {
        "code": -32000, "message": "denied", "data": {"kind": "access_denied"}}}
    assert sent[8]["id"] == 3 and sent[8]["error"]["code"] == -32601
    assert len(sent) == 9


def test_a_non_dict_result_and_a_raising_handler_are_script_errors():
    inp = io.StringIO(line(run_request(1, 5)) + line(run_request(2, 0)) + "not json\n")
    out = io.StringIO()
    serve(lambda input, host: [input] if input else 1 / input, inp, out)
    sent = [json.loads(l) for l in out.getvalue().splitlines()]
    assert sent[0]["error"]["data"]["kind"] == "script"
    assert "expected dict" in sent[0]["error"]["message"]
    assert sent[1]["error"]["message"].startswith("ZeroDivisionError")
    assert sent[2]["error"]["code"] == -32700 and sent[2]["id"] is None
