"""Synthetic source-admission controls; never alter a real frontend cache."""

from __future__ import annotations

from dataclasses import replace
import hashlib
import importlib
import json
from pathlib import Path
import stat
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import provision_frontend as pf


MANIFEST = b'''[workspace]
members = ["."]
resolver = "2"
[package]
name = "musicalqlang"
version = "0.1.0"
edition = "2021"
rust-version = "1.90"
[[bin]]
name = "audioc"
path = "src/main.rs"
[[bin]]
name = "bench-compare"
path = "tools/bench_compare.rs"
[[bin]]
name = "icount"
path = "tools/icount.rs"
[profile.release]
opt-level = 3
codegen-units = 1
panic = "abort"
[dependencies]
'''


def oid(kind: str, data: bytes) -> str:
    return hashlib.sha1(f"{kind} {len(data)}\0".encode("ascii") + data).hexdigest()


class Fixture:
    def __init__(self, workspace: Path, changes: dict[str, bytes] | None = None,
                 modes: dict[str, str] | None = None):
        self.cache = workspace / "synthetic cache"
        self.cache.mkdir()
        self.calls: list[tuple[str, ...]] = []
        self.objects: dict[tuple[str, str], bytes] = {}
        self.data = {name: (f"synthetic source {name}\n").encode() for name in pf.PATHS}
        self.data.update({
            "Cargo.toml": MANIFEST,
            "Cargo.lock": b'version = 4\n[[package]]\nname = "musicalqlang"\nversion = "0.1.0"\n',
            ".cargo/config.toml": b'[build]\nrustflags = ["-C", "target-cpu=x86-64", "-C", "no-vectorize-loops", "-C", "no-vectorize-slp"]\n',
            "rust-toolchain.toml": b'[toolchain]\nchannel = "1.90.0"\nprofile = "minimal"\ntargets = ["x86_64-pc-windows-msvc"]\n',
            "src/frontend.rs": b'const MATH: &str = include_str!("math.aud");\n',
            "src/math.aud": b'fn synthetic_math(x: f32) -> f32 { x }\n',
            "build.rs": b'fs::read_to_string(".cargo/config.toml")\nCARGO_ENCODED_RUSTFLAGS\nMUSICALQLANG_CONFIGURED_RUSTFLAGS\nMUSICALQLANG_RUSTC_RELEASE\n',
        })
        self.data.update(changes or {})
        entries: dict[str, dict] = {}
        for name, data in self.data.items():
            path = self.cache.joinpath(*name.split("/"))
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            current = entries
            parts = name.split("/")
            for part in parts[:-1]:
                current = current.setdefault(part, {})
            blob = oid("blob", data)
            self.objects[("blob", blob)] = data
            current[parts[-1]] = ((modes or {}).get(name, "100644"), blob)

        def tree(directory: dict) -> str:
            raw = b""
            for name, value in sorted(directory.items()):
                mode, object_id = ("40000", tree(value)) if isinstance(value, dict) else value
                raw += mode.encode() + b" " + name.encode() + b"\0" + bytes.fromhex(object_id)
            object_id = oid("tree", raw)
            self.objects[("tree", object_id)] = raw
            return object_id

        self.tree = tree(entries)
        self.commit = (f"tree {self.tree}\nauthor Synthetic <fixture@example.invalid> 0 +0000\n"
                       "committer Synthetic <fixture@example.invalid> 0 +0000\n\nSynthetic source admission fixture.\n").encode()
        self.pin = oid("commit", self.commit)
        self.head = self.pin
        self.objects[("commit", self.pin)] = self.commit

    def git(self, cache: Path, *args: str) -> bytes:
        if cache != self.cache:
            raise AssertionError("unexpected cache read")
        self.calls.append(args)
        if args == ("rev-parse", "--is-inside-work-tree"):
            return b"true\n"
        if args == ("rev-parse", "--verify", "HEAD"):
            return (self.head + "\n").encode()
        if len(args) == 3 and args[0] == "cat-file":
            return self.objects[(args[1], args[2])]
        raise AssertionError(f"mutating/unexpected Git command: {args}")


