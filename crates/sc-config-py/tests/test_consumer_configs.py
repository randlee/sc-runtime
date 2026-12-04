"""Verbatim main-checkout .sc configurations through the installed wheel.

The manifest retains every source even when shapes share one representative.
Expected values were captured with stdlib tomllib / PyYAML, independently of
sc-config. The isolated wheel environment itself does not install PyYAML.
"""

import hashlib
import json
from pathlib import Path

import pytest
import sc_config

CORPUS = Path(__file__).parent / "fixtures" / "consumer_configs"
MANIFEST = json.loads((CORPUS / "manifest.json").read_text(encoding="utf-8"))


@pytest.mark.parametrize("case", MANIFEST["fixtures"], ids=lambda case: case["id"])
def test_main_checkout_configuration_loads_through_wheel(case):
    path = CORPUS / case["fixture"]
    sources = ", ".join(
        f"{s['repo']}/{s['path']}@{s['commit']}" for s in case["sources"]
    )
    assert hashlib.sha256(path.read_bytes()).hexdigest() == case["sha256"], sources
    result = sc_config.load_files([(path, False)], environment={})
    assert result["ok"] is True, f"{sources}: {result.get('error')}"
    # JSON spelling also distinguishes booleans from integers (True == 1 in Python).
    assert json.dumps(result["value"], sort_keys=True) == json.dumps(
        case["expected"], sort_keys=True
    ), sources
