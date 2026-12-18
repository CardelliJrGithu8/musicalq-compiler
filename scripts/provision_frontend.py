"""Admit a byte-exact local frontend snapshot without building or changing it."""

from __future__ import annotations

import base64
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tomllib


PIN = "63963bbcaf10b6cf01e1df1909239981d4a192a1"
PATHS = tuple(sorted((
    "Cargo.toml", "Cargo.lock", "build.rs", ".cargo/config.toml", "rust-toolchain.toml",
    "src/accounting.rs", "src/backend.rs", "src/bench.rs", "src/frontend.rs",
    "src/host.rs", "src/ir.rs", "src/lib.rs", "src/main.rs", "src/syntax.rs",
    "src/math.aud", "src/bin/audiorun.rs", "tools/bench_compare.rs",
    "tools/icount.rs", "tools/json.rs", "tools/stats.rs",
)))
RECEIPT = "source-receipt.json"
PENDING = ".source-receipt.pending.json"
PUBLISH = ".source-receipt.publish.json"


class ProvisionError(RuntimeError):
    pass


@dataclass(frozen=True)
class Blob:
    path: str
    mode: str
    oid: str
    data: bytes
    sha256: str


@dataclass(frozen=True)
class Tree:
    oid: str
    data: bytes


@dataclass(frozen=True)
class Snapshot:
    cache: str
    head: str
    tree: str
    commit: bytes
    trees: tuple[Tree, ...]
    files: tuple[Blob, ...]


def _require(condition: bool, message: str) -> None:
    if not condition:
        raise ProvisionError(message)


def _object_id(kind: str, data: bytes) -> str:
    return hashlib.sha1(f"{kind} {len(data)}\0".encode("ascii") + data).hexdigest()


def _oid(value: str) -> bool:
    return len(value) == 40 and all(c in "0123456789abcdef" for c in value)


