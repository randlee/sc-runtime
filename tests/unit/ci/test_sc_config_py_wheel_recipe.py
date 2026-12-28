"""The sc-config wheel is built and tested through one `just test` arm (REQ-RUN-0004)."""

import importlib.util
import io
import re
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
ARM = "sc-config-py-wheel"
SCRIPT = "scripts/run_sc_config_py_wheel_test.py"


def load_driver():
    spec = importlib.util.spec_from_file_location(
        "sc_config_py_wheel_test", ROOT / SCRIPT
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


driver = load_driver()


class BuildCommandTests(unittest.TestCase):
    def test_host_build_has_no_target_or_compatibility(self):
        command = driver.build_command(["maturin"], Path("out"), {})
        self.assertEqual(command[:4], ["maturin", "build", "--release", "--locked"])
        self.assertEqual(
            command[command.index("--manifest-path") + 1],
            str(ROOT / "crates" / "sc-config-py" / "Cargo.toml"),
        )
        self.assertEqual(command[command.index("--out") + 1], "out")
        self.assertEqual(command[command.index("--interpreter") + 1], sys.executable)
        for absent in ("--target", "--compatibility", "--zig", "--features"):
            self.assertNotIn(absent, command)

    def test_matrix_settings_select_target_and_manylinux(self):
        environ = {
            "SC_CONFIG_PY_TARGET": "aarch64-unknown-linux-gnu",
            "SC_CONFIG_PY_MANYLINUX": "2_28",
        }
        command = driver.build_command(
            ["python", "-m", "maturin"], Path("out"), environ
        )
        self.assertEqual(
            command[command.index("--target") + 1], "aarch64-unknown-linux-gnu"
        )
        self.assertEqual(
            command[command.index("--compatibility") + 1], "manylinux_2_28"
        )
        self.assertIn("--zig", command)
        self.assertNotIn("--features", command)

    def test_empty_settings_are_unset(self):
        environ = {"SC_CONFIG_PY_TARGET": "", "SC_CONFIG_PY_MANYLINUX": ""}
        self.assertEqual(
            driver.build_command(["maturin"], Path("out"), environ),
            driver.build_command(["maturin"], Path("out"), {}),
        )

    def test_missing_maturin_is_a_named_fault(self):
        with self.assertRaisesRegex(driver.WheelTestError, "WHEEL.TOOL_MISSING"):
            driver.maturin_command(
                find_spec=lambda _name: None, which=lambda _name: None
            )
        self.assertEqual(
            driver.maturin_command(find_spec=lambda _name: object()),
            [sys.executable, "-m", "maturin"],
        )
        self.assertEqual(
            driver.maturin_command(
                find_spec=lambda _name: None, which=lambda _name: "/bin/maturin"
            ),
            ["/bin/maturin"],
        )

    def test_check_arguments_cover_the_production_wheel(self):
        args = driver.check_args(Path("dist"), Path("venv"), "win_amd64")
        self.assertEqual(
            args, ["--production", "dist", "--platform", "win_amd64", "--venv", "venv"]
        )


class OutputIsolationTests(unittest.TestCase):
    def test_overlapping_invocations_preserve_both_output_trees(self):
        # Re-enter at the build boundary to overlap lifetimes without a race.
        outputs = []
        owner, checks = mock.Mock(), mock.Mock()

        def build(command, **_options):
            out = Path(command[command.index("--out") + 1])
            out.mkdir(parents=True, exist_ok=True)
            marker = out / f"in-flight-{len(outputs)}"
            marker.write_text("retained")
            outputs.append(out)
            if len(outputs) == 1:
                self.assertEqual(driver.main({}), 0)
                self.assertTrue(
                    marker.is_file(), "second invocation deleted in-flight output"
                )
            return subprocess.CompletedProcess(command, 0)

        owner.run.side_effect = build
        with (
            tempfile.TemporaryDirectory() as temp,
            mock.patch.object(driver, "OUTPUT", Path(temp) / "wheel"),
            mock.patch.object(driver, "load_owned_process", return_value=owner),
            mock.patch.object(driver, "load_checks", return_value=checks),
            mock.patch.object(
                driver, "maturin_command", return_value=["controlled-maturin"]
            ),
            mock.patch.object(
                driver, "built_platform", return_value="controlled-platform"
            ),
            mock.patch.object(driver, "rebuild_sdist", return_value=Path("rebuilt")),
            mock.patch.object(driver, "check_sdist_wheel"),
        ):
            self.assertEqual(driver.main({}), 0)
            self.assertEqual(len(outputs), 2)
            self.assertNotEqual(outputs[0], outputs[1])


class BuildEnvironmentTests(unittest.TestCase):
    """Controlled launch contracts; real wheel builds are checked separately."""

    def environment(self):
        return {
            "MACOSX_DEPLOYMENT_TARGET": "11.0",
            "SDKROOT": "controlled-macos-sdk",
            "VSINSTALLDIR": "controlled-vs",
            "VCINSTALLDIR": "controlled-vc",
            "VCToolsInstallDir": "controlled-tools",
            "WindowsSdkDir": "controlled-windows-sdk",
            "INCLUDE": "controlled-include",
            "LIB": "controlled-lib",
            "LIBPATH": "controlled-libpath",
            "OTHER_BUILD_CONTEXT": "also-preserved",
        }

    def test_checkout_build_gets_the_complete_supplied_environment(self):
        environment = self.environment()
        owner, checks = mock.Mock(), mock.Mock()
        with (
            tempfile.TemporaryDirectory() as temp,
            mock.patch.object(driver, "OUTPUT", Path(temp) / "wheel"),
            mock.patch.object(driver, "load_owned_process", return_value=owner),
            mock.patch.object(driver, "load_checks", return_value=checks),
            mock.patch.object(
                driver, "maturin_command", return_value=["controlled-maturin"]
            ),
            mock.patch.object(
                driver, "built_platform", return_value="controlled-platform"
            ),
            mock.patch.object(driver, "rebuild_sdist", return_value=Path("rebuilt")),
            mock.patch.object(driver, "check_sdist_wheel"),
        ):
            self.assertEqual(driver.main(environment), 0)
        self.assertEqual(owner.run.call_count, 1)
        self.assertEqual(owner.run.call_args.kwargs.get("env"), environment)

    def test_sdist_export_and_relocated_build_get_the_complete_environment(self):
        environment = self.environment()
        owner = mock.Mock()
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp)
            sdists = output / "sdist"
            sdists.mkdir()
            # A declared source-layout input, not a wheel or native build proof.
            data = b"[build-system]\nrequires = []\n"
            member = tarfile.TarInfo("controlled-source/pyproject.toml")
            member.size = len(data)
            with tarfile.open(
                sdists / "sc_config_py-controlled.tar.gz", "w:gz"
            ) as archive:
                archive.addfile(member, io.BytesIO(data))
            driver.rebuild_sdist(owner, ["controlled-maturin"], environment, output)
        self.assertEqual(owner.run.call_count, 2)
        for call in owner.run.call_args_list:
            with self.subTest(command=call.args[0]):
                self.assertEqual(call.kwargs.get("env"), environment)


