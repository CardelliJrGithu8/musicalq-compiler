import argparse
import ast
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct
import sys
import tomllib

MAX_INPUT_BYTES = 256 * 1024
MAX_TOOL_BYTES = 1024**3
MAX_REPORT_BYTES = 1024**2
PROJECT_PATHS = ('Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'scripts/env.ps1',
    'scripts/provision_frontend.py', 'src/artifact.rs', 'src/host.rs')
CI_PATHS = ('.gitlab-ci.yml', 'azure-pipelines.yml', 'Jenkinsfile', '.circleci/config.yml', '.buildkite/pipeline.yml')


def need(value, reason):
    if not value:
        raise ValueError('Toolchain inventory refused: ' + reason)


def local_path(path):
    path = Path(path)
    value = str(path)
    need(not value.startswith(('\\\\', '//')) and '..' not in path.parts, 'local path without network/device prefix or parent traversal')
    return path.absolute()


def plain(path, directory=False):
    try:
        path = local_path(path)
    except (ValueError, OSError):
        return 'not_plain', None, 'unsupported_path'
    try:
        chain = list(reversed((path, *path.parents)))
        for index, item in enumerate(chain):
            info = item.lstat()
            if stat.S_ISLNK(info.st_mode) or getattr(info, 'st_file_attributes', 0) & 0x400:
                return 'not_plain', None, 'reparse_or_symlink'
            wanted_directory = index != len(chain) - 1 or directory
            if not (stat.S_ISDIR(info.st_mode) if wanted_directory else stat.S_ISREG(info.st_mode)):
                return 'not_plain', None, 'unexpected_file_type'
        return 'present', info, None
    except FileNotFoundError:
        return 'missing', None, 'not_found'
    except OSError as error:
        return 'unreadable', None, type(error).__name__


def file_data(path, limit=MAX_INPUT_BYTES, keep=False):
    path = local_path(path)
    status, info, error = plain(path)
    row = {'path': str(path), 'status': status, 'bytes': None, 'sha256': None, 'error': error}
    if status != 'present':
        return row, None
    row['bytes'] = info.st_size
    if info.st_size > limit:
        row.update(status='unreadable', error='exceeds_byte_limit')
        return row, None
    digest, chunks, observed = hashlib.sha256(), [], 0
    try:
        with path.open('rb') as source:
            opened = os.fstat(source.fileno())
            need((opened.st_dev, opened.st_ino, opened.st_size, opened.st_mtime_ns) ==
                 (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns), 'file identity changed before read')
            while True:
                block = source.read(min(65536, limit - observed + 1))
                if not block:
                    break
                observed += len(block)
                need(observed <= limit, 'actual streamed byte limit')
                digest.update(block)
                if keep:
                    chunks.append(block)
            after = os.fstat(source.fileno())
        final_status, final, _ = plain(path)
        need(final_status == 'present' and final is not None and observed == info.st_size == after.st_size == final.st_size and
             (after.st_dev, after.st_ino, after.st_mtime_ns) == (info.st_dev, info.st_ino, info.st_mtime_ns) and
             (final.st_dev, final.st_ino, final.st_mtime_ns) == (info.st_dev, info.st_ino, info.st_mtime_ns),
             'file extent or identity changed during read')
    except (OSError, ValueError) as failure:
        row.update(status='unreadable', error=type(failure).__name__ if isinstance(failure, OSError) else 'changed_or_exceeded_bound')
        return row, None
    row['sha256'] = digest.hexdigest()
    return row, b''.join(chunks) if keep else None


def unique_pairs(rows):
    value = {}
    for key, child in rows:
        need(key not in value, 'duplicate JSON key')
        value[key] = child
    return value


def strict_json(raw):
    def nonfinite(value):
        raise ValueError('Nonfinite JSON token: ' + value)
    return json.loads(raw.decode('utf-8'), object_pairs_hook=unique_pairs, parse_constant=nonfinite)


def toml_data(raw):
    if raw is None:
        return None, 'not_readable'
    try:
        value = tomllib.loads(raw.decode('utf-8'))
        return value, None
    except (ValueError, UnicodeError) as error:
        return None, type(error).__name__


def literal_pin(raw):
    if raw is None:
        return None, 'not_readable'
    try:
        tree = ast.parse(raw)
    except (ValueError, SyntaxError, UnicodeError, RecursionError) as error:
        return None, type(error).__name__
    candidates = []
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(isinstance(target, ast.Name) and target.id == 'PIN' for target in node.targets):
            candidates.append(node.value.value if isinstance(node.value, ast.Constant) else None)
    if len(candidates) == 1 and type(candidates[0]) is str and re.fullmatch('[0-9a-f]{40}', candidates[0]):
        return candidates[0], None
    return None, 'not_one_literal_revision'


