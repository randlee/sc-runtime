import json
from pathlib import Path

import pytest

from sc_runtime import METHODS, FakeHost, HostError

CASES = json.loads((Path(__file__).parent / "cases.json").read_text(encoding="utf-8"))


def test_the_shared_case_table_passes_on_the_fake_host(case_host):
    for case in CASES:
        assert case["method"] in METHODS
        reply = case_host.call(case["method"], case["params"])
        assert reply == case["expect"], case["name"]
    assert len(case_host.rows("main", "widgets")) == 1


def test_every_method_has_a_python_function():
    for method in METHODS:
        assert callable(getattr(FakeHost, method))


def test_a_failed_step_commits_nothing_and_a_stubbed_query_returns_its_stub(case_host):
    case_host.stub_query("main", "bump", {"changed": 2})
    insert = {"op": "insert", "table": "widgets", "row": {"name": "gear"}}
    ok = case_host.transaction("main", [insert, {"op": "query", "name": "bump"}])
    assert ok[1] == {"op": "query", "result": {"changed": 2}}
    with pytest.raises(HostError) as missing:
        case_host.transaction("main", [insert, {"op": "query", "name": "missing"}])
    assert missing.value.kind == "not_found"
    assert len(case_host.rows("main", "widgets")) == 1
    dup = {"op": "insert", "table": "widgets", "row": {"id": 7}}
    with pytest.raises(HostError) as duplicate:
        case_host.transaction("main", [dup, dup])
    assert duplicate.value.kind == "storage"
    assert len(case_host.rows("main", "widgets")) == 1


def test_a_stubbed_query_reaches_the_endpoint(fake_host):
    fake_host.table("main", "widgets", ["id"]).stub_query("main", "top", [{"id": 4}])

    def endpoint(input, host):
        return {"top": host.query("main", "top", {"n": input["n"]})}

    assert endpoint({"n": 1}, fake_host) == {"top": [{"id": 4}]}
    assert fake_host.calls[-1] == ("query", {"store": "main", "name": "top", "params": {"n": 1}})


def test_values_filters_and_order(fake_host):
    fake_host.table("s", "t", ["k"])
    fake_host.transaction("s", [
        {"op": "insert", "table": "t", "row": {"k": "a", "on": True, "b": [1, 2], "x": 1.5}},
        {"op": "insert", "table": "t", "row": {"k": "b", "on": False, "x": 2}},
        {"op": "insert", "table": "t", "row": {"k": "c", "on": None, "x": 3}},
    ])
    assert fake_host.store_get("s", "t", ["a"]) == {"k": "a", "on": 1, "b": [1, 2], "x": 1.5}
    pick = lambda f: [r["k"] for r in fake_host.store_select("s", "t", filter=f, order=[["k", "asc"]])]
    assert pick([{"col": "x", "op": "gt", "value": 1}]) == ["a", "b", "c"]
    assert pick([{"col": "x", "op": "in", "value": [2, 3.0]}]) == ["b", "c"]
    assert pick([{"col": "k", "op": "like", "value": "%b%"}]) == ["b"]
    assert pick([{"col": "on", "op": "is_null"}]) == ["c"]
    assert pick([{"col": "on", "op": "ne", "value": True}]) == ["b"]
    assert [r["k"] for r in fake_host.store_select("s", "t", order=[["x", "desc"]], offset=1)] == ["b", "a"]
    assert fake_host.transaction("s", [{"op": "delete_where", "table": "t",
                                        "filter": [{"col": "x", "op": "lt", "value": 3}]}]) == [
        {"op": "delete_where", "count": 2}]
    with pytest.raises(HostError) as bad:
        fake_host.store_get("s", "t", [None])
    assert bad.value.kind == "invalid_argument"


def test_log_and_trace_context(fake_host):
    fake_host.log("hi", level="warn", n=1)
    assert fake_host.events == [{"level": "warn", "message": "hi", "fields": {"n": 1}}]
    assert fake_host.trace_context()["request_id"] is None
