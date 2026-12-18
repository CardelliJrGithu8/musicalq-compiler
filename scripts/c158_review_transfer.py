"""Focused C158/C012 eight-event correspondence; offline files only, no tool or DLL calls."""
import argparse
import hashlib
import json
from pathlib import Path
import stat
import struct
import sys
import traceback
import types

ROOT = Path(__file__).resolve().parents[1]
R = ROOT / 'artifacts/development-C158/review-01'
CURRENT = ROOT / 'artifacts/v158-native01'
OLD = ROOT / 'artifacts/development-C012/attempt-01/regression/public-events/effect/native-O3'
PIN = 'a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8'
SOURCE_SHA = 'a95c284968d50b55f907db2effdda24e6bdcc9e798a4e7465e4e6a54b5bb1e93'
IMAGE_SHA = 'b732ab7c72607989366db99319af2d30822135623229619dae6d380b30d89e94'
RECEIPT_SHA = '1717cbeaedf3908d0f61d6d36564026127f62e1713f6ad1e1ee6883c644efd7b'
REUSE_SHA = 'f417ba8b24a58b9676ec9d492ff41ceecbc7271e2eb18e50c91a06201b6bb225'
ROLES = {
    'public-native.bin': (3275, 'de1335f438dc375535e58c2c08a01c3ad8b6066fd6132e2e8b3ac21e9849655a'),
    'public-native.obj': (3926, 'a6d657941c8f359856b6385746e1fc8948df3b1161e03706ce953424a2b82897'),
    'public-native.dll': (5632, IMAGE_SHA),
    'public-native.descriptor.bin': (204, 'fd7dcc91d0be2df69e9ca994e2ac04acac49127fe48ce64453b6e9ad32b8a90d'),
    'public-native.plan': (347, 'e7fa326384461b83a74214d163659c0af2e7539c8a041b7ea6c29ef9e5705fdb'),
    'public-native.program.txt': (1014, '83beed574ff93544dfd778c1183df571de2eb11776b51f326833255c6d9ea910'),
    'public-native.s': (18215, 'afb28ac36534d49a0b3e59927520b38c54b96d2ca8b463c0b279427a2e5e49ea'),
    'public-native.lib': (2834, '228c31c65542c3f98a4a201d2b7bc11c6237711fefdcde644a537d0e27b3fdde'),
}
MODULES = {
    'scripts/cooperation_artifacts.py': 'fc59d5e47735e830e50cba3f2fcbc7c0167ae8a65d07fedbdde6779b7ed73a9d',
    'docs/development/C012/evidence/root_pe_audit.py': '38e303d69250fc204d24304deb247ecc2357b13913afdcd321e3ec3a2b5420b0',
}
HISTORY = {
    'docs/development/C012/evidence/validation.json': 'bd7ce31b5664588973834561ddcbc494cd091f8d339049ed1a60a74cc02c5ad1',
    'docs/development/C012/evidence/root-pe-check.json': '19ebd52182f499e052d6b0fd67ad6f9a5874aaa430144c311034d4f320b0b177',
    'docs/development/C012/INDEPENDENT_REVIEW.md': '3ff1233188c5e157ecb34ea20e1b3f30ab2d226b1fcb4d45b8b318c5a9c068ee',
}
ORIGINS = {
    'CLI_PROVENANCE_BEFORE_01.json': '51623bba1ddc84367b849c8697853ecb9ebc12225824a5ca504c97a12b839bd0',
    'FRONTEND_BEFORE_CONSTRUCTION_01.json': '994f1f2aca9dc683d331919b2655226036bdf4b59495687bc592d963e03b1ed4',
    'FRONTEND_AFTER_CONSTRUCTION_01.json': '4df9e856f2fc0f700c6cccdb34790da0955169bd74f142b35b269b060ed0e1b1',
}
STARTS = {'aud_query': 0, 'aud_prepare': 201, 'aud_reset': 390, 'aud_release': 567,
          'aud_set_param': 744, 'aud_process': 943, 'aud_query_events': 1797, 'aud_process_events': 1928}