def relative_export_path(value):
    """Lexical declaration check only; no package resolution or source admission."""
    if type(value) is not str or not 0 < len(value) <= 1024:
        return None
    parts = value.split('/')
    if any(character in value for character in '\\:<>"|?*') or any(ord(character) < 32 for character in value):
        return None
    if any(part in ('', '.', '..') or part.rstrip(' .') != part for part in parts):
        return None
    return value


def private_export_observation(root, cargo, dependency, lock_packages):
    if type(dependency) is not dict or 'path' not in dependency:
        return None
    package = cargo.get('package') if type(cargo) is dict else None
    metadata = package.get('metadata') if type(package) is dict else None
    metadata = metadata.get('musicalqlang') if type(metadata) is dict else None
    metadata = metadata if type(metadata) is dict else {}
    path = relative_export_path(dependency['path'])
    export = relative_export_path(metadata.get('export-path'))
    revision = metadata.get('revision')
    revision = revision if type(revision) is str and re.fullmatch('[0-9a-f]{40}', revision) else None
    manifest = metadata.get('export-manifest-sha256')
    manifest = manifest if type(manifest) is str and re.fullmatch('[0-9a-f]{64}', manifest) else None
    content_id = metadata.get('source-content-id')
    content_id = content_id if type(content_id) is str and re.fullmatch('[0-9a-f]{64}', content_id) else None
    consistent = path is not None and export is not None and path == export + '/crate' and all((revision, manifest, content_id))
    consistent = bool(consistent and not any(key in dependency for key in ('git', 'rev', 'branch', 'tag', 'registry')))
    observed, raw = file_data(root / path / 'Cargo.toml', keep=True) if path is not None else (None, None)
    frontend, error = toml_data(raw)
    frontend = frontend.get('package') if type(frontend) is dict else None
    name = frontend.get('name') if type(frontend) is dict else None
    version = frontend.get('version') if type(frontend) is dict else None
    name = name if type(name) is str else None
    version = version if type(version) is str else None
    lock_matches = None
    if type(lock_packages) is list and name is not None and version is not None:
        lock_matches = name == 'musicalqlang' and len(lock_packages) == 1 and lock_packages[0].get('version') == version and 'source' not in lock_packages[0]
    return {'declared_dependency_path': dependency['path'] if type(dependency['path']) is str else None, 'canonical_relative_dependency_path': path,
        'export_path': export, 'revision': revision, 'export_manifest_sha256': manifest, 'source_content_id': content_id,
        'declaration_matches': consistent, 'package_manifest': observed, 'package_manifest_parse_error': error,
        'package_name': name, 'package_version': version, 'local_lock_package_matches': lock_matches,
        'lock_observation_scope': 'single musicalqlang name/version entry without source; not revision or content proof',
        'package_source_integrity': 'not_checked', 'cargo_dependency_resolution': 'not_checked',
        'qualified_verifier_executed': False}


def ci_inventory(root):
    rows = [file_data(root / name)[0] for name in CI_PATHS]
    folder = root / '.github/workflows'
    status, _, error = plain(folder, True)
    workflows, scanned = [], 0
    if status == 'present':
        try:
            with os.scandir(folder) as entries:
                for entry in entries:
                    scanned += 1
                    need(scanned <= 64, 'workflow directory exceeds64 flat entries')
                    if Path(entry.name).suffix.lower() in ('.yml', '.yaml'):
                        workflows.append(file_data(folder / entry.name)[0])
        except OSError as failure:
            status, error = 'unreadable', type(failure).__name__
    workflows.sort(key=lambda row: row['path'].casefold())
    all_rows = rows + workflows
    observed_present = any(row['status'] == 'present' for row in all_rows)
    uncertain = status not in ('present', 'missing') or any(row['status'] not in ('present', 'missing') for row in all_rows)
    return {'fixed_paths': rows, 'workflow_directory': {'path': str(folder), 'status': status, 'error': error,
        'entries_observed': scanned, 'flat_entry_limit': 64}, 'workflows': workflows,
        'repository_configuration_present': True if observed_present else None if uncertain else False,
        'configuration_validity': 'not_checked', 'service_access': 'not_checked', 'execution': 'not_checked',
        'presence_establishes_service_or_job_success': False}


