"""pytest plugin (entry point ``sc_runtime``): fixtures for endpoint tests.

* ``fake_host``: an empty ``FakeHost``; build it with ``.table``, ``.config``,
  ``.secret`` and stub named queries with ``.stub_query``.
* ``case_host``: the host the shared case table expects (store ``main``,
  table ``widgets`` keyed by ``id``, config ``greeting = "hello"``), the same
  as ``sc_script::testing::case_host``.
"""

from __future__ import annotations

import pytest

from ._fake import FakeHost


def make_case_host() -> FakeHost:
    return FakeHost().table("main", "widgets", ["id"]).config("greeting", "hello")


@pytest.fixture
def fake_host() -> FakeHost:
    return FakeHost()


@pytest.fixture
def case_host() -> FakeHost:
    return make_case_host()