class RecipeWiringTests(unittest.TestCase):
    def test_binding_has_only_two_functions_and_no_own_features(self):
        crate = ROOT / "crates/sc-config-py"
        manifest = tomllib.loads((crate / "Cargo.toml").read_text())
        self.assertEqual(manifest.get("features", {}), {"default": []})
        self.assertEqual(
            set(manifest["dependencies"]),
            {"sc-config", "sc-error", "sc-error-py", "pyo3", "serde_json"},
        )
        self.assertEqual(
            sorted(p.name for p in (crate / "src").glob("*.rs")), ["lib.rs"]
        )
        source = (crate / "src/lib.rs").read_text()
        self.assertEqual(source.count("#[pyfunction("), 2)
        for removed in (
            "#[pyclass]",
            "create_exception!",
            "catch_unwind",
            "ConfigError::",
            "ERROR_VARIANTS",
            "test-hooks",
        ):
            self.assertNotIn(removed, source)

    def test_justfile_arm_runs_the_driver(self):
        justfile = (ROOT / "Justfile").read_text()
        self.assertRegex(
            justfile, rf'layer == "{ARM}" \{{ python \+ " {re.escape(SCRIPT)}" \}}'
        )

    def test_workflow_tests_only_through_the_recipe(self):
        workflow = (ROOT / ".github/workflows/sc-config-py.yml").read_text()
        self.assertIn(f"run: just test {ARM}\n", workflow)
        for direct in (
            "run_wheel_checks.py",
            "unittest",
            "pyright",
            "maturin build",
            "check_production.py",
        ):
            self.assertNotIn(
                direct, workflow, f"{direct} must run inside the just recipe"
            )

    def test_every_platform_installs_the_same_pinned_just(self):
        workflow = (ROOT / ".github/workflows/sc-config-py.yml").read_text()
        steps = workflow.split("      - name: Install just")[1:]
        self.assertEqual(len(steps), 2)
        action, arm64 = (
            step.split("      - name:")[0].split("      #")[0] for step in steps
        )
        self.assertIn("if: matrix.platform != 'win_arm64'", action)
        self.assertIn("just-version: '1.58.0'", action)
        self.assertIn("if: matrix.platform == 'win_arm64'", arm64)
        self.assertIn("JUST_ARCHIVE: just-1.58.0-aarch64-pc-windows-msvc.zip", arm64)
        self.assertRegex(arm64, r"JUST_SHA256: [0-9a-f]{64}\n")
        self.assertIn("sha256sum --check --strict", arm64)
        # A stalled download fails with curl's error inside the step limit.
        limits = {
            name: int(re.search(rf"{name}:? (\d+)\b", arm64).group(1))
            for name in (
                "--connect-timeout",
                "--max-time",
                "--retry",
                "timeout-minutes",
            )
        }
        self.assertLessEqual(limits["--connect-timeout"], limits["--max-time"])
        attempts = limits["--retry"] + 1
        backoff = sum(2**n for n in range(limits["--retry"]))
        self.assertLess(
            attempts * limits["--max-time"] + backoff, limits["timeout-minutes"] * 60
        )
        for weakened in ("continue-on-error", "|| true"):
            self.assertNotIn(weakened, workflow)


if __name__ == "__main__":
    unittest.main()
