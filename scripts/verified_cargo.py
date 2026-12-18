"""Supported exact-frontend Cargo entry point; no integrity claim for bare Cargo."""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib
import types

ROOT = Path(__file__).resolve().parents[1]
EXPORT_PATH = "vendor/musicalqlang-92a9a07c"
DEPENDENCY_PATH = EXPORT_PATH + "/crate"
IDENTITY = {
    "revision": "92a9a07c04f36af034839e90415157a72ad70714",
    "export-manifest-sha256": "9a502dc0684664947052a2213f01108ddc030b9aa5693da589291e880a193037",
    "source-content-id": "975436922a17d06083b250f033d313f4a9a0ba3689abb5fe96e78c6633442830",
    "export-path": EXPORT_PATH,
}
SCRIPTS = {
    "export-frontend.py": "40c670b14fb84a0460310bb2911d6a1bb63591ea0b5ac0f34848daf073afc8e4",
    "verify-frontend-export.py": "10f9fbea54a4570d6d4ebb7082fa5a369155c3ff9d5cd7d72a15b60665f22e95",
}


class Refused(RuntimeError):
    pass


def need(condition, message):
    if not condition:
        raise Refused(message)


def emit(record):
    print(json.dumps(record, sort_keys=True), flush=True)


def qualified(root):
    directory = root / "scripts/frontend_export"
    payload = {}
    for name, expected in SCRIPTS.items():
        path = directory / name
        info = path.lstat()
        need(path.is_file() and not path.is_symlink() and not (getattr(info, "st_file_attributes", 0) & 0x400),
             "qualified verifier script indirection/type")
        payload[name] = path.read_bytes()
        need(hashlib.sha256(payload[name]).hexdigest() == expected, "qualified verifier script identity")
    module = types.ModuleType("musicalqlang_qualified_frontend_export")
    module.__file__ = str(directory / "export-frontend.py")
    # Execute only the checked original bytes; no loader-created __pycache__.
    exec(compile(payload["export-frontend.py"], module.__file__, "exec"), module.__dict__)
    return module


def contract(root):
    value = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf8"))
    expected = {
        "package": {"name": "musicalqcompiler", "version": "0.1.0", "edition": "2021", "rust-version": "1.90",
                    "metadata": {"musicalqlang": IDENTITY}},
        "bin": [{"name": "audioc", "path": "src/main.rs"}],
        "dependencies": {"musicalqlang": {"path": DEPENDENCY_PATH}},
        "workspace": {"exclude": [DEPENDENCY_PATH]},
        "profile": {"release": {"opt-level": 3, "codegen-units": 1, "panic": "abort"}},
    }
    need(value == expected, "root manifest differs from the supported relative dependency/identity contract")
    lib = root / "src/lib.rs"
    expected_revision = f'pub const LANGUAGE_REVISION: &str = "{IDENTITY["revision"]}";'
    reported = [line.strip() for line in lib.read_text(encoding="utf8").splitlines()
                if line.strip().startswith("pub const LANGUAGE_REVISION:")]
    need(reported == [expected_revision], "compiled frontend revision differs from the verified dependency")
    return value["package"]["metadata"]["musicalqlang"]


def verify(root):
    verifier = qualified(root)
    verifier.clean_existing_path(root, True)
    verifier.clean_existing_path(root / "scripts/frontend_export", True)
    verifier.clean_existing_path(root / "Cargo.toml", False)
    verifier.clean_existing_path(root / "Cargo.lock", False)
    identity = contract(root)
    result = verifier.verify_export(root / identity["export-path"], identity["export-manifest-sha256"], identity["revision"])
    need(result["source_content_id"] == identity["source-content-id"] and result["files_verified"] == 146
         and result["bytes_verified"] == 2254224, "verified source profile differs")
    return result


def output_path(value, root, verifier, package):
    candidate = Path(value).expanduser()
    if not candidate.is_absolute():
        candidate = root / candidate
    candidate = Path(os.path.abspath(verifier.lexical_input(candidate)))
    ancestor = candidate
    while True:
        try:
            ancestor.lstat()
            break
        except FileNotFoundError:
            need(ancestor != ancestor.parent, "output has no existing ancestor")
            ancestor = ancestor.parent
    verifier.clean_existing_path(ancestor, True)
    need(not candidate.is_relative_to(package), "Cargo home/target output must be outside the frontend export")
    return candidate


def cargo_path(value, verifier):
    need(value and "\0" not in value, "Cargo executable required")
    path = Path(value)
    if not path.is_absolute():
        need(path.name == value and value not in (".", ".."), "Cargo must be absolute or a simple PATH name")
        found = shutil.which(value)
        need(found is not None, "Cargo executable unavailable on PATH")
        path = Path(found)
    return verifier.clean_existing_path(path, False)