def sdk_inventory(frozen):
    environment = frozen.get('environment')
    if type(environment) is not dict or 'LIB' not in environment:
        return {'source': 'reference.environment.LIB', 'status': 'not_declared', 'LIB_directories': [], 'functionality': 'not_checked'}
    value = environment['LIB']
    need(type(value) is str and len(value) <= 16384, 'bounded frozen LIB declaration')
    names = [name for name in value.split(';') if name]
    need(len(names) <= 16, 'at most16 explicit frozen library directories')
    rows, seen = [], set()
    for name in names:
        need(Path(name).is_absolute(), 'absolute declared LIB directory before normalization')
        path = local_path(name)
        need(path.is_absolute() and str(path).casefold() not in seen, 'unique local explicit LIB directory')
        seen.add(str(path).casefold())
        status, _, error = plain(path, True)
        label = str(path).casefold()
        kind = 'msvc' if 'microsoft visual studio' in label else 'windows_sdk' if 'windows kits' in label else 'other_declared_library_directory'
        rows.append({'path': str(path), 'status': status, 'error': error, 'kind': kind})
    return {'source': 'reference.environment.LIB', 'status': 'declared', 'LIB_directories': rows,
        'library_contents_or_link_compatibility': 'not_checked', 'functionality': 'not_checked', 'automatic_readiness': False}


