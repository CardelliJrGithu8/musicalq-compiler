"""Source-guard controls with the qualified package and an injected child runner."""
from __future__ import annotations

import contextlib
from hashlib import sha256
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("compiler_verified_cargo", ROOT / "scripts/verified_cargo.py")
wc = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(wc)


def target(name, kind, path):
    return {"name": name, "kind": [kind], "src_path": str(path)}


def metadata(root, output):
    frontend = root / wc.DEPENDENCY_PATH
    compiler_id, frontend_id = "local-compiler", "local-frontend"
    return {
        "version": 1, "workspace_root": str(root), "target_directory": str(output),
        "workspace_members": [compiler_id], "workspace_default_members": [compiler_id],
        "packages": [
            {"id": compiler_id, "name": "musicalqcompiler", "version": "0.1.0", "source": None,
             "manifest_path": str(root / "Cargo.toml"), "features": {},
             "targets": [target("musicalqcompiler", "lib", root / "src/lib.rs"),
                         target("audioc", "bin", root / "src/main.rs"), target("case", "test", root / "tests/case.rs")],
             "dependencies": [{"name": "musicalqlang", "source": None, "path": str(frontend), "kind": None,
                               "rename": None, "target": None, "optional": False, "features": [], "uses_default_features": True}]},
            {"id": frontend_id, "name": "musicalqlang", "version": "0.1.0", "source": None,
             "manifest_path": str(frontend / "Cargo.toml"), "features": {},
             "targets": [target("musicalqlang", "lib", frontend / "src/lib.rs")], "dependencies": []},
        ],
        "resolve": {"root": compiler_id, "nodes": [
            {"id": compiler_id, "features": [], "dependencies": [frontend_id],
             "deps": [{"name": "musicalqlang", "pkg": frontend_id, "dep_kinds": [{"kind": None, "target": None}]}]},
            {"id": frontend_id, "features": [], "dependencies": [], "deps": []},
        ]},
    }