def metadata_identity(raw, root, frontend, target, verifier):
    value = json.loads(raw)

    def actual_path(text, directory=False):
        need(isinstance(text, str) and Path(text).is_absolute(), "Cargo metadata path must be absolute")
        return verifier.clean_existing_path(text, directory).resolve(strict=True)

    need(value.get("version") == 1 and actual_path(value.get("workspace_root"), True) == root,
         "Cargo metadata workspace root differs")
    target_value = value.get("target_directory")
    need(isinstance(target_value, str) and Path(target_value).is_absolute()
         and Path(os.path.abspath(target_value)) == target, "Cargo metadata target directory differs")
    packages = value.get("packages")
    need(isinstance(packages, list) and len(packages) == 2, "Cargo metadata requires exactly two local packages")
    by_name = {item.get("name"): item for item in packages}
    need(set(by_name) == {"musicalqcompiler", "musicalqlang"}, "Cargo metadata package identities differ")
    ids = {}
    for name, directory in [("musicalqcompiler", root), ("musicalqlang", frontend)]:
        item = by_name[name]
        need(item.get("source") is None and item.get("version") == "0.1.0"
             and actual_path(item.get("manifest_path")) == directory / "Cargo.toml", "Cargo resolved manifest/source differs")
        package_id = item.get("id")
        need(isinstance(package_id, str) and package_id, "Cargo package ID absent")
        ids[name] = package_id
        need(item.get("features") == {}, "Cargo package features differ")
        targets = item.get("targets")
        need(isinstance(targets, list) and targets, "Cargo target inventory absent")
        seen = set()
        for row in targets:
            path = actual_path(row.get("src_path"))
            need(path.is_relative_to(directory), "Cargo target source escapes its package")
            key = (row.get("name"), tuple(row.get("kind", [])), str(path))
            need(key not in seen, "Cargo target identity duplicated")
            seen.add(key)
            if name == "musicalqcompiler":
                kind = row.get("kind")
                allowed = (kind == ["lib"] and row.get("name") == name and path == root / "src/lib.rs")
                allowed |= kind == ["bin"] and row.get("name") == "audioc" and path == root / "src/main.rs"
                allowed |= (kind == ["test"] and path.parent == root / "tests" and path.stem == row.get("name"))
                allowed |= (kind == ["example"] and path.parent == root / "examples" and path.stem == row.get("name"))
                need(allowed, "Cargo compiler target differs from supported source inventory")
        if name == "musicalqcompiler":
            need((name, ("lib",), str(root / "src/lib.rs")) in seen
                 and ("audioc", ("bin",), str(root / "src/main.rs")) in seen, "Cargo compiler lib/bin targets absent")
    need(ids["musicalqcompiler"] != ids["musicalqlang"], "Cargo package IDs alias")
    root_id, frontend_id = ids["musicalqcompiler"], ids["musicalqlang"]
    need(value.get("workspace_members") == [root_id] and value.get("workspace_default_members") == [root_id],
         "Cargo workspace membership differs")
    dependencies = by_name["musicalqcompiler"].get("dependencies")
    need(isinstance(dependencies, list) and len(dependencies) == 1, "Cargo compiler dependency inventory differs")
    dependency = dependencies[0]
    need(dependency.get("name") == "musicalqlang" and dependency.get("source") is None
         and dependency.get("kind") is None and dependency.get("rename") is None and dependency.get("target") is None
         and dependency.get("optional") is False and dependency.get("features") == []
         and dependency.get("uses_default_features") is True and actual_path(dependency.get("path"), True) == frontend,
         "Cargo direct frontend dependency was redirected")
    need(by_name["musicalqlang"].get("dependencies") == [], "Cargo frontend gained dependencies")
    resolution = value.get("resolve")
    need(isinstance(resolution, dict) and resolution.get("root") == root_id, "Cargo resolution root differs")
    nodes = resolution.get("nodes")
    need(isinstance(nodes, list) and len(nodes) == 2 and {n.get("id") for n in nodes} == {root_id, frontend_id},
         "Cargo resolved graph differs")
    for node in nodes:
        need(node.get("features") == [], "Cargo resolved features differ")
        if node["id"] == root_id:
            need(node.get("dependencies") == [frontend_id]
                 and node.get("deps") == [{"name": "musicalqlang", "pkg": frontend_id, "dep_kinds": [{"kind": None, "target": None}]}],
                 "Cargo direct graph edge differs")
        else:
            need(node.get("dependencies") == [] and node.get("deps") == [], "Cargo frontend graph gained an edge")
    return {"compiler": root_id, "frontend": frontend_id, "target_directory": str(target)}