def _git(cache: Path, *args: str) -> bytes:
    executable = shutil.which("git")
    _require(executable is not None, "Git executable unavailable")
    try:
        resolved = Path(executable).resolve(strict=True)
    except OSError as error:
        raise ProvisionError(f"cannot resolve Git executable: {error}") from error
    environment = os.environ.copy()
    environment["GIT_OPTIONAL_LOCKS"] = "0"
    command = [str(resolved), "-C", str(cache), "-c", f"safe.directory={cache}", *args]
    try:
        result = subprocess.run(command, input=None, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, timeout=30, env=environment,
                                check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise ProvisionError(f"read-only Git query failed: {args!r}: {error}") from error
    _require(result.returncode == 0,
             f"read-only Git query rejected: {args!r}: {result.stderr.decode('utf-8', 'replace')}")
    return result.stdout


def _plain(path: Path, directory: bool) -> os.stat_result:
    try:
        info = path.lstat()
    except OSError as error:
        raise ProvisionError(f"cannot inspect {path}: {error}") from error
    _require(not stat.S_ISLNK(info.st_mode) and
             not (getattr(info, "st_file_attributes", 0) & 0x400),
             f"symlink/junction/reparse point refused: {path}")
    expected = stat.S_ISDIR if directory else stat.S_ISREG
    _require(expected(info.st_mode), f"unexpected file type: {path}")
    return info


def _root(path: str | Path) -> Path:
    proposed = Path(path)
    _require(".." not in proposed.parts, "parent traversal refused")
    absolute = proposed.absolute()
    _plain(absolute, True)
    canonical = absolute.resolve(strict=True)
    _require(canonical == absolute, f"noncanonical root refused: {absolute}")
    return canonical


def _source_file(root: Path, relative: str, expected_size: int) -> bytes:
    parts = relative.split("/")
    _require(relative in PATHS and all(p not in ("", ".", "..") for p in parts),
             "source path outside fixed closure")
    parent = root
    for part in parts[:-1]:
        parent = parent / part
        _plain(parent, True)
    path = parent / parts[-1]
    info = _plain(path, False)
    _require(info.st_size == expected_size, f"source byte extent differs: {path}")
    if os.name != "nt":
        _require(not (info.st_mode & 0o111), f"cache executable mode differs from 100644: {path}")
    _require(path.resolve(strict=True).is_relative_to(root), "source escapes cache")
    try:
        return path.read_bytes()
    except OSError as error:
        raise ProvisionError(f"cannot read source {path}: {error}") from error


def _parse_tree(data: bytes) -> dict[str, tuple[str, str]]:
    entries: dict[str, tuple[str, str]] = {}
    position = 0
    while position < len(data):
        space = data.find(b" ", position)
        zero = data.find(b"\0", space + 1)
        _require(space > position and zero > space and zero + 21 <= len(data),
                 "malformed raw Git tree")
        try:
            mode = data[position:space].decode("ascii")
            name = data[space + 1:zero].decode("utf-8")
        except UnicodeError as error:
            raise ProvisionError("invalid Git tree encoding") from error
        _require(mode in ("40000", "100644", "100755", "120000", "160000"),
                 "invalid Git tree mode")
        _require(name not in ("", ".", "..") and "/" not in name and "\\" not in name,
                 "invalid Git tree component")
        _require(name not in entries, "duplicate raw Git tree name")
        entries[name] = (mode, data[zero + 1:zero + 21].hex())
        position = zero + 21
    return entries


def _package(files: dict[str, Blob]) -> None:
    try:
        manifest = tomllib.loads(files["Cargo.toml"].data.decode("utf-8"))
        lock = tomllib.loads(files["Cargo.lock"].data.decode("utf-8"))
        configuration = tomllib.loads(files[".cargo/config.toml"].data.decode("utf-8"))
        toolchain = tomllib.loads(files["rust-toolchain.toml"].data.decode("utf-8"))
    except (UnicodeError, tomllib.TOMLDecodeError) as error:
        raise ProvisionError(f"invalid frontend package control: {error}") from error
    expected = {
        "workspace": {"members": ["."], "resolver": "2"},
        "package": {"name": "musicalqlang", "version": "0.1.0", "edition": "2021", "rust-version": "1.90"},
        "bin": [{"name": "audioc", "path": "src/main.rs"},
                {"name": "bench-compare", "path": "tools/bench_compare.rs"},
                {"name": "icount", "path": "tools/icount.rs"}],
        "profile": {"release": {"opt-level": 3, "codegen-units": 1, "panic": "abort"}},
        "dependencies": {},
    }
    _require(manifest == expected, "frontend package manifest differs from audited no-dependency package")
    _require(lock == {"version": 4, "package": [{"name": "musicalqlang", "version": "0.1.0"}]},
             "frontend lock population differs")
    _require(configuration == {"build": {"rustflags": ["-C", "target-cpu=x86-64", "-C", "no-vectorize-loops", "-C", "no-vectorize-slp"]}},
             "frontend package-local configuration differs")
    _require(toolchain == {"toolchain": {"channel": "1.90.0", "profile": "minimal", "targets": ["x86_64-pc-windows-msvc"]}},
             "frontend toolchain declaration differs")
    _require(b'include_str!("math.aud")' in files["src/frontend.rs"].data,
             "embedded math source declaration missing")
    _require(bool(files["src/math.aud"].data), "embedded math source empty")
    build = files["build.rs"].data
    for token in (b'fs::read_to_string(".cargo/config.toml")', b"CARGO_ENCODED_RUSTFLAGS",
                  b"MUSICALQLANG_CONFIGURED_RUSTFLAGS", b"MUSICALQLANG_RUSTC_RELEASE"):
        _require(token in build, f"frontend build input declaration missing: {token!r}")


def _validate(snapshot: Snapshot) -> dict[str, Blob]:
    _require(isinstance(snapshot, Snapshot), "Snapshot required")
    _require(snapshot.head == PIN and _oid(PIN), "frontend HEAD differs from exact pin")
    _require(isinstance(snapshot.commit, bytes) and _object_id("commit", snapshot.commit) == PIN,
             "raw commit does not establish exact pin")
    first = snapshot.commit.split(b"\n", 1)[0]
    _require(first == f"tree {snapshot.tree}".encode("ascii") and _oid(snapshot.tree),
             "commit tree identity differs")
    trees: dict[str, dict[str, tuple[str, str]]] = {}
    for tree in snapshot.trees:
        _require(isinstance(tree.data, bytes) and _object_id("tree", tree.data) == tree.oid,
                 "raw directory tree identity differs")
        _require(tree.oid not in trees, "duplicate tree proof")
        trees[tree.oid] = _parse_tree(tree.data)
    _require(tuple(blob.path for blob in snapshot.files) == PATHS, "source closure differs from exact20-path allowlist")
    files: dict[str, Blob] = {}
    used_trees: set[str] = set()
    for blob in snapshot.files:
        _require(blob.mode == "100644" and _oid(blob.oid), "source blob mode or identity invalid")
        _require(isinstance(blob.data, bytes) and _object_id("blob", blob.data) == blob.oid and
                 hashlib.sha256(blob.data).hexdigest() == blob.sha256,
                 f"source bytes differ from Git/SHA closure: {blob.path}")
        current = snapshot.tree
        parts = blob.path.split("/")
        for part in parts[:-1]:
            _require(current in trees, "directory tree proof missing")
            used_trees.add(current)
            entry = trees[current].get(part)
            _require(entry is not None and entry[0] == "40000", "source parent is not pinned directory")
            current = entry[1]
        _require(current in trees, "leaf directory tree proof missing")
        used_trees.add(current)
        _require(trees[current].get(parts[-1]) == (blob.mode, blob.oid),
                 f"source blob is not in pinned tree: {blob.path}")
        files[blob.path] = blob
    _require(set(trees) == used_trees, "tree proof has missing or extraneous directories")
    _package(files)
    return files


def read_cache(cache: str | Path) -> Snapshot:
    root = _root(cache)
    _require(_git(root, "rev-parse", "--is-inside-work-tree").strip() == b"true", "cache is not a Git worktree")
    head = _git(root, "rev-parse", "--verify", "HEAD").decode("ascii").strip()
    _require(head == PIN, "cache HEAD differs from exact pin")
    commit = _git(root, "cat-file", "commit", PIN)
    _require(_object_id("commit", commit) == PIN, "cache commit object identity differs")
    first = commit.split(b"\n", 1)[0]
    _require(first.startswith(b"tree "), "commit lacks canonical tree header")
    tree_id = first[5:].decode("ascii")
    _require(_oid(tree_id), "commit tree header invalid")
    tree_data: dict[str, bytes] = {}
    tree_entries: dict[str, dict[str, tuple[str, str]]] = {}

    def tree(oid: str) -> dict[str, tuple[str, str]]:
        if oid not in tree_entries:
            data = _git(root, "cat-file", "tree", oid)
            _require(_object_id("tree", data) == oid, "cache tree object identity differs")
            tree_data[oid] = data
            tree_entries[oid] = _parse_tree(data)
        return tree_entries[oid]

    blobs: list[Blob] = []
    for relative in PATHS:
        current = tree_id
        parts = relative.split("/")
        for part in parts[:-1]:
            entry = tree(current).get(part)
            _require(entry is not None and entry[0] == "40000", f"pinned source directory absent: {relative}")
            current = entry[1]
        entry = tree(current).get(parts[-1])
        _require(entry is not None and entry[0] == "100644", f"pinned source file/mode absent: {relative}")
        data = _git(root, "cat-file", "blob", entry[1])
        _require(_object_id("blob", data) == entry[1], f"cache blob object identity differs: {relative}")
        _require(_source_file(root, relative, len(data)) == data, f"cached physical source differs from pinned blob: {relative}")
        blobs.append(Blob(relative, entry[0], entry[1], data, hashlib.sha256(data).hexdigest()))
    snapshot = Snapshot(str(root), head, tree_id, commit,
                        tuple(Tree(oid, data) for oid, data in sorted(tree_data.items())), tuple(blobs))
    _validate(snapshot)
    return snapshot


def _destination(workspace: str | Path, destination: str | Path) -> Path:
    root = _root(workspace)
    requested = Path(destination)
    _require(".." not in requested.parts, "destination parent traversal refused")
    path = requested if requested.is_absolute() else root / requested
    path = path.absolute()
    _require(path != root and path.is_relative_to(root), "destination outside owned workspace")
    relative = path.relative_to(root)
    parent = root
    for part in relative.parts[:-1]:
        parent = parent / part
        _plain(parent, True)
    _require(parent.resolve(strict=True) == parent and path.resolve(strict=False) == path,
             "destination alias refused")
    try:
        path.lstat()
    except FileNotFoundError:
        return path
    except OSError as error:
        raise ProvisionError(f"cannot inspect destination: {error}") from error
    raise ProvisionError("destination already occupied; preserve it and choose a fresh namespace")


def _write(path: Path, data: bytes) -> None:
    with path.open("xb") as output:
        output.write(data)
        output.flush()
        os.fsync(output.fileno())


def _copied(path: Path, files: dict[str, Blob], reserved: tuple[str, ...] = ()) -> None:
    observed: set[str] = set()
    for parent, directories, names in os.walk(path, followlinks=False):
        directory = Path(parent)
        _plain(directory, True)
        for name in directories:
            _plain(directory / name, True)
        for name in names:
            target = directory / name
            _plain(target, False)
            observed.add(target.relative_to(path).as_posix())
    _require(observed == set(PATHS) | set(reserved),
             "copied source population differs from exact closure")
    for relative in PATHS:
        _require(_source_file(path, relative, len(files[relative].data)) == files[relative].data,
                 f"copied source differs: {relative}")


def provision(workspace: str | Path, destination: str | Path, snapshot: Snapshot) -> dict:
    files = _validate(snapshot)
    path = _destination(workspace, destination)
    _require(read_cache(snapshot.cache) == snapshot, "source cache changed before provisioning")
    _require(not path.is_relative_to(Path(snapshot.cache)) and
             not Path(snapshot.cache).is_relative_to(path), "source/destination overlap refused")
    try:
        path.mkdir()
        _plain(path, True)
        _require(path.resolve(strict=True) == path, "destination changed after exclusive creation")
        for relative in PATHS:
            target = path.joinpath(*relative.split("/"))
            parent = path
            for part in relative.split("/")[:-1]:
                parent = parent / part
                if not parent.exists():
                    parent.mkdir()
                _plain(parent, True)
            _write(target, files[relative].data)
        _copied(path, files)
        receipt = {
            "schema": 1, "status": "C025_PINNED_FRONTEND_SOURCE_PROVISION_PASS",
            "acceptance": {"terminal_filename": RECEIPT, "pending_filename": PENDING,
                           "publication_candidate_filename": PUBLISH,
                           "pending_file_is_accepted": False,
                           "publication_candidate_is_accepted": False},
            "pin": PIN, "tree": snapshot.tree, "source_cache": snapshot.cache,
            "destination": str(path),
            "files": {relative: {"mode": blob.mode, "git_blob": blob.oid,
                                   "sha256": blob.sha256, "bytes": len(blob.data)}
                      for relative, blob in files.items()},
            "git_proof": {"commit_base64": base64.b64encode(snapshot.commit).decode("ascii"),
                          "trees": {tree.oid: base64.b64encode(tree.data).decode("ascii")
                                    for tree in snapshot.trees}},
        }
        pending = {**receipt, "status": "C025_FRONTEND_SOURCE_PROVISION_PENDING"}
        pending_data = (json.dumps(pending, sort_keys=True, indent=2) + "\n").encode("utf-8")
        accepted_data = (json.dumps(receipt, sort_keys=True, indent=2) + "\n").encode("utf-8")
        _write(path / PENDING, pending_data)
        _write(path / PUBLISH, accepted_data)
        _copied(path, files, reserved=(PENDING, PUBLISH))
        _require((path / PENDING).read_bytes() == pending_data and
                 (path / PUBLISH).read_bytes() == accepted_data, "unpublished receipt bytes changed")
        _require(read_cache(snapshot.cache) == snapshot, "source cache changed during provisioning")
        os.link(path / PUBLISH, path / RECEIPT)
        for temporary in (PENDING, PUBLISH):
            try:
                (path / temporary).unlink()
            except OSError:
                pass
        return receipt
    except (OSError, ProvisionError) as error:
        raise ProvisionError(f"provision failed; partial destination retained at {path}; no successful return: {error}") from error
