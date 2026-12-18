import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import posixpath
import re
import stat
import subprocess
import sys
import tomllib


SCHEMA = "musicalqlang.private-frontend-source-export/1"
PROFILE = "unchanged-manifest-crate/1"
DECLARED_TARGETS_PROFILE = "unchanged-manifest-crate/2"
PROFILES = (PROFILE, DECLARED_TARGETS_PROFILE)
CONTENT_SCHEMA = "musicalqlang.private-crate-source-content/1"
ROOT_INPUTS = frozenset({"Cargo.toml", "Cargo.lock", "build.rs", "rust-toolchain.toml", ".cargo/config.toml", ".gitattributes"})
ASSET_INPUTS = frozenset({"examples/gain.aud", "examples/musical/polyphonic.aud", "library/processors/control-ramp.aud", "tools/fixtures/interpolation-bridge.aud", "tools/fixtures/streamed-interpolation-bridge.aud"})
PROFILE_ASSET_PRODUCER = "tests/fixtures/vp002_keel_native/profile_asset_producer.rs"
CLAIMS = {"source_projection_only": True, "canonical_integration_tests_included": False, "native_tools_or_toolchains_included": False, "compiler_dependency_changed": False, "release_or_runtime_qualification": False, "public_distribution_permission": False}
README = ("# Private MusicalQLang frontend source projection\n\n"
          "This private source tree contains exact Git blob bytes selected by unchanged-manifest-crate/1. "
          "Check source-export.json against an independently supplied SHA-256 and full source revision before use. "
          "Hashes alone check integrity; use trusted Git-store comparison to verify the claimed commit and Git modes. "
          "Neither mode authenticates authorship. Windows has no equivalent physical executable-bit check.\n\n"
          "Point an isolated consumer's explicit path dependency at crate/. The exporter does not change any canonical Git dependency or lockfile. "
          "A path dependency changes Cargo transport identity. Retain the prior manifest and lockfile when recording a consumer trial.\n\n"
          "The original Cargo manifest, build.rs, Cargo configuration, toolchain file and lockfile are unchanged. "
          "A dependency's Cargo configuration does not automatically set the consuming workspace's flags. Record the actual invocation and toolchain.\n\n"
          "Integration tests, evidence, Git history, native decoder, LLVM, Rust toolchains and runtime binaries are excluded. "
          "cargo test here is not the canonical language regression suite. Source transfer is not a successful full Git checkout, "
          "rebuild, DSP execution, ABI adoption, performance result or release qualification. No public distribution or license permission is granted.\n").encode("utf-8")


class Refusal(Exception):
    pass