def action_arguments(args, root, target):
    argv = [args.command, "--release", "--locked", "--offline", "--manifest-path", str(root / "Cargo.toml"), "--target-dir", str(target)]
    if args.command == "build":
        argv += ["--bin", "audioc"]
    elif args.command == "check":
        argv += ["--all-targets"]
    else:
        if args.lib:
            argv += ["--lib"]
        else:
            need(re.fullmatch(r"[A-Za-z0-9_-]+", args.test_target or "") is not None, "invalid test target name")
            argv += ["--test", args.test_target]
        argv += ["--"]
        if args.filter is not None:
            need(args.filter and not args.filter.startswith("-") and "\0" not in args.filter, "invalid test filter")
            argv += [args.filter]
        if args.exact:
            need(args.filter is not None, "--exact requires --filter")
            argv += ["--exact"]
        for value in args.skip:
            need(value and not value.startswith("-") and "\0" not in value, "invalid test skip")
            argv += ["--skip", value]
        if args.nocapture:
            argv += ["--nocapture"]
        argv += ["--test-threads=1"]
    return argv


def run_child(argv, cwd, environment, capture):
    return subprocess.run(argv, cwd=cwd, env=environment, check=False,
                          stdout=subprocess.PIPE if capture else None, stderr=subprocess.PIPE if capture else None)


def execute(root, args, runner=run_child, report=emit):
    """Tests inject a child runner; CLI always binds root to this script's parent."""
    try:
        root = Path(root).resolve(strict=True)
        report({"phase": "preverify", "result": verify(root)})
        verifier = qualified(root)
        package = (root / EXPORT_PATH).resolve(strict=True)
        target = output_path(args.target_dir, root, verifier, package)
        home = output_path(args.cargo_home or os.environ.get("CARGO_HOME") or Path.home() / ".cargo", root, verifier, package)
        cargo = cargo_path(args.cargo, verifier)
        environment = dict(os.environ, CARGO_HOME=str(home), CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS="1", RUST_TEST_THREADS="1")
        action = [str(cargo)] + action_arguments(args, root, target)
    except Exception as error:
        report({"phase": "terminal", "status": "REFUSED_BEFORE_CARGO", "error": str(error)})
        return 1
    metadata = [str(cargo), "metadata", "--locked", "--offline", "--format-version", "1", "--manifest-path", str(root / "Cargo.toml")]
    code, primary_error, post_error = 1, None, None
    try:
        result = runner(metadata, root, environment, True)
        stdout, stderr = result.stdout or b"", result.stderr or b""
        report({"phase": "metadata", "argv": metadata, "exit_code": result.returncode,
                "stdout_base64": base64.b64encode(stdout).decode("ascii"), "stderr_base64": base64.b64encode(stderr).decode("ascii")})
        code = result.returncode
        if code != 0:
            primary_error = f"Cargo metadata exited {code}"
        else:
            admitted = metadata_identity(stdout, root, package / "crate", target, verifier)
            report({"phase": "metadata-admitted", "identity": admitted})
            report({"phase": "preaction-verify", "result": verify(root)})
            report({"phase": "action", "argv": action})
            result = runner(action, root, environment, False)
            code = result.returncode
            if code != 0:
                primary_error = f"Cargo {args.command} exited {code}"
    except Exception as error:
        primary_error, code = str(error), 1
    finally:
        try:
            report({"phase": "postverify", "result": verify(root)})
        except Exception as error:
            post_error = str(error)
    if post_error is not None:
        code = 1
    report({"phase": "terminal", "status": "PASSED" if code == 0 and primary_error is None else "FAILED",
            "exit_code": code, "child_error": primary_error, "postverify_error": post_error})
    return code


def parser():
    result = argparse.ArgumentParser(description=__doc__)
    result.add_argument("--cargo", required=True)
    result.add_argument("--target-dir", required=True)
    result.add_argument("--cargo-home")
    commands = result.add_subparsers(dest="command", required=True)
    commands.add_parser("build")
    commands.add_parser("check")
    test = commands.add_parser("test")
    selection = test.add_mutually_exclusive_group(required=True)
    selection.add_argument("--test-target")
    selection.add_argument("--lib", action="store_true")
    test.add_argument("--filter")
    test.add_argument("--exact", action="store_true")
    test.add_argument("--skip", action="append", default=[])
    test.add_argument("--nocapture", action="store_true")
    return result


if __name__ == "__main__":
    raise SystemExit(execute(ROOT, parser().parse_args()))