class SourceProvisionControls(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="c025-source-controls-")
        self.workspace = Path(self.temporary.name).resolve()
        self.fixture = Fixture(self.workspace)
        self.actual_git = pf._git
        self.pin_patch = mock.patch.object(pf, "PIN", self.fixture.pin)
        self.git_patch = mock.patch.object(pf, "_git", self.fixture.git)
        self.pin_patch.start()
        self.git_patch.start()

    def tearDown(self):
        self.git_patch.stop()
        self.pin_patch.stop()
        self.temporary.cleanup()

    def snapshot(self):
        return pf.read_cache(self.fixture.cache)

    def changed_fixture(self, changes=None, modes=None):
        new_workspace = self.workspace / "another fixture"
        new_workspace.mkdir()
        fixture = Fixture(new_workspace, changes, modes)
        return fixture

    def test_exact_allowlist_and_raw_proof(self):
        snapshot = self.snapshot()
        self.assertEqual(len(snapshot.files), 20)
        self.assertEqual(tuple(blob.path for blob in snapshot.files), pf.PATHS)
        self.assertEqual(oid("commit", snapshot.commit), snapshot.head)
        self.assertTrue(all(oid("tree", tree.data) == tree.oid for tree in snapshot.trees))
        self.assertTrue(all(oid("blob", blob.data) == blob.oid for blob in snapshot.files))
        self.assertTrue(all(call[0] in ("cat-file", "rev-parse") for call in self.fixture.calls))

    def test_wrong_head_refuses(self):
        self.fixture.head = "0" * 40
        with self.assertRaisesRegex(pf.ProvisionError, "HEAD differs"):
            self.snapshot()

    def test_modified_cached_physical_bytes_refuse(self):
        (self.fixture.cache / "src/math.aud").write_bytes(b"modified synthetic cache")
        with self.assertRaisesRegex(pf.ProvisionError, "source.*differs"):
            self.snapshot()

    def test_missing_cached_embedded_file_refuses(self):
        (self.fixture.cache / "src/math.aud").unlink()
        with self.assertRaises(pf.ProvisionError):
            self.snapshot()

    def test_detached_raw_blob_refuses(self):
        key = next(key for key in self.fixture.objects if key[0] == "blob")
        self.fixture.objects[key] += b"detached"
        with self.assertRaisesRegex(pf.ProvisionError, "blob object identity differs"):
            self.snapshot()

    def test_detached_raw_tree_refuses(self):
        self.fixture.objects[("tree", self.fixture.tree)] += b"detached"
        with self.assertRaisesRegex(pf.ProvisionError, "tree object identity differs"):
            self.snapshot()

    def test_detached_raw_commit_refuses(self):
        self.fixture.objects[("commit", self.fixture.pin)] += b"detached"
        with self.assertRaisesRegex(pf.ProvisionError, "commit object identity differs"):
            self.snapshot()

    def test_git_executable_resolution_is_lazy_and_absolute(self):
        executable = self.workspace / "synthetic git.exe"
        executable.write_bytes(b"synthetic executable placeholder; never executed")
        completed = SimpleNamespace(returncode=0, stdout=b"query bytes", stderr=b"")
        with mock.patch.object(pf.shutil, "which", return_value=str(executable)) as which:
            with mock.patch.object(pf.subprocess, "run", return_value=completed) as run:
                result = self.actual_git(self.fixture.cache, "rev-parse", "--verify", "HEAD")
        self.assertEqual(result, b"query bytes")
        which.assert_called_once_with("git")
        self.assertEqual(run.call_args.args[0][0], str(executable.resolve()))
        self.assertEqual(run.call_args.kwargs["env"]["GIT_OPTIONAL_LOCKS"], "0")
        self.assertEqual(run.call_args.args[0][-3:], ["rev-parse", "--verify", "HEAD"])

    def test_pinned_blob_mode_refuses(self):
        fixture = self.changed_fixture(modes={"src/math.aud": "100755"})
        with mock.patch.object(pf, "PIN", fixture.pin), mock.patch.object(pf, "_git", fixture.git):
            with self.assertRaisesRegex(pf.ProvisionError, "file/mode absent"):
                pf.read_cache(fixture.cache)

    def test_manifest_dependency_sources_and_overrides_refuse(self):
        additions = (b'new_dependency = "1"\n',
                     b'\n[build-dependencies]\ncc = "1"\n',
                     b'\n[dev-dependencies]\nhelper = "1"\n',
                     b'\n[target.x86_64-pc-windows-msvc.dependencies]\nhelper = "1"\n',
                     b'\n[patch.crates-io]\nhelper = { path = "elsewhere" }\n')
        for index, addition in enumerate(additions):
            with self.subTest(addition=addition):
                location = self.workspace / f"manifest fixture {index}"
                location.mkdir()
                fixture = Fixture(location, {"Cargo.toml": MANIFEST + addition})
                with mock.patch.object(pf, "PIN", fixture.pin), mock.patch.object(pf, "_git", fixture.git):
                    with self.assertRaisesRegex(pf.ProvisionError, "manifest differs"):
                        pf.read_cache(fixture.cache)

    def test_lock_config_toolchain_and_build_inputs_refuse(self):
        changes = ({"Cargo.lock": b'version = 4\n'},
                   {".cargo/config.toml": b'[build]\nrustflags = []\n'},
                   {"rust-toolchain.toml": b'[toolchain]\nchannel = "stable"\n'},
                   {"build.rs": b"removed build inputs\n"},
                   {"src/frontend.rs": b"removed embedded math declaration\n"},
                   {"src/math.aud": b""})
        for index, change in enumerate(changes):
            with self.subTest(change=change):
                location = self.workspace / f"control fixture {index}"
                location.mkdir()
                fixture = Fixture(location, change)
                with mock.patch.object(pf, "PIN", fixture.pin), mock.patch.object(pf, "_git", fixture.git):
                    with self.assertRaises(pf.ProvisionError):
                        pf.read_cache(fixture.cache)

    def test_spaces_destination_success_and_receipt(self):
        snapshot = self.snapshot()
        receipt = pf.provision(self.workspace, "admitted frontend with spaces", snapshot)
        destination = self.workspace / "admitted frontend with spaces"
        self.assertEqual(receipt["status"], "C025_PINNED_FRONTEND_SOURCE_PROVISION_PASS")
        self.assertEqual(json.loads((destination / pf.RECEIPT).read_text()), receipt)
        self.assertFalse((destination / pf.PENDING).exists())
        self.assertFalse((destination / pf.PUBLISH).exists())
        self.assertEqual(len(receipt["files"]), 20)
        self.assertFalse(receipt["acceptance"]["pending_file_is_accepted"])
        for blob in snapshot.files:
            self.assertEqual((destination / blob.path).read_bytes(), blob.data)
            self.assertEqual((self.fixture.cache / blob.path).read_bytes(), blob.data)

    def test_source_mutation_after_snapshot_refuses_before_writes(self):
        snapshot = self.snapshot()
        (self.fixture.cache / "src/math.aud").write_bytes(b"changed after read")
        with self.assertRaises(pf.ProvisionError), mock.patch.object(pf, "_write") as write:
            pf.provision(self.workspace, "must remain absent", snapshot)
        self.assertFalse(write.called)
        self.assertFalse((self.workspace / "must remain absent").exists())

    def test_snapshot_bytes_missing_or_reordered_refuse_before_helpers(self):
        snapshot = self.snapshot()
        damaged = replace(snapshot.files[0], data=b"changed immutable record")
        variants = (replace(snapshot, files=(damaged, *snapshot.files[1:])),
                    replace(snapshot, files=snapshot.files[:-1]),
                    replace(snapshot, files=tuple(reversed(snapshot.files))))
        for candidate in variants:
            with self.subTest(candidate=candidate.files[0].path):
                with mock.patch.object(pf, "read_cache") as read, mock.patch.object(pf, "_write") as write:
                    with self.assertRaises(pf.ProvisionError):
                        pf.provision(self.workspace, "must remain absent", candidate)
                self.assertFalse(read.called)
                self.assertFalse(write.called)
                self.assertFalse((self.workspace / "must remain absent").exists())

    def test_destination_reuse_preserves_bytes_and_refuses_helpers(self):
        snapshot = self.snapshot()
        occupied = self.workspace / "occupied"
        occupied.mkdir()
        (occupied / "sentinel").write_bytes(b"predecessor")
        with mock.patch.object(pf, "read_cache") as read, mock.patch.object(pf, "_write") as write:
            with self.assertRaisesRegex(pf.ProvisionError, "already occupied"):
                pf.provision(self.workspace, occupied, snapshot)
        self.assertFalse(read.called)
        self.assertFalse(write.called)
        self.assertEqual((occupied / "sentinel").read_bytes(), b"predecessor")

    def test_parent_traversal_outside_and_workspace_root_refuse(self):
        snapshot = self.snapshot()
        destinations = ("../outside", self.workspace.parent / "outside", self.workspace)
        for destination in destinations:
            with self.subTest(destination=str(destination)), mock.patch.object(pf, "read_cache") as read:
                with self.assertRaises(pf.ProvisionError):
                    pf.provision(self.workspace, destination, snapshot)
                self.assertFalse(read.called)

    def test_occupied_dangling_entry_refuses(self):
        snapshot = self.snapshot()
        destination = self.workspace / "synthetic dangling alias"
        original = Path.lstat

        def inspect(path):
            if path == destination:
                return SimpleNamespace(st_mode=stat.S_IFLNK | 0o777, st_file_attributes=0x400)
            return original(path)

        with mock.patch.object(Path, "lstat", inspect), mock.patch.object(pf, "read_cache") as read:
            with self.assertRaises(pf.ProvisionError):
                pf.provision(self.workspace, destination, snapshot)
        self.assertFalse(read.called)
        self.assertFalse(destination.exists())

    def test_parent_junction_and_canonical_alias_refuse(self):
        snapshot = self.snapshot()
        parent = self.workspace / "synthetic alias parent"
        parent.mkdir()
        original_stat = Path.lstat
        original_resolve = Path.resolve

        def inspect(path):
            if path == parent:
                return SimpleNamespace(st_mode=stat.S_IFDIR | 0o755, st_file_attributes=0x400)
            return original_stat(path)

        def resolve(path, strict=False):
            if path == parent:
                return self.workspace.parent
            return original_resolve(path, strict=strict)

        for patch in (mock.patch.object(Path, "lstat", inspect), mock.patch.object(Path, "resolve", resolve)):
            with patch, mock.patch.object(pf, "read_cache") as read:
                with self.assertRaises(pf.ProvisionError):
                    pf.provision(self.workspace, parent / "absent", snapshot)
            self.assertFalse(read.called)
        self.assertFalse((parent / "absent").exists())

    def test_source_file_reparse_type_refuses(self):
        bad = self.fixture.cache / "src/math.aud"
        original = Path.lstat

        def inspect(path):
            if path == bad:
                return SimpleNamespace(st_mode=stat.S_IFREG | 0o644, st_file_attributes=0x400)
            return original(path)

        with mock.patch.object(Path, "lstat", inspect):
            with self.assertRaisesRegex(pf.ProvisionError, "reparse point refused"):
                self.snapshot()

    def test_copy_fault_retains_partial_and_fresh_recovery(self):
        snapshot = self.snapshot()
        write = pf._write
        count = 0

        def fail(path, data):
            nonlocal count
            count += 1
            if count == 3:
                raise OSError("injected storage failure")
            write(path, data)

        with mock.patch.object(pf, "_write", fail):
            with self.assertRaisesRegex(pf.ProvisionError, "partial destination retained"):
                pf.provision(self.workspace, "failed copy", snapshot)
        failed = self.workspace / "failed copy"
        self.assertTrue(failed.is_dir())
        partial = {path.relative_to(failed).as_posix(): path.read_bytes()
                   for path in failed.rglob("*") if path.is_file()}
        self.assertEqual(len(partial), 2)
        self.assertFalse((failed / pf.RECEIPT).exists())
        with self.assertRaises(pf.ProvisionError):
            pf.provision(self.workspace, failed, snapshot)
        pf.provision(self.workspace, "fresh recovery", snapshot)
        self.assertEqual(partial, {path.relative_to(failed).as_posix(): path.read_bytes()
                                   for path in failed.rglob("*") if path.is_file()})

    def test_copy_tamper_or_extra_file_cannot_accept(self):
        snapshot = self.snapshot()
        write = pf._write
        for extra in (False, True):
            destination = self.workspace / f"copy tamper {extra}"

            def tamper(path, data):
                write(path, data)
                if path.name == "stats.rs":
                    target = destination / ("unexpected.bin" if extra else "src/math.aud")
                    target.write_bytes(b"injected copy mutation")

            with mock.patch.object(pf, "_write", tamper):
                with self.assertRaisesRegex(pf.ProvisionError, "source"):
                    pf.provision(self.workspace, destination, snapshot)
            self.assertFalse((destination / pf.RECEIPT).exists())

    def test_source_mutation_during_copy_retains_unaccepted_pending(self):
        snapshot = self.snapshot()
        write = pf._write

        def change(path, data):
            write(path, data)
            if path.name == "stats.rs":
                (self.fixture.cache / "src/math.aud").write_bytes(b"source changed during copy")

        with mock.patch.object(pf, "_write", change):
            with self.assertRaises(pf.ProvisionError):
                pf.provision(self.workspace, "source race", snapshot)
        failed = self.workspace / "source race"
        self.assertTrue((failed / pf.PENDING).exists())
        self.assertFalse((failed / pf.RECEIPT).exists())
        self.assertFalse(json.loads((failed / pf.PENDING).read_text())["acceptance"]["pending_file_is_accepted"])
        self.assertEqual(json.loads((failed / pf.PENDING).read_text())["status"],
                         "C025_FRONTEND_SOURCE_PROVISION_PENDING")

    def test_final_copy_check_after_pending_write_refuses(self):
        snapshot = self.snapshot()
        write = pf._write
        destination = self.workspace / "late tamper"

        def tamper(path, data):
            write(path, data)
            if path.name == pf.PENDING:
                (destination / "src/math.aud").write_bytes(b"late copied source mutation")

        with mock.patch.object(pf, "_write", tamper):
            with self.assertRaises(pf.ProvisionError):
                pf.provision(self.workspace, destination, snapshot)
        self.assertTrue((destination / pf.PENDING).exists())
        self.assertFalse((destination / pf.RECEIPT).exists())

    def test_pending_write_and_publication_failures_never_accept(self):
        snapshot = self.snapshot()
        write = pf._write

        def fail_pending(path, data):
            if path.name == pf.PENDING:
                path.write_bytes(data[:80])
                raise OSError("injected pending write failure")
            write(path, data)

        with mock.patch.object(pf, "_write", fail_pending):
            with self.assertRaises(pf.ProvisionError):
                pf.provision(self.workspace, "pending fault", snapshot)
        self.assertFalse((self.workspace / "pending fault" / pf.RECEIPT).exists())
        with mock.patch.object(pf.os, "link", side_effect=OSError("injected publication failure")):
            with self.assertRaises(pf.ProvisionError):
                pf.provision(self.workspace, "publication fault", snapshot)
        failed = self.workspace / "publication fault"
        self.assertTrue((failed / pf.PENDING).exists())
        self.assertTrue((failed / pf.PUBLISH).exists())
        self.assertFalse((failed / pf.RECEIPT).exists())

    def test_publication_candidate_write_failure_never_accepts(self):
        snapshot = self.snapshot()
        write = pf._write

        def fail_candidate(path, data):
            if path.name == pf.PUBLISH:
                path.write_bytes(data[:80])
                raise OSError("injected publication candidate write failure")
            write(path, data)

        with mock.patch.object(pf, "_write", fail_candidate):
            with self.assertRaises(pf.ProvisionError):
                pf.provision(self.workspace, "candidate fault", snapshot)
        failed = self.workspace / "candidate fault"
        self.assertEqual(json.loads((failed / pf.PENDING).read_text())["status"],
                         "C025_FRONTEND_SOURCE_PROVISION_PENDING")
        self.assertTrue((failed / pf.PUBLISH).exists())
        self.assertFalse((failed / pf.RECEIPT).exists())

    def test_publication_refuses_overwrite(self):
        snapshot = self.snapshot()
        link = pf.os.link
        destination = self.workspace / "publication collision"

        def collision(source, target):
            target.write_bytes(b"foreign occupied terminal")
            link(source, target)

        with mock.patch.object(pf.os, "link", collision):
            with self.assertRaises(pf.ProvisionError):
                pf.provision(self.workspace, destination, snapshot)
        self.assertEqual((destination / pf.RECEIPT).read_bytes(), b"foreign occupied terminal")

    def test_cleanup_fault_retains_only_declared_unaccepted_temporaries(self):
        snapshot = self.snapshot()
        unlink = Path.unlink

        def fail(path, *args, **kwargs):
            if path.name in (pf.PENDING, pf.PUBLISH):
                raise OSError("injected temporary cleanup failure")
            return unlink(path, *args, **kwargs)

        with mock.patch.object(Path, "unlink", fail):
            receipt = pf.provision(self.workspace, "cleanup fault", snapshot)
        destination = self.workspace / "cleanup fault"
        self.assertEqual(json.loads((destination / pf.RECEIPT).read_text()), receipt)
        self.assertEqual(json.loads((destination / pf.PENDING).read_text())["status"],
                         "C025_FRONTEND_SOURCE_PROVISION_PENDING")
        self.assertEqual((destination / pf.PUBLISH).read_bytes(), (destination / pf.RECEIPT).read_bytes())
        observed = {path.relative_to(destination).as_posix()
                    for path in destination.rglob("*") if path.is_file()}
        self.assertEqual(observed, set(pf.PATHS) | {pf.RECEIPT, pf.PENDING, pf.PUBLISH})

    def test_import_does_not_invoke_git_or_subprocess(self):
        with mock.patch.object(pf.subprocess, "run", side_effect=AssertionError("import invoked subprocess")) as run:
            importlib.reload(pf)
        self.assertFalse(run.called)


def cases(suite):
    for case in suite:
        if isinstance(case, unittest.TestSuite):
            yield from cases(case)
        else:
            yield case.id()


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(SourceProvisionControls)
    names = list(cases(suite))
    result = unittest.TextTestRunner(verbosity=2, stream=sys.stderr).run(suite)
    report = {"schema": 1,
              "status": "C025_FRONTEND_PROVISION_CONTROLS_PASS" if result.wasSuccessful() else "C025_FRONTEND_PROVISION_CONTROLS_FAIL",
              "tests_run": result.testsRun, "failures": len(result.failures),
              "errors": len(result.errors), "skips": len(result.skipped),
              "control_names": names}
    print(json.dumps(report, sort_keys=True))
    sys.exit(0 if result.wasSuccessful() else 1)