def canonical(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("utf-8")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def digest_text(value, length, label):
    if not isinstance(value, str) or re.fullmatch("[0-9a-f]{" + str(length) + "}", value) is None:
        raise Refusal(label + " must be a full lowercase hexadecimal identity")
    return value


def safe_relative(name):
    if not isinstance(name, str) or not name or "\\" in name or name.startswith("/") or ":" in name or name.endswith("/"):
        raise Refusal("unsafe relative path: " + repr(name))
    for part in name.split("/"):
        if part in ("", ".", "..") or part.endswith((".", " ")) or re.search(r'[\x00-\x1f<>"|?*]', part):
            raise Refusal("unsafe path segment: " + repr(name))
        device_basename = part.partition(".")[0].rstrip(" ").upper()
        if re.fullmatch(r"CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|COM[1-9¹²³]|LPT[1-9¹²³]", device_basename):
            raise Refusal("reserved Windows path: " + repr(name))
    return name


def path_inventory(names):
    files = set()
    directories = set()
    spellings = {}
    for name in names:
        safe_relative(name)
        if name in files:
            raise Refusal("duplicate file path: " + name)
        files.add(name)
        parts = name.split("/")
        for index in range(1, len(parts) + 1):
            prefix = "/".join(parts[:index])
            previous = spellings.setdefault(prefix.casefold(), prefix)
            if previous != prefix:
                raise Refusal("case-aliased paths: " + previous + " / " + prefix)
            if index < len(parts):
                directories.add(prefix)
    collision = files & directories
    if collision:
        raise Refusal("file/directory path collision: " + sorted(collision)[0])
    return files, directories


def indirection(info):
    return stat.S_ISLNK(info.st_mode) or bool(getattr(info, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400))


def lexical_input(path):
    value = Path(path)
    for part in value.parts:
        if part != value.anchor:
            safe_relative(part)
    return value


def clean_existing_path(path, directory):
    absolute = Path(os.path.abspath(lexical_input(path)))
    for part in [*reversed(absolute.parents), absolute]:
        try:
            info = part.lstat()
        except FileNotFoundError as error:
            raise Refusal("required path is absent: " + str(part)) from error
        if indirection(info):
            raise Refusal("path indirection refused: " + str(part))
        if part != absolute and not stat.S_ISDIR(info.st_mode):
            raise Refusal("path ancestor is not a directory: " + str(part))
    if directory and not stat.S_ISDIR(info.st_mode):
        raise Refusal("required directory is not regular: " + str(absolute))
    if not directory and not stat.S_ISREG(info.st_mode):
        raise Refusal("required file is not regular: " + str(absolute))
    return absolute


def fresh_destination(path):
    absolute = Path(os.path.abspath(lexical_input(path)))
    safe_relative(absolute.name)
    parent = clean_existing_path(absolute.parent, True)
    for item in parent.iterdir():
        if item.name.casefold() == absolute.name.casefold():
            raise Refusal("destination or case alias already exists: " + str(item))
    return absolute


def selected_path(name, profile=PROFILE):
    lower = name.casefold()
    return (
        lower in {item.casefold() for item in ROOT_INPUTS | ASSET_INPUTS}
        or (lower.startswith("src/") and lower.endswith((".rs", ".aud")))
        or (lower.startswith("tools/") and lower.count("/") == 1 and lower.endswith(".rs"))
        or (profile == DECLARED_TARGETS_PROFILE and (
            lower == PROFILE_ASSET_PRODUCER
            or (lower.startswith("tools/audio_device/") and lower.endswith(".rs"))
        ))
    )


def profile_readme(profile):
    return README.replace(PROFILE.encode("ascii"), profile.encode("ascii"), 1)


def git(repository, args, data=None):
    environment = dict(os.environ)
    for key in list(environment):
        if key.startswith("GIT_"):
            del environment[key]
    environment.update({"GIT_NO_REPLACE_OBJECTS": "1", "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull, "GIT_TERMINAL_PROMPT": "0", "GIT_NO_LAZY_FETCH": "1"})
    location = ["--git-dir=" + str(repository)] if (repository / "HEAD").is_file() and (repository / "objects").is_dir() else ["-C", str(repository)]
    command = ["git", "--no-lazy-fetch", "-c", "safe.directory=" + repository.as_posix(), "-c", "core.fsmonitor=false", "-c", "core.hooksPath=" + os.devnull, *location, *args]
    result = subprocess.run(command, input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=environment)
    if result.returncode:
        raise Refusal("local Git object read failed (no fetch attempted): " + result.stderr.decode("utf-8", "replace").strip())
    return result.stdout


def blob_identity(data, algorithm):
    return hashlib.new(algorithm, b"blob " + str(len(data)).encode("ascii") + b"\0" + data).hexdigest()


def validate_closure(payload, profile=PROFILE):
    missing = (ROOT_INPUTS | ASSET_INPUTS | {"src/lib.rs", "src/main.rs"}) - payload.keys()
    if missing:
        raise Refusal("profile input missing: " + sorted(missing)[0])
    try:
        cargo = tomllib.loads(payload["Cargo.toml"].decode("utf-8"))
    except (ValueError, UnicodeError) as error:
        raise Refusal("invalid Cargo manifest") from error
    if cargo.get("package", {}).get("name") != "musicalqlang":
        raise Refusal("profile expects package musicalqlang")
    library_path = cargo.get("lib", {}).get("path", "src/lib.rs")
    if not isinstance(library_path, str) or safe_relative(library_path) not in payload:
        raise Refusal("declared Cargo library path missing from profile")
    build_path = cargo["package"].get("build", "build.rs")
    if isinstance(build_path, str) and safe_relative(build_path) not in payload:
        raise Refusal("declared Cargo build script missing from profile")
    target_kinds = (("bin", "binary"),)
    if profile == DECLARED_TARGETS_PROFILE:
        target_kinds += (("example", "example"), ("test", "test"), ("bench", "benchmark"))
    for group, label in target_kinds:
        for target in cargo.get(group, []):
            path = target.get("path")
            if not isinstance(path, str) or safe_relative(path) not in payload:
                raise Refusal(f"declared Cargo {label} path missing from profile: {path}")
    edges = []
    for name, data in payload.items():
        if not name.casefold().endswith(".rs"):
            continue
        try:
            text = data.decode("utf-8")
        except UnicodeError as error:
            raise Refusal("Rust source is not UTF-8: " + name) from error
        expressions = re.findall(r'\binclude(?:_str|_bytes)?\s*!\s*\(\s*([^)]*)\)', text)
        for expression in expressions:
            match = re.fullmatch(r'"([^"\\]+)"\s*,?\s*', expression)
            if not match:
                raise Refusal("unsupported nonliteral include in " + name)
            destination = posixpath.normpath(posixpath.join(str(PurePosixPath(name).parent), match.group(1)))
            safe_relative(destination)
            if destination not in payload:
                raise Refusal("compile-time include missing from profile: " + name + " -> " + destination)
            edges.append({"source": name, "target": destination})
        for expression in re.findall(r'#\s*\[\s*path\s*=\s*([^\]]*)\]', text):
            match = re.fullmatch(r'"([^"\\]+)"\s*', expression)
            if not match:
                raise Refusal("unsupported nonliteral Rust path attribute in " + name)
            relative = match.group(1)
            destination = posixpath.normpath(posixpath.join(str(PurePosixPath(name).parent), relative))
            safe_relative(destination)
            if destination not in payload:
                raise Refusal("explicit Rust module missing from profile: " + name + " -> " + destination)
    return sorted(edges, key=lambda row: (row["source"], row["target"]))


def content_identity(rows, profile=PROFILE):
    core = {"schema": CONTENT_SCHEMA, "profile": profile, "files": [{key: row[key] for key in ("path", "mode", "bytes", "sha256")} for row in rows]}
    return sha256(canonical(core))


def plan_export(repository, revision, profile=PROFILE):
    if profile not in PROFILES:
        raise Refusal("unsupported source export profile")
    repository = clean_existing_path(repository, True)
    algorithm = git(repository, ["rev-parse", "--show-object-format"]).decode("ascii").strip()
    if algorithm not in ("sha1", "sha256"):
        raise Refusal("unsupported Git object format")
    oid_length = hashlib.new(algorithm).digest_size * 2
    digest_text(revision, oid_length, "source revision")
    actual = git(repository, ["rev-parse", "--verify", revision + "^{commit}"]).decode("ascii").strip()
    if actual != revision:
        raise Refusal("source identity is not the exact commit")
    tree = git(repository, ["rev-parse", revision + "^{tree}"]).decode("ascii").strip()
    raw = git(repository, ["ls-tree", "-r", "-z", "--full-tree", revision])
    selected = {}
    for record in raw.split(b"\0"):
        if not record:
            continue
        meta, path_bytes = record.split(b"\t", 1)
        try:
            name = path_bytes.decode("utf-8", "strict")
        except UnicodeError as error:
            raise Refusal("Git tree contains a non-UTF-8 path") from error
        if not selected_path(name, profile):
            continue
        safe_relative(name)
        mode, kind, oid = meta.decode("ascii").split()
        if mode not in ("100644", "100755") or kind != "blob":
            raise Refusal("profile input is a link or unsupported Git entry: " + name)
        if name in selected:
            raise Refusal("duplicate Git path: " + name)
        selected[name] = {"mode": mode, "git_blob_oid": digest_text(oid, oid_length, "Git blob")}
    path_inventory(selected)
    ordered = sorted(selected)
    request = "".join(selected[name]["git_blob_oid"] + "\n" for name in ordered).encode("ascii")
    stream = git(repository, ["cat-file", "--batch"], request)
    cursor = 0
    payload = {}
    rows = []
    for name in ordered:
        try:
            end = stream.index(b"\n", cursor)
            oid, kind, size_text = stream[cursor:end].decode("ascii").split()
            size = int(size_text)
        except (ValueError, UnicodeError) as error:
            raise Refusal("missing or malformed committed blob: " + name) from error
        data = stream[end + 1:end + 1 + size]
        if size < 0 or len(data) != size or stream[end + 1 + size:end + 2 + size] != b"\n" or kind != "blob" or oid != selected[name]["git_blob_oid"]:
            raise Refusal("Git blob framing mismatch: " + name)
        if blob_identity(data, algorithm) != oid:
            raise Refusal("Git blob identity mismatch: " + name)
        cursor = end + 2 + size
        payload[name] = data
        rows.append({"path": name, "mode": selected[name]["mode"], "git_blob_oid": oid, "bytes": size, "sha256": sha256(data)})
    if cursor != len(stream):
        raise Refusal("unexpected trailing Git blob data")
    edges = validate_closure(payload, profile)
    manifest = {"schema": SCHEMA, "profile": profile, "origin": {"commit": revision, "tree_oid": tree, "object_format": algorithm}, "source_content_id": content_identity(rows, profile), "files": rows, "literal_include_edges": edges, "readme_sha256": sha256(profile_readme(profile)), "claims": CLAIMS}
    return manifest, payload


def new_bytes(path, data):
    clean_existing_path(path.parent, True)
    with path.open("xb") as output:
        output.write(data)
        output.flush()
        os.fsync(output.fileno())


def read_regular(path):
    clean_existing_path(path, False)
    return path.read_bytes()


def load_manifest(data, expected_hash, expected_revision):
    digest_text(expected_hash, 64, "expected manifest SHA-256")
    if sha256(data) != expected_hash:
        raise Refusal("manifest SHA-256 differs from independently supplied expectation")
    try:
        manifest = json.loads(data)
    except (ValueError, UnicodeError) as error:
        raise Refusal("invalid manifest JSON") from error
    if canonical(manifest) != data:
        raise Refusal("manifest is not canonical JSON")
    if not isinstance(manifest, dict) or set(manifest) != {"schema", "profile", "origin", "source_content_id", "files", "literal_include_edges", "readme_sha256", "claims"} or manifest["schema"] != SCHEMA or manifest["profile"] not in PROFILES or manifest["claims"] != CLAIMS:
        raise Refusal("unsupported source export schema, profile or claims")
    profile = manifest["profile"]
    origin = manifest["origin"]
    if not isinstance(origin, dict) or set(origin) != {"commit", "tree_oid", "object_format"} or origin["object_format"] not in ("sha1", "sha256"):
        raise Refusal("invalid source origin")
    length = hashlib.new(origin["object_format"]).digest_size * 2
    digest_text(origin["commit"], length, "manifest source revision")
    digest_text(origin["tree_oid"], length, "manifest source tree")
    digest_text(expected_revision, length, "expected source revision")
    if origin["commit"] != expected_revision:
        raise Refusal("source revision differs from independently supplied expectation")
    rows = manifest["files"]
    if not isinstance(rows, list) or not rows:
        raise Refusal("manifest has no file rows")
    for row in rows:
        if not isinstance(row, dict) or set(row) != {"path", "mode", "git_blob_oid", "bytes", "sha256"}:
            raise Refusal("invalid file row")
        safe_relative(row["path"])
        if not selected_path(row["path"], profile) or row["mode"] not in ("100644", "100755") or type(row["bytes"]) is not int or row["bytes"] < 0:
            raise Refusal("invalid profile file row: " + row["path"])
        digest_text(row["git_blob_oid"], length, "manifest Git blob")
        digest_text(row["sha256"], 64, "manifest file SHA-256")
    if [row["path"] for row in rows] != sorted(row["path"] for row in rows):
        raise Refusal("manifest rows are not sorted")
    path_inventory(row["path"] for row in rows)
    if manifest["source_content_id"] != content_identity(rows, profile) or manifest["readme_sha256"] != sha256(profile_readme(profile)):
        raise Refusal("content or README identity mismatch")
    return manifest


def tree_inventory(root):
    files = set()
    directories = set()
    def visit(directory, prefix):
        with os.scandir(directory) as entries:
            for item in entries:
                name = prefix + item.name
                safe_relative(name)
                info = item.stat(follow_symlinks=False)
                if indirection(info):
                    raise Refusal("export contains path indirection: " + name)
                if stat.S_ISDIR(info.st_mode):
                    directories.add(name)
                    visit(Path(item.path), name + "/")
                elif stat.S_ISREG(info.st_mode):
                    files.add(name)
                else:
                    raise Refusal("export contains unsupported entry: " + name)
    visit(root, "")
    path_inventory(files)
    return files, directories


def verify_export(destination, expected_hash, expected_revision, repository=None):
    destination = clean_existing_path(destination, True)
    manifest = load_manifest(read_regular(destination / "source-export.json"), expected_hash, expected_revision)
    expected_files, expected_directories = path_inventory(["crate/" + row["path"] for row in manifest["files"]] + ["source-export.json", "EXPORT_README.md"])
    actual_files, actual_directories = tree_inventory(destination)
    if actual_files != expected_files or actual_directories != expected_directories:
        raise Refusal("export file/directory inventory differs: " + repr({"missing": sorted(expected_files - actual_files), "extra": sorted(actual_files - expected_files), "missing_directories": sorted(expected_directories - actual_directories), "extra_directories": sorted(actual_directories - expected_directories)}))
    if read_regular(destination / "EXPORT_README.md") != profile_readme(manifest["profile"]):
        raise Refusal("export README differs")
    payload = {}
    algorithm = manifest["origin"]["object_format"]
    for row in manifest["files"]:
        path = destination / "crate" / PurePosixPath(row["path"])
        data = read_regular(path)
        if len(data) != row["bytes"] or sha256(data) != row["sha256"] or blob_identity(data, algorithm) != row["git_blob_oid"]:
            raise Refusal("exported blob differs: " + row["path"])
        if os.name != "nt" and bool(path.stat().st_mode & 0o111) != (row["mode"] == "100755"):
            raise Refusal("exported executable mode differs: " + row["path"])
        payload[row["path"]] = data
    if validate_closure(payload, manifest["profile"]) != manifest["literal_include_edges"]:
        raise Refusal("compile-time include closure differs")
    if repository is not None:
        git_manifest, git_payload = plan_export(repository, expected_revision, manifest["profile"])
        if canonical(git_manifest) != canonical(manifest) or git_payload != payload:
            raise Refusal("export does not match the selected Git commit projection")
    return {"schema": "musicalqlang.private-frontend-export-verification/1", "status": "VERIFIED_SOURCE_PROJECTION_ONLY", "claimed_commit": expected_revision, "manifest_sha256": expected_hash, "source_content_id": manifest["source_content_id"], "files_verified": len(manifest["files"]), "bytes_verified": sum(row["bytes"] for row in manifest["files"]), "git_store_correspondence_checked": repository is not None, "git_modes_bound_to_supplied_manifest": True, "physical_executable_bits_checked": os.name != "nt", "authorship_authenticated": False, "runtime_or_build_verified": False}


def export_source(repository, revision, destination, profile=PROFILE):
    destination = fresh_destination(destination)
    manifest, payload = plan_export(repository, revision, profile)
    destination = fresh_destination(destination)
    created = False
    try:
        destination.mkdir()
        created = True
        (destination / "crate").mkdir()
        for row in manifest["files"]:
            path = destination / "crate" / PurePosixPath(row["path"])
            path.parent.mkdir(parents=True, exist_ok=True)
            new_bytes(path, payload[row["path"]])
            if os.name != "nt":
                path.chmod(0o755 if row["mode"] == "100755" else 0o644)
        manifest_bytes = canonical(manifest)
        new_bytes(destination / "source-export.json", manifest_bytes)
        new_bytes(destination / "EXPORT_README.md", profile_readme(profile))
        return verify_export(destination, sha256(manifest_bytes), revision, repository)
    except BaseException as error:
        if created:
            try:
                new_bytes(destination / "EXPORT_FAILURE.json", canonical({"status": "FAILED_PARTIAL_OUTPUT_PRESERVED", "error": str(error), "source_revision": revision}))
            except BaseException:
                pass
        raise


def main():
    parser = argparse.ArgumentParser(description="Export a private exact-Git MusicalQLang source projection without checkout or fetch.")
    parser.add_argument("--repository", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--destination", required=True)
    parser.add_argument("--profile", choices=PROFILES, default=PROFILE)
    args = parser.parse_args()
    try:
        result = export_source(args.repository, args.revision, args.destination, args.profile)
    except (Refusal, OSError, ValueError, KeyError, TypeError) as error:
        print(json.dumps({"status": "REFUSED", "error": str(error)}), file=sys.stderr)
        return 1
    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