def need(ok, label):
    if not ok:
        raise ValueError(label)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def encode(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()


def read(path, cap=2097152, expected=None):
    path = Path(path)
    need(path.is_absolute(), 'absolute input')
    for parent in [*reversed(path.parents), path]:
        info = parent.lstat()
        need(not stat.S_ISLNK(info.st_mode) and not getattr(info, 'st_file_attributes', 0) & 0x400,
             'input indirection')
        need(stat.S_ISREG(info.st_mode) if parent == path else stat.S_ISDIR(info.st_mode), 'input kind')
    before = path.stat()
    need(before.st_nlink == 1 and 0 <= before.st_size <= cap, 'bounded single-link input')
    with path.open('rb') as stream:
        raw = stream.read(cap + 1)
    after = path.stat()
    need((before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns) ==
         (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns)
         and len(raw) == before.st_size, 'stable bounded read')
    need(expected is None or sha(raw) == expected, 'frozen input SHA ' + str(path))
    return raw


def write(path, raw):
    with path.open('xb') as stream:
        stream.write(raw)


def module(relative):
    path = ROOT / relative
    raw = read(path, 131072, MODULES[relative])
    value = types.ModuleType('c158_checked_' + path.stem)
    value.__file__ = str(path)
    exec(compile(raw, str(path), 'exec'), value.__dict__)
    return value


class Evidence:
    def __init__(self, root):
        self.root, self.count = root, 0

    def save(self, label, value):
        self.count += 1
        write(self.root / ('%03d-%s.json' % (self.count, label)), encode(value))


def inspect(root, receipt_raw, previous, parsers, evidence):
    parser, raw_audit = parsers
    raw = {name: read(root / name, 131072) for name in ROLES}
    metadata_raw = read(root / 'public-native.metadata.json', 4096)
    metadata = json.loads(metadata_raw)
    source = read(root / 'public-native.source.aud', 4096)
    evidence.save('inputs', {'root': str(root), 'roles': {name: {'bytes': len(data), 'sha256': sha(data)}
        for name, data in raw.items()}, 'metadata': metadata, 'source_sha256': sha(source),
        'receipt_sha256': sha(receipt_raw)})
    need(metadata['language_revision'] == PIN and metadata['abi'] == 'aud-v1-eight-exports'
         and metadata['backend'] == 'native' and metadata['event_extension'] is True
         and metadata['fallback'] is False and metadata['public_state_bytes'] == 24
         and metadata['layout_fingerprint'] == 6623332, 'current source/pin/layout profile')
    descriptor = raw['public-native.descriptor.bin']
    need(len(descriptor) == 204, 'descriptor finite extent')
    words = list(struct.unpack('<51I', descriptor))
    evidence.save('descriptor', {'words': words, 'fingerprint': metadata['layout_fingerprint']})
    need(words[48] == 0x3f000000 and words[47] == 0x80000000, 'descriptor-default-binding')
    need(words[:16] == [0x3143514d, 204, 1, 0, 11, 1, 1, 4096, 1024, 0x9fc0, 1, 1, 1, 140, 0, 0]
         and words[16:23] == [1, 1, 8, 1, 1, 1, 4] and words[-2:] == [0, 7], 'descriptor semantic profile')

    obj = parser.coff(root / 'public-native.obj')
    sections = obj['sections']
    evidence.save('object', {'timestamp': obj['timestamp'], 'sections': [
        {'name': s['name'], 'bytes': len(s['contents']), 'sha256': sha(s['contents']), 'flags': s['flags'],
         'relocations': s['relocations']} for s in sections], 'symbols': obj['symbols']})
    need(obj['timestamp'] == 0 and [s['name'] for s in sections] == ['.text', '.pdata', '.xdata'], 'COFF profile')
    text, pdata, xdata = sections
    code, image = raw['public-native.bin'], raw['public-native.dll']
    need(text['contents'] == code and len(code) == 3275 and not text['relocations']
         and not xdata['relocations'] and text['flags'] == 0x60500020, 'COFF-text-code-join')
    external = [s['semantic'] for s in obj['symbols'] if s['semantic'][4] == 2]
    need([(s[0], s[1]) for s in external] == list(STARTS.items()) and
         all(s[2:] == (('.text', 0), 0x20, 2, 0) for s in external), 'COFF eight-export identities')
    expected_relocations = [(0, 3, ('.text', 0), 943), (4, 3, ('.text', 0), 1797),
        (8, 3, ('.xdata', 0), 0), (12, 3, ('.text', 0), 1928),
        (16, 3, ('.text', 0), 3275), (20, 3, ('.xdata', 0), 8)]
    need(pdata['contents'] == bytes(24) and [(a, k, s[2], s[1]) for a, k, s in pdata['relocations']]
         == expected_relocations and xdata['contents'] == bytes.fromhex('0104010004e200000107020007011300'),
         'COFF runtime-unwind join')
    view = parser.Bytes(root / 'public-native.dll')
    at = view.u32(0x3c)
    header = {'dos': view.take(0, 2).hex(), 'signature': view.take(at, 4).hex(),
        'machine': view.u16(at + 4), 'sections': view.u16(at + 6), 'timestamp': view.u32(at + 8),
        'optional_size': view.u16(at + 20), 'characteristics': view.u16(at + 22),
        'optional_magic': view.u16(at + 24), 'entrypoint': view.u32(at + 40),
        'directory_count': view.u32(at + 24 + 108), 'file_bytes': len(image)}
    evidence.save('zero-profile-header', header)
    need(header == {'dos': '4d5a', 'signature': '50450000', 'machine': 0x8664, 'sections': 3,
        'timestamp': 0, 'optional_size': 240, 'characteristics': 0x2022, 'optional_magic': 0x20b,
        'entrypoint': 0, 'directory_count': 16, 'file_bytes': 5632}, 'finite timestamp-zero PE header')
    table = at + 24 + view.u16(at + 20)
    geometry = [list(view.unpack('<8sIIII', table + i * 40)) + [view.u32(table + i * 40 + 36)] for i in range(3)]
    geometry = [[row[0].rstrip(b'\0').decode('ascii'), *row[1:]] for row in geometry]
    joined = image[1024:1024 + 3275] == code
    evidence.save('ownership', {'geometry': geometry, 'object_text_sha256': sha(text['contents']),
        'code_sha256': sha(code), 'image_executable_sha256': sha(image[1024:1024 + 3275]),
        'whole_executable_join': joined, 'expected_padding_hex': 'cc',
        'padding_sha256': sha(image[1024 + 3275:4608])})
    need(geometry == [['.text', 3275, 4096, 3584, 1024, 0x60000020],
        ['.rdata', 260, 8192, 512, 4608, 0x40000040], ['.pdata', 24, 12288, 512, 5120, 0x40000040]],
         'PE finite geometry')
    need(joined and image[1024 + 3275:4608] == b'\xcc' * 309, 'executable-ownership-join')

    receipt = json.loads(receipt_raw)
    entries = [row for row in receipt['files'] if Path(row['path']) == CURRENT / 'public-native.dll']
    evidence.save('image-binding', {'receipt_image_rows': entries, 'actual_image_sha256': sha(image),
        'externally_expected_image_sha256': IMAGE_SHA})
    need(len(entries) == 1 and entries[0]['bytes'] == 5632
         and entries[0]['sha256'] == sha(image) == IMAGE_SHA, 'image-receipt-binding')

    audits = []
    for name in ('aud_process', 'aud_process_events'):
        observed = raw_audit.audit(root / 'public-native.dll', name)
        evidence.save('raw-' + name, observed)
        expected = next(x for x in previous if x['process_name'] == name)
        need(encode({k: v for k, v in observed.items() if k != 'dll'}) ==
             encode({k: v for k, v in expected.items() if k != 'dll'}), 'current/historical raw audit fields')
        audits.append(observed)
    need(all(audit['exports'] == {name: 4096 + start for name, start in STARTS.items()} for audit in audits),
         'PE eight-event export-object join')
    need([(audit['process_begin'], audit['process_end'], audit['actual_stack_bytes']) for audit in audits] ==
         [(5039, 5893, 120), (6024, 7371, 152)], 'PE runtime-object join')

    # Selected binding/ownership controls above reach their own predicates before this backstop.
    for name, (size, digest) in ROLES.items():
        need(len(raw[name]) == size and sha(raw[name]) == digest and raw[name] == read(OLD / name, 131072, digest),
             'complete historical role backstop: ' + name)
    need(sha(source) == SOURCE_SHA and source == read(ROOT / 'examples/cooperation_effect.aud', 4096, SOURCE_SHA),
         'complete current-source binding')
    need(sha(receipt_raw) == RECEIPT_SHA, 'complete constructor receipt backstop')
    return {'eight_role_bytes_equal': True, 'whole_executable_join': True, 'image_sha256': IMAGE_SHA,
        'source_sha256': SOURCE_SHA, 'language_revision': PIN, 'processing_audits': audits,
        'full_body_semantics_reproved': False, 'closed_loader_certificate_created': False,
        'runtime_or_host_admission': False, 'DSP_execution': False}


def reuse_descriptor(payload, evidence):
    manifest = json.loads(read(R / 'TRANSFER02_DESCRIPTOR_REUSE_01.json', 131072, REUSE_SHA))
    need(manifest['schema'] == 'musicalqcompiler.c158-descriptor-control-reuse/1'
         and manifest['failed_attempt_status'] == 'FAILED_RETAINED' and manifest['replay_allowed'] is False,
         'retained failed-attempt reuse scope')
    files = {}
    for row in manifest['files']:
        need(row['path'] not in files, 'unique reuse input')
        files[row['path']] = read(ROOT / row['path'], 2097152, row['sha256'])
        need(len(files[row['path']]) == row['bytes'], 'reuse input extent')
    evidence.save('reuse-bindings', manifest)
    prior = ROOT / 'artifacts/v158-transfer02'
    case = prior / 'descriptor-default'
    old_plan = json.loads(files['artifacts/development-C158/review-01/commands/admission-transfer-02.json'])
    old_source = ROOT / 'scripts/c158_review_transfer.py'
    preserved = R / 'c158_review_transfer.executed-failed-02.py'
    need(sha(read(preserved, 131072)) == '25fb492c6247e8f788944a99149150580e56bd14849a681158add87888edb2bf'
         and len(old_plan['protected_inputs']) == 81, 'original executed source and baseline')
    baseline = []
    for row in old_plan['protected_inputs']:
        path = preserved if Path(row['path']) == old_source else Path(row['path'])
        data = read(path, 2097152 if path != ROOT / 'artifacts/development-C155/review-01/qualified-builds/live-audioc.exe'
                    else 3145728, row['sha256'])
        need(len(data) == row['bytes'], 'original protected-input baseline extent')
        baseline.append({'path': row['path'], 'bytes': len(data), 'sha256': sha(data),
                         'preserved_source_alias': path == preserved})
    job = json.loads(files['artifacts/development-C158/review-01/admission-transfer-02.result.json'])
    held = {Path(row['path']): (row['bytes'], row['sha256']) for row in job['held_inputs']}
    plan_path = R / 'commands/admission-transfer-02.json'
    expected_held = {Path(row['path']): (row['bytes'], row['sha256']) for row in old_plan['protected_inputs']}
    plan_raw = files['artifacts/development-C158/review-01/commands/admission-transfer-02.json']
    expected_held[plan_path] = (len(plan_raw), sha(plan_raw))
    evidence.save('reuse-original-job', {'exit_code': job['exit_code'], 'cleanup': job['cleanup'],
        'held_inputs': job['held_inputs'], 'qualified_original_baseline': baseline})
    need(job['exit_code'] == 1 and job['error'] is None and job['cleanup']['cleanup_verified'] is True
         and not job['measurement_errors'] and not job['close_errors'] and not job['input_close_errors']
         and job['job_after_cleanup']['active_processes'] == 0 and held == expected_held
         and len(job['held_inputs']) == 82 and all(row['hash_from_held_handle'] and row['share_read_only']
              for row in job['held_inputs']), 'retained failed job and full held baseline')
    failure = json.loads(files['artifacts/v158-transfer02/FAILURE_01.json'])
    returned = json.loads(files['artifacts/v158-transfer02/descriptor-default/004-returned.json'])
    words = json.loads(files['artifacts/v158-transfer02/descriptor-default/003-descriptor.json'])
    inputs = json.loads(files['artifacts/v158-transfer02/descriptor-default/002-inputs.json'])
    for name, data in payload.items():
        copied = files['artifacts/v158-transfer02/descriptor-default/input/' + name]
        expected = data[:192] + bytes.fromhex('0000803e') + data[196:] if name == 'public-native.descriptor.bin' else data
        need(copied == expected, 'complete reused control/payload correspondence')
    mutant = files['artifacts/v158-transfer02/descriptor-default/input/public-native.descriptor.bin']
    evidence.save('reuse-descriptor-return', {'returned': returned, 'failure': failure,
        'descriptor_words': words, 'mutation': json.loads(files[
            'artifacts/v158-transfer02/descriptor-default/001-mutation.json'])})
    need(returned == {'error': 'descriptor-default-binding', 'expected': 'descriptor-default-binding', 'refused': True}
         and failure['status'] == 'FAILED' and failure['error'] ==
             'selected control did not reach its intended predicate: executable-byte'
         and words['words'] == list(struct.unpack('<51I', mutant)) and words['fingerprint'] == 6623332
         and inputs['metadata'] == json.loads(payload['public-native.metadata.json'])
         and files['artifacts/v158-transfer02/descriptor-default/constructor-receipt.json'] ==
             read(R / 'NATIVE_PRODUCTS_01.json', 131072, RECEIPT_SHA), 'qualified completed descriptor control')
    return {'control': 'descriptor-default', 'refusal': 'descriptor-default-binding',
            'causal_arithmetic_semantics': False, 'reused_from_failed_attempt': 'transfer02',
            'executed_this_attempt': False, 'reuse_manifest_sha256': REUSE_SHA}


def run(out, created):
    need(sys.flags.optimize == 0 and sys.dont_write_bytecode, 'unoptimized Python -B required')
    need(out.is_absolute() and out == out.resolve() and out.is_relative_to(ROOT / 'artifacts')
         and not out.is_relative_to(CURRENT) and not out.is_relative_to(OLD) and not out.exists(),
         'fresh compiler artifact root')
    for ancestor in [out.parent, *out.parent.parents]:
        info = ancestor.lstat()
        need(stat.S_ISDIR(info.st_mode) and not getattr(info, 'st_file_attributes', 0) & 0x400, 'output ancestor')
    out.mkdir()
    created.append(out)
    preflight = Evidence(out)
    history = {name: read(ROOT / name, 2097152, digest) for name, digest in HISTORY.items()}
    root_report = json.loads(history['docs/development/C012/evidence/root-pe-check.json'])
    previous = [x for x in root_report['entries'] if x['dll'] ==
                'artifacts/development-C012/attempt-01/regression/public-events/effect/native-O3/public-native.dll']
    preflight.save('historical-profile', {'history_sha256': HISTORY, 'selected_processing_audits': previous})
    need(len(previous) == 2 and root_report['audit_source_sha256'] == MODULES[
         'docs/development/C012/evidence/root_pe_audit.py'], 'accepted historical profile binding')
    origins = {name: json.loads(read(R / name, 131072, digest)) for name, digest in ORIGINS.items()}
    preflight.save('origins', origins)
    before = origins['FRONTEND_BEFORE_CONSTRUCTION_01.json']
    after = origins['FRONTEND_AFTER_CONSTRUCTION_01.json']
    need(set(after) == {'status', 'result'} and after['status'] == 'VERIFIED', 'after frontend wrapper shape')
    expected_projection = {
        'schema': 'musicalqlang.private-frontend-export-verification/1',
        'status': 'VERIFIED_SOURCE_PROJECTION_ONLY', 'claimed_commit': PIN,
        'manifest_sha256': 'c2167e0a05330c20612b9c62c4291739464eff459ddf07b98f5a25c42d48100a',
        'source_content_id': 'b5e939258212b221291a1baa5ef12778c10e827d37a7df62acee5297919b90f7',
        'files_verified': 95, 'bytes_verified': 1364703, 'git_store_correspondence_checked': False,
        'git_modes_bound_to_supplied_manifest': True, 'physical_executable_bits_checked': False,
        'authorship_authenticated': False, 'runtime_or_build_verified': False,
    }
    need(before == expected_projection and after['result'] == expected_projection,
         'current frontend direct/wrapped projection binding')
    origin = origins['CLI_PROVENANCE_BEFORE_01.json']
    read(ROOT / 'artifacts/development-C155/review-01/qualified-builds/live-audioc.exe', 3145728,
         '2d975d804844d84e1d24e28cdac2cd83b343ec312dba02273b230a2cc484d8f5')
    production = origin['unchanged_production_rows']
    need({p.relative_to(ROOT).as_posix() for p in (ROOT / 'src').rglob('*') if p.is_file()} ==
         {x['path'] for x in production if x['path'].startswith('src/')}, 'closed current production source set')
    for row in production:
        need(len(read(ROOT / row['path'], 1048576, row['sha256'])) == row['bytes'], 'current production source extent')
    receipt_raw = read(R / 'NATIVE_PRODUCTS_01.json', 131072, RECEIPT_SHA)
    receipt = json.loads(receipt_raw)
    need(len(receipt['files']) == 17 and receipt['logical_bytes'] == 116359
         and receipt['complete'] is True and not receipt['observation_errors'], 'complete constructor inventory')
    payload = {}
    for row in receipt['files']:
        name = Path(row['path']).relative_to(CURRENT).as_posix()
        need(name not in payload, 'unique constructor file')
        payload[name] = read(CURRENT / name, 131072, row['sha256'])
        need(len(payload[name]) == row['bytes'], 'constructor file extent')
    reused = reuse_descriptor(payload, preflight)
    parsers = module('scripts/cooperation_artifacts.py'), module('docs/development/C012/evidence/root_pe_audit.py')
    positive = out / 'positive'
    positive.mkdir()
    evidence = Evidence(positive)
    observed = inspect(CURRENT, receipt_raw, previous, parsers, evidence)
    evidence.save('returned', observed)
    controls = [('executable-byte', 'public-native.dll', 1024 + 943 + 32,
         bytes([payload['public-native.dll'][1024 + 943 + 32] ^ 1]), 'executable-ownership-join'),
        ('receipt-binding', None, None, None, 'image-receipt-binding')]
    results = [reused]
    for label, role, offset, replacement, expected in controls:
        case = out / label
        case.mkdir()
        copied = case / 'input'
        copied.mkdir()
        evidence = Evidence(case)
        changed_receipt = receipt_raw
        evidence.save('mutation', {'role': role, 'offset': offset,
            'before_hex': payload[role][offset:offset + len(replacement)].hex() if role else None,
            'after_hex': replacement.hex() if role else None,
            'receipt_change': 'DLL SHA -> 64 zeroes' if role is None else None,
            'fingerprint_preserved': 6623332, 'expected_refusal': expected,
            'classification': 'correspondence/binding, not causal arithmetic semantics'})
        for name, data in payload.items():
            target = copied / name
            target.parent.mkdir(parents=True, exist_ok=True)
            if name == role:
                data = data[:offset] + replacement + data[offset + len(replacement):]
            write(target, data)
        if role is None:
            changed = json.loads(receipt_raw)
            next(x for x in changed['files'] if Path(x['path']) == CURRENT / 'public-native.dll')['sha256'] = '0' * 64
            changed_receipt = encode(changed)
        write(case / 'constructor-receipt.json', changed_receipt)
        error = None
        try:
            inspect(copied, changed_receipt, previous, parsers, evidence)
        except Exception as caught:
            error = str(caught)
        evidence.save('returned', {'error': error, 'expected': expected, 'refused': error is not None})
        need(error == expected, 'selected control did not reach its intended predicate: ' + label)
        results.append({'control': label, 'refusal': error, 'causal_arithmetic_semantics': False,
                        'executed_this_attempt': True})
    summary = {'status': 'C158_C012_FINITE_CORRESPONDENCE_CHECKS_PASSED_REVIEW_PENDING',
        'positive': observed, 'controls': results, 'historical_profile': 'C012 ordinary eight-event CooperationEffect',
        'new_control_invocations': 2, 'reused_control_cells': 1, 'predecessor_transfer02_status': 'FAILED_RETAINED',
        'predecessor_transfer03_status': 'FAILED_RETAINED',
        'historical_runtime_replayed': False, 'native_calls': 0, 'subprocesses': 0,
        'full_body_semantics_reproved': False, 'runtime_or_host_admission': False}
    write(out / 'SUMMARY_01.json', encode(summary))
    return summary


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    created = []
    try:
        result = run(args.out, created)
        print(json.dumps({'status': result['status'], 'controls': 3, 'new_controls': 2, 'reused_controls': 1, 'eight_equal_roles': 8,
                          'native_calls': 0, 'independent_review': 'PENDING'}), flush=True)
    except BaseException as error:
        if created and not (args.out / 'FAILURE_01.json').exists():
            write(args.out / 'FAILURE_01.json', encode({'status': 'FAILED', 'error': str(error),
                'traceback': traceback.format_exc(), 'partial_evidence_preserved': True, 'DSP_execution': False}))
        raise
