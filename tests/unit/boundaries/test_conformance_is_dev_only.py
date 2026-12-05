"""sc-lint counts sc-storage's conformance kit as test code; keep it out of production builds."""

import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def production_enablers(manifest):
    """Return the [dependencies] tables (incl. target-specific) that enable sc-storage's conformance."""
    tables = [("dependencies", manifest.get("dependencies", {}))]
    for target, section in manifest.get("target", {}).items():
        tables.append(
            (f"target.{target}.dependencies", section.get("dependencies", {}))
        )
    return [
        name
        for name, deps in tables
        if isinstance(deps.get("sc-storage"), dict)
        and "conformance" in deps["sc-storage"].get("features", [])
    ]


class ConformanceIsDevOnly(unittest.TestCase):
    def test_no_crate_enables_conformance_from_dependencies(self):
        found = {
            str(path.relative_to(ROOT)): hits
            for path in sorted(ROOT.glob("crates/*/Cargo.toml"))
            if (hits := production_enablers(tomllib.loads(path.read_text())))
        }
        self.assertEqual(found, {})

    def test_detects_a_production_enabler(self):
        manifest = tomllib.loads(
            '[dependencies]\nsc-storage = { path = "x", features = ["conformance"] }\n'
            '[dev-dependencies]\nsc-storage = { path = "x", features = ["conformance"] }\n'
        )
        self.assertEqual(production_enablers(manifest), ["dependencies"])
        dev_only = tomllib.loads(
            '[dev-dependencies]\nsc-storage = { path = "x", features = ["conformance"] }\n'
        )
        self.assertEqual(production_enablers(dev_only), [])


if __name__ == "__main__":
    unittest.main()