class VerifiedCargoControls(unittest.TestCase):
    def setUp(self):
        self.temporary = None
        retained = os.environ.get("MUSICALQ_TEST_ARTIFACT_ROOT")
        if retained:
            parent = Path(retained).resolve() / "verified-cargo"
            self.assertFalse(parent.is_relative_to((ROOT / wc.EXPORT_PATH).resolve()))
            parent.mkdir(parents=True, exist_ok=True)
            self.home = parent / ("c-" + sha256(self._testMethodName.encode("utf8")).hexdigest()[:8])
            self.home.mkdir()
            (self.home / "case.json").write_text(json.dumps({"method": self._testMethodName, "case": self.home.name}, indent=2), encoding="utf8")
        else:
            self.temporary = tempfile.TemporaryDirectory(prefix="mqc-verified-cargo-controls-")
            self.home = Path(self.temporary.name).resolve()
        self.root = self.home / "compiler with spaces"
        self.root.mkdir()
        shutil.copytree(ROOT / wc.EXPORT_PATH, self.root / wc.EXPORT_PATH)
        shutil.copytree(ROOT / "scripts/frontend_export", self.root / "scripts/frontend_export")
        for name in ["Cargo.toml", "Cargo.lock"]:
            shutil.copyfile(ROOT / name, self.root / name)
        for name in ["src/main.rs", "tests/case.rs"]:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"// Synthetic metadata target, never compiled.\n")
        shutil.copyfile(ROOT / "src/lib.rs", self.root / "src/lib.rs")
        self.package = self.root / wc.EXPORT_PATH
        self.output = self.home / "target with spaces"
        self.cargo = self.home / "stub cargo.exe"
        self.cargo.write_bytes(b"Injected runner only; this is never executed.\n")
        self.records, self.calls = [], []

    def tearDown(self):
        if self.temporary is not None:
            self.temporary.cleanup()

    def args(self, *selection):
        return wc.parser().parse_args(["--cargo", str(self.cargo), "--target-dir", str(self.output),
                                      "--cargo-home", str(self.home / "cargo-home"), *(selection or ("build",))])

    def execute(self, args=None, change_metadata=None, metadata_code=0, action_code=0, mutate=None, mutate_after_metadata=None):
        def runner(argv, cwd, environment, capture):
            self.calls.append({"argv": argv, "cwd": str(cwd), "capture": capture,
                               "cargo_home": environment["CARGO_HOME"], "target": environment["CARGO_TARGET_DIR"]})
            (self.home / "calls.json").write_text(json.dumps(self.calls, indent=2), encoding="utf8")
            if capture:
                value = metadata(self.root, self.output)
                if change_metadata:
                    change_metadata(value)
                if mutate_after_metadata:
                    mutate_after_metadata()
                return subprocess.CompletedProcess(argv, metadata_code, json.dumps(value).encode("utf8"), b"stub metadata stderr\n")
            if mutate:
                mutate()
            return subprocess.CompletedProcess(argv, action_code)

        def report(record):
            self.records.append(record)
            (self.home / "journal.json").write_text(json.dumps(self.records, indent=2), encoding="utf8")

        return wc.execute(self.root, args or self.args(), runner=runner, report=report)

    def test_valid_raw_metadata_dispatches_only_fixed_arguments(self):
        self.assertEqual(self.execute(), 0)
        self.assertEqual(len(self.calls), 2)
        first, action = self.calls
        self.assertTrue(first["capture"])
        self.assertEqual(first["argv"], [str(self.cargo), "metadata", "--locked", "--offline", "--format-version", "1",
                                         "--manifest-path", str(self.root / "Cargo.toml")])
        self.assertEqual(action["argv"], [str(self.cargo), "build", "--release", "--locked", "--offline",
                                          "--manifest-path", str(self.root / "Cargo.toml"), "--target-dir", str(self.output), "--bin", "audioc"])
        self.assertEqual(first["target"], str(self.output))
        self.assertEqual(self.records[-1]["status"], "PASSED")
        self.assertEqual([r["phase"] for r in self.records if r["phase"].endswith("verify")], ["preverify", "preaction-verify", "postverify"])

    def test_warm_success_does_not_skip_next_package_verification(self):
        self.assertEqual(self.execute(), 0)
        self.assertEqual(self.execute(), 0)
        self.assertEqual(len(self.calls), 4)
        math = self.package / "crate/src/math.aud"
        math.write_bytes(math.read_bytes() + b"\nchanged after a warm success\n")
        self.assertEqual(self.execute(), 1)
        self.assertEqual(len(self.calls), 4)
        self.assertEqual(self.records[-1]["status"], "REFUSED_BEFORE_CARGO")

    def test_stale_compiled_revision_refuses_before_cargo(self):
        path = self.root / "src/lib.rs"
        source = path.read_bytes()
        declaration = f'pub const LANGUAGE_REVISION: &str = "{wc.IDENTITY["revision"]}";'.encode("utf8")
        stale = b'pub const LANGUAGE_REVISION: &str = "a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8";'
        self.assertEqual(source.count(declaration), 1)
        path.write_bytes(source.replace(declaration, stale, 1))
        self.assertEqual(self.execute(), 1)
        self.assertEqual(self.calls, [])
        self.assertEqual(self.records, [{"phase": "terminal", "status": "REFUSED_BEFORE_CARGO",
                                         "error": "compiled frontend revision differs from the verified dependency"}])

    def test_missing_extra_altered_and_manifest_bytes_refuse_before_cargo(self):
        math = self.package / "crate/src/math.aud"
        original = math.read_bytes()
        math.unlink()
        self.assertEqual(self.execute(), 1)
        math.write_bytes(original)
        extra = self.package / "crate/unexpected-empty-directory"
        extra.mkdir()
        self.assertEqual(self.execute(), 1)
        extra.rmdir()
        math.write_bytes(original + b"different\n")
        self.assertEqual(self.execute(), 1)
        math.write_bytes(original)
        manifest = self.package / "source-export.json"
        manifest.write_bytes(manifest.read_bytes() + b" ")
        self.assertEqual(self.execute(), 1)
        self.assertEqual(self.calls, [])

    def test_case_spelling_refused_before_cargo(self):
        original = self.package / "crate/src/math.aud"
        original.rename(original.with_name("MATH.aud"))
        self.assertEqual(self.execute(), 1)
        self.assertEqual(self.calls, [])

    def test_symlink_refused_before_cargo_when_platform_supports_creation(self):
        original = self.package / "crate/src/math.aud"
        outside = self.home / "outside.aud"
        outside.write_bytes(original.read_bytes())
        original.unlink()
        try:
            original.symlink_to(outside)
        except (OSError, NotImplementedError) as error:
            original.write_bytes(outside.read_bytes())
            self.skipTest(f"symlink creation unavailable; no reparse execution claim: {error}")
        self.assertEqual(self.execute(), 1)
        self.assertEqual(self.calls, [])

    def test_root_contract_and_qualified_tool_identity_refuse_before_cargo(self):
        path = self.root / "Cargo.toml"
        original = path.read_bytes()
        path.write_bytes(original.replace(wc.DEPENDENCY_PATH.encode(), b"elsewhere/crate"))
        self.assertEqual(self.execute(), 1)
        path.write_bytes(original)
        script = self.root / "scripts/frontend_export/export-frontend.py"
        script.write_bytes(script.read_bytes() + b"\n# changed verifier\n")
        self.assertEqual(self.execute(), 1)
        self.assertEqual(self.calls, [])

    def test_wrong_resolved_manifest_git_source_and_graph_stop_action(self):
        alternate = self.home / "redirected frontend"
        alternate.mkdir()
        (alternate / "Cargo.toml").write_bytes(b"untrusted metadata location\n")
        mutations = [lambda m: m["packages"][1].update(manifest_path=str(alternate / "Cargo.toml")),
                     lambda m: m["packages"][1].update(source="git+file:///other"),
                     lambda m: m["resolve"]["nodes"][0].update(dependencies=[])]
        for mutation in mutations:
            before = len(self.calls)
            self.assertEqual(self.execute(change_metadata=mutation), 1)
            self.assertEqual(len(self.calls), before + 1)
            self.assertEqual(self.records[-1]["status"], "FAILED")

    def test_failed_metadata_still_postverifies_and_preserves_child_code(self):
        self.assertEqual(self.execute(metadata_code=13), 13)
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self.records[-2]["phase"], "postverify")
        self.assertIn("metadata exited 13", self.records[-1]["child_error"])

    def test_mutation_after_metadata_refuses_before_compile_action(self):
        math = self.package / "crate/src/math.aud"
        original = math.read_bytes()
        self.assertEqual(self.execute(mutate_after_metadata=lambda: math.write_bytes(original + b"changed")), 1)
        self.assertEqual(len(self.calls), 1)
        self.assertIsNotNone(self.records[-1]["child_error"])
        self.assertIsNotNone(self.records[-1]["postverify_error"])

    def test_failed_action_still_postverifies_and_preserves_child_code(self):
        self.assertEqual(self.execute(action_code=17), 17)
        self.assertEqual(self.records[-2]["phase"], "postverify")
        self.assertIn("build exited 17", self.records[-1]["child_error"])

    def test_post_mutation_fails_even_after_child_success_or_failure(self):
        math = self.package / "crate/src/math.aud"
        original = math.read_bytes()
        for child_code in [0, 19]:
            math.write_bytes(original)
            self.assertEqual(self.execute(action_code=child_code, mutate=lambda: math.write_bytes(original + b"changed")), 1)
            terminal = self.records[-1]
            self.assertIsNotNone(terminal["postverify_error"])
            if child_code:
                self.assertIn("exited 19", terminal["child_error"])

    def test_outputs_inside_export_are_refused_before_cargo(self):
        for field in ["target_dir", "cargo_home"]:
            args = self.args()
            setattr(args, field, str(self.package / "unexpected-output"))
            self.assertEqual(self.execute(args), 1)
        self.assertEqual(self.calls, [])
        self.assertFalse((self.package / "unexpected-output").exists())

    def test_named_filter_stays_literal_and_harness_flags_are_rejected(self):
        args = self.args("test", "--test-target", "case", "--filter", "semantics::edge", "--exact", "--skip", "some::slow", "--nocapture")
        self.assertEqual(self.execute(args), 0)
        expected_suffix = ["--", "semantics::edge", "--exact", "--skip", "some::slow", "--nocapture", "--test-threads=1"]
        self.assertEqual(self.calls[-1]["argv"][-len(expected_suffix):], expected_suffix)
        before = len(self.calls)
        for value in ["--list", "--ignored"]:
            self.assertEqual(self.execute(self.args("test", "--lib", "--filter=" + value)), 1)
            self.assertEqual(self.execute(self.args("test", "--lib", "--skip=" + value)), 1)
        self.assertEqual(len(self.calls), before)

    def test_arbitrary_manifest_and_config_forwarding_is_not_a_cli(self):
        for flag in ["--manifest-path", "--config"]:
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                self.args("build", flag, "elsewhere")


if __name__ == "__main__":
    unittest.main()