def collect(root, source_freeze, expected_freeze_sha256):
    root, source_freeze = local_path(root), local_path(source_freeze)
    need(plain(root, True)[0] == 'present', 'ordinary existing repository root')
    need(type(expected_freeze_sha256) is str and re.fullmatch('[0-9a-f]{64}', expected_freeze_sha256), 'explicit SHA256 reference identity')
    reference, raw = file_data(source_freeze, keep=True)
    need(reference['status'] == 'present' and reference['sha256'] == expected_freeze_sha256, 'exact bounded reference before JSON consumption')
    frozen = strict_json(raw)
    need(type(frozen) is dict and type(frozen.get('tools')) is dict and 1 <= len(frozen['tools']) <= 16,
         'explicit bounded source-reference tool map')
    tools, seen = [], set()
    for name, expected in sorted(frozen['tools'].items()):
        need(type(name) is str and Path(name).is_absolute() and name.casefold() not in seen and
             type(expected) is str and re.fullmatch('[0-9a-f]{64}', expected), 'unique absolute tool path and SHA256')
        seen.add(name.casefold())
        try:
            observed, _ = file_data(name, MAX_TOOL_BYTES)
        except ValueError:
            observed = {'status': 'not_plain', 'sha256': None, 'bytes': None, 'error': 'unsupported_local_path'}
        status = observed['status']
        if status == 'present':
            status = 'identity_matches_reference' if observed['sha256'] == expected else 'identity_mismatch'
        tools.append({'path': name, 'expected_sha256': expected, 'actual_sha256': observed['sha256'],
            'bytes': observed['bytes'], 'status': status, 'error': observed['error'], 'functionality': 'not_checked'})
    files, content = {}, {}
    for name in PROJECT_PATHS:
        files[name], content[name] = file_data(root / name, keep=True)
    cargo, cargo_error = toml_data(content['Cargo.toml'])
    lock, lock_error = toml_data(content['Cargo.lock'])
    toolchain, toolchain_error = toml_data(content['rust-toolchain.toml'])
    dependency = cargo.get('dependencies', {}).get('musicalqlang') if type(cargo) is dict and type(cargo.get('dependencies', {})) is dict else None
    revision = dependency.get('rev') if type(dependency) is dict else None
    revision = revision if type(revision) is str and re.fullmatch('[0-9a-f]{40}', revision) else None
    packages = lock.get('package') if type(lock) is dict else None
    matches = [row for row in packages if type(row) is dict and row.get('name') == 'musicalqlang'] if type(packages) is list else []
    source = matches[0].get('source') if len(matches) == 1 else None
    locked = source.rsplit('#', 1)[-1] if type(source) is str else None
    locked = locked if type(locked) is str and re.fullmatch('[0-9a-f]{40}', locked) else None
    git = dependency.get('git') if type(dependency) is dict else None
    expected_source = 'git+' + git + '?rev=' + revision + '#' + revision if type(git) is str and revision is not None else None
    private_export = private_export_observation(root, cargo, dependency, matches if type(packages) is list else None)
    if private_export is not None:
        revision, locked = private_export['revision'], None
    pin, pin_error = literal_pin(content['scripts/provision_frontend.py'])
    declaration = toolchain.get('toolchain', {}) if type(toolchain) is dict else {}
    need(type(declaration) is dict, 'toolchain declaration table')
    targets = declaration.get('targets', [])
    need(type(targets) is list and len(targets) <= 16 and all(type(x) is str and len(x) <= 128 for x in targets), 'bounded declared target list')
    artifact = content['src/artifact.rs']
    native_tools = artifact is not None and all(token in artifact for token in (
        b'for name in ["clang", "lld-link"]', b'Backend::Native | Backend::NativeAllocated', b'run("llvm-objdump"', b'run("llvm-readobj"'))
    no_imports = artifact is not None and b'if headers.contains("Import {")' in artifact
    source_kind = 'local_file_git' if type(dependency) is dict and type(dependency.get('git')) is str and dependency['git'].startswith('file:') else 'other_or_undeclared'
    if private_export is not None:
        source_kind = 'private_relative_export' if private_export['declaration_matches'] else 'other_or_undeclared'
    return {'schema': 'musicalq.toolchain-inventory.v1', 'commands_executed': 0,
        'commands_executed_scope': 'child commands launched by this collector; the caller Python invocation is separate',
        'execution_admission': False, 'root': str(root),
        'reference': {'path': str(source_freeze), 'expected_sha256': expected_freeze_sha256, 'actual_sha256': reference['sha256'],
            'status': 'identity_matches_reference', 'scope': 'supplied source/tool reference identity, not independent qualification'},
        'tools': tools,
        'project': {'files': files, 'frontend_revision': revision, 'lock_frontend_revision': locked,
            'frontend_lock_matches': revision == locked and source == expected_source if private_export is None and expected_source is not None and locked is not None else None,
            'lock_source_comparison': 'path lock has no frontend revision or content proof' if private_export is not None else 'exact dependency Git URL, rev query and revision fragment',
            'private_relative_export': private_export,
            'dependency_source_kind': source_kind, 'provision_frontend_pin': pin,
            'provision_pin_matches_current': pin == revision if pin is not None and revision is not None else None,
            'provisioning_helper_executed': False, 'env_script_executed': False,
            'parse_errors': {'Cargo.toml': cargo_error, 'Cargo.lock': lock_error, 'rust-toolchain.toml': toolchain_error,
                'scripts/provision_frontend.py': pin_error}, 'rust_channel': declaration.get('channel'),
            'declared_targets': targets, 'portable_source_or_tool_provisioning': 'not_checked'},
        'ci': ci_inventory(root), 'sdk': sdk_inventory(frozen),
        'host': {'python_platform': sys.platform, 'python_os': os.name, 'collector_pointer_bits': struct.calcsize('P') * 8,
            'native_architecture': 'not_checked', 'cpu_model_or_features': 'not_checked', 'usable_CPU_OS_features': 'not_checked'},
        'target': {'first_declared_supported_target': 'x86_64-pc-windows-msvc' if 'x86_64-pc-windows-msvc' in targets else None, 'declared_targets': targets,
            'other_targets': 'unsupported_or_unverified', 'built_and_run_or_cross_compiled': 'not_checked'},
        'layers': [{'name': 'compiler_build', 'components': ['rustc', 'cargo', 'MSVC linker', 'Windows SDK', 'pinned frontend source/cache'], 'functionality': 'not_checked'},
            {'name': 'emitted_artifact_construction', 'components': ['clang', 'lld-link', 'llvm-objdump', 'llvm-readobj'], 'functionality': 'not_checked'},
            {'name': 'generated_runtime', 'components': ['Windows loader/kernel32', 'supported target ABI and CPU/OS baseline'], 'functionality': 'not_checked'}],
        'source_hooks': {'files': {name: files[name] for name in ('src/artifact.rs', 'src/host.rs')},
            'native_build_still_uses_four_LLVM_tools': True if native_tools else None,
            'observation_scope': 'bounded current-source literal anchors only; not semantic parsing or execution qualification',
            'generated_DLL_no_imports': 'builder requirement, not an inspected image' if no_imports else 'not_checked',
            'runtime_toolchain_dependency_inferred': False},
        'sanitizers': {'status': 'not_probed', 'feature_support': 'not_checked', 'runtime_presence': 'not_checked', 'instrumentation_coverage': 'not_checked'},
        'not_checked': ['tool functionality/version or feature probes', 'SDK link compatibility', 'host CPU/OS feature support',
            'CI service access or jobs', 'fresh-machine installation/build', 'sanitizer features/runtime coverage', 'generated machine/image/runtime qualification'],
        'limits': {'input_file_bytes': MAX_INPUT_BYTES, 'streamed_tool_bytes_each': MAX_TOOL_BYTES,
            'tool_count': 16, 'flat_workflow_entries': 64, 'frozen_LIB_directories': 16, 'report_bytes': MAX_REPORT_BYTES},
        'limitations': ['Presence/hash equality means only reference byte identity, not executable format or usability.',
            'Absent repository CI configuration does not establish hosted-service unavailability.',
            'Existing local paths or retained evidence do not qualify a fresh machine or a new target.']}


def write_report(path, report):
    path = local_path(path)
    need(plain(path.parent, True)[0] == 'present', 'ordinary existing output parent')
    raw = (json.dumps(report, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
    need(len(raw) <= MAX_REPORT_BYTES, 'report exceeds1MiB before exclusive creation')
    with path.open('xb') as output:
        output.write(raw)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--root', type=Path, default=Path(__file__).absolute().parent.parent)
    parser.add_argument('--source-freeze', type=Path, required=True)
    parser.add_argument('--source-freeze-sha256', required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    write_report(args.out, collect(args.root, args.source_freeze, args.source_freeze_sha256))


if __name__ == '__main__':
    main()
