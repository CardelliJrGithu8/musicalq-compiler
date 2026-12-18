"""C026 negative review: retained byte/integer reads only; no producing imports."""
from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import struct

ROOT = Path(__file__).resolve().parents[3]
DOC = ROOT / 'docs/development/C026'
ATTEMPT = ROOT / 'artifacts/development-C026/attempt-03'
HOME = DOC / 'evidence-recovery02'
PIN = '63963bbcaf10b6cf01e1df1909239981d4a192a1'
used = {}


def need(condition, message):
    if not condition:
        raise RuntimeError(message)


def ordinary(path, directory=False):
    path = Path(path)
    info = path.lstat()
    need(not stat.S_ISLNK(info.st_mode) and not (getattr(info, 'st_file_attributes', 0) & 0x400), 'alias/reparse evidence')
    need((stat.S_ISDIR if directory else stat.S_ISREG)(info.st_mode), 'unexpected evidence type')
    need(path.is_absolute() and path.resolve(strict=True) == path and path.is_relative_to(ROOT), 'noncanonical evidence path')
    return path


def data(path):
    path = ordinary(path)
    need(path.stat().st_size <= 16 * 1024 * 1024, 'retained file exceeds bound')
    result = path.read_bytes()
    used[path.relative_to(ROOT).as_posix()] = sha256(result).hexdigest()
    return result


def document(path):
    def unique(rows):
        result = {}
        for key, value in rows:
            need(key not in result, 'duplicate JSON key')
            result[key] = value
        return result
    return json.loads(data(path), object_pairs_hook=unique)


def population(root):
    ordinary(root, True)
    result = {}
    def refuse(error):
        raise RuntimeError('retained namespace is unreadable') from error
    for parent, directories, files in os.walk(root, followlinks=False, onerror=refuse):
        ordinary(parent, True)
        for name in directories:
            ordinary(Path(parent) / name, True)
        for name in files:
            path = ordinary(Path(parent) / name)
            result[path.relative_to(ROOT).as_posix()] = sha256(data(path)).hexdigest()
    return result


def difference(current_path, historical_path):
    current, historical = data(current_path), data(historical_path)
    changes = [{'offset': index, 'historical': historical[index] if index < len(historical) else None,
                'current': current[index] if index < len(current) else None}
               for index in range(max(len(current), len(historical)))
               if (current[index] if index < len(current) else None) != (historical[index] if index < len(historical) else None)]
    return {'current_path': current_path.relative_to(ROOT).as_posix(),
            'historical_path': historical_path.relative_to(ROOT).as_posix(),
            'current_bytes': len(current), 'historical_bytes': len(historical),
            'current_sha256': sha256(current).hexdigest(), 'historical_sha256': sha256(historical).hexdigest(),
            'raw_equal': current == historical, 'changed_bytes': changes}


def coff(path):
    raw = data(path)
    need(len(raw) >= 20, 'COFF header truncated')
    machine, sections, timestamp, symbols_at, symbols, optional, flags = struct.unpack_from('<HHIIIHH', raw)
    need(machine == 0x8664 and optional == 0 and 1 <= sections <= 96 and
         20 + 40 * sections <= len(raw) and symbols_at + 18 * symbols + 4 <= len(raw), 'COFF extent/target differs')
    for index in range(sections):
        extent, offset = struct.unpack_from('<II', raw, 20 + index * 40 + 16)
        need(not extent or offset >= 20 + 40 * sections and offset + extent <= len(raw), 'COFF section extent differs')
    return {'machine': machine, 'sections': sections, 'timestamp': timestamp, 'symbols': symbols,
            'optional_header_bytes': optional, 'characteristics': flags}


def pe(path, descriptor):
    raw = data(path)
    need(len(raw) >= 64 and raw[:2] == b'MZ', 'PE DOS header differs')
    offset = struct.unpack_from('<I', raw, 60)[0]
    need(64 <= offset <= len(raw) - 24 and raw[offset:offset + 4] == b'PE\0\0', 'PE signature differs')
    machine, sections, timestamp, _, _, optional_size, flags = struct.unpack_from('<HHIIIHH', raw, offset + 4)
    optional = offset + 24
    need(machine == 0x8664 and flags & 0x2000 and 1 <= sections <= 96 and
         optional_size >= 224 and optional + optional_size + 40 * sections <= len(raw) and
         struct.unpack_from('<H', raw, optional)[0] == 0x20B, 'PE target/extent differs')
    entry, dll_flags = struct.unpack_from('<I', raw, optional + 16)[0], struct.unpack_from('<H', raw, optional + 70)[0]
    directories = struct.unpack_from('<I', raw, optional + 108)[0]
    need(14 <= directories <= 16 and 112 + directories * 8 <= optional_size, 'PE directories truncated')
    imports = struct.unpack_from('<II', raw, optional + 120)
    delays = struct.unpack_from('<II', raw, optional + 112 + 13 * 8)
    regions = []
    for index in range(sections):
        row = optional + optional_size + 40 * index
        _, rva, extent, at = struct.unpack_from('<IIII', raw, row + 8)
        need(not extent or at > 0 and at + extent <= len(raw), 'PE raw section extent differs')
        regions.append((rva, extent, at, struct.unpack_from('<I', raw, row + 36)[0]))
    def mapped(rva, extent):
        candidates = [(at + rva - base, flags) for base, size, at, flags in regions
                      if base <= rva and rva + extent <= base + size]
        need(len(candidates) == 1, 'PE RVA not uniquely owned')
        return candidates[0]
    export_rva, export_extent = struct.unpack_from('<II', raw, optional + 112)
    need(export_extent >= 40, 'PE exports missing')
    start, _ = mapped(export_rva, export_extent)
    export_timestamp = struct.unpack_from('<I', raw, start + 4)[0]
    base, functions, names, function_rva, name_rva, ordinal_rva = struct.unpack_from('<6I', raw, start + 16)
    need(functions == names == 3, 'PE owned export population differs')
    function_at, _ = mapped(function_rva, 12)
    name_at, _ = mapped(name_rva, 12)
    ordinal_at, _ = mapped(ordinal_rva, 6)
    exports = {}
    for index in range(3):
        name_pointer = struct.unpack_from('<I', raw, name_at + index * 4)[0]
        encoded = bytearray()
        for position in range(128):
            at, _ = mapped(name_pointer + position, 1)
            if raw[at] == 0:
                break
            encoded.append(raw[at])
        else:
            raise RuntimeError('PE export name exceeds bound')
        name = encoded.decode('ascii')
        ordinal = struct.unpack_from('<H', raw, ordinal_at + index * 2)[0]
        need(ordinal < 3 and name not in exports, 'PE export ownership differs')
        target = struct.unpack_from('<I', raw, function_at + ordinal * 4)[0]
        _, target_flags = mapped(target, 1)
        need(not export_rva <= target < export_rva + export_extent and target_flags & 0x20000000,
             'PE forwarded/nonexecutable export')
        exports[name] = {'ordinal': base + ordinal, 'rva': target}
    need(set(exports) == {'mq_tick_v1', 'mq_process_v1', 'mq_query_v1'} and timestamp == export_timestamp == 0 and
         imports == delays == (0, 0) and entry == 0 and dll_flags & 0x140 == 0x140 and raw.count(descriptor) == 1,
         'PE declared ABI/import/descriptor facts differ')
    return {'machine': machine, 'timestamp': timestamp, 'export_timestamp': export_timestamp,
            'exports': exports, 'import_directory': list(imports), 'delay_import_directory': list(delays),
            'entry_rva': entry, 'dll_characteristics': dll_flags, 'descriptor_occurrences': 1}


def wav(path):
    raw = data(path)
    need(len(raw) == 1964 and raw[:4] == b'RIFF' and raw[8:16] == b'WAVEfmt ' and raw[36:40] == b'data' and
         struct.unpack_from('<I', raw, 4)[0] == 1956 and
         struct.unpack_from('<IHHIIHH', raw, 16) == (16, 3, 1, 48000, 192000, 4, 32) and
         struct.unpack_from('<I', raw, 40)[0] == 1920, 'WAV complete 480-frame header/extent differs')
    words = struct.unpack_from('<480I', raw, 44)
    need(all((word >> 23) & 255 != 255 for word in words), 'WAV nonfinite raw word')
    return {'frames': 480, 'bytes': len(raw), 'format': 3, 'channels': 1, 'sample_rate': 48000,
            'bits': 32, 'block_align': 4, 'all_positive_zero_words': all(word == 0 for word in words),
            'nonzero_magnitude_words': sum(bool(word & 0x7FFFFFFF) for word in words),
            'sha256': sha256(raw).hexdigest(), 'data_sha256': sha256(raw[44:]).hexdigest()}


def main():
    audits = []
    for number, home_name in ((1, 'evidence'), (2, 'evidence-recovery01'), (3, 'evidence-recovery02')):
        path = DOC / f'FAILED_ATTEMPT_{number:02}.json'
        audit = document(path)
        need(audit['status'] == f'FAILED_ATTEMPT_{number:02}_PRESERVED', 'failed audit status differs')
        old_home = DOC / home_name
        old_attempt = ROOT / audit['failed_attempt']
        need(population(old_home) == audit['home_hashes'] and population(old_attempt) == audit['attempt_hashes'],
             'closed failed namespace population/bytes changed')
        need(not os.path.lexists(old_home / 'validation.json'), 'failed entry acquired final receipt')
        audits.append({'path': path.relative_to(ROOT).as_posix(), 'sha256': sha256(data(path)).hexdigest(),
                       'home_files': len(audit['home_hashes']), 'attempt_files': len(audit['attempt_hashes'])})
    failure = document(ATTEMPT / 'failure.json')
    outcome = document(HOME / '.campaign-outcome.json')
    marker = data(HOME / '.campaign-entry.json')
    need(failure['status'] == 'C026_FAILED_RETAINED' and failure['commands_completed'] == 25 and
         failure['error'] == 'COFF x64/timestamp/header differs' and outcome['status'] == 'FAILED' and
         outcome['receipt_present'] is False and outcome['reservation_sha256'] == sha256(marker).hexdigest() and
         outcome['error'] == failure['error'], 'final failed reservation/outcome/phase differs')
    declaration = document(ATTEMPT / 'sources/frozen/docs/development/C026/declaration.json')
    observations, comparisons, native_bindings = [], [], []
    for backend, opt, index in (('native', 3, 23), ('llvm', 0, 24)):
        cell = f'gain-{backend}-O{opt}'
        directory = ATTEMPT / 'reference/outputs' / cell
        stem = directory / backend
        command_name = f'{index:03}-reference-{cell.lower()}'
        command = document(ATTEMPT / 'commands' / (command_name + '.command.json'))
        need(command['index'] == index and command['exit_code'] == 0 and command['failure'] is None and
             command['argv'] == [str(ATTEMPT / 'reference/compiler/audioc.exe'), 'render',
             str(ATTEMPT / 'reference/inputs/gain.aud'), '--out', str(directory), '--processor', 'Gain', '--abi', 'internal',
             '--backend', backend, '--llvm-opt', str(opt), '--kernel', 'block', '--seconds', '0.01',
             '--llvm-literals', 'legacy', '--llvm-interval-divisions', 'legacy'], 'actual render request/outcome differs')
        stdout, stderr = data(command['stdout']), data(command['stderr'])
        need(sha256(stdout).hexdigest() == command['stdout_sha256'] and sha256(stderr).hexdigest() == command['stderr_sha256'] and
             stderr == b'' and b'executed Windows x64 native kernel: 480 frames ->' in stdout, 'actual render streams differ')
        descriptor = data(stem.with_suffix('.descriptor.bin'))
        header, identity = struct.unpack_from('<16I', descriptor), struct.unpack_from('<7I', descriptor, 64)
        need(len(descriptor) == 132 and header[:4] == (0x3143514D, 132, 1, 0) and header[4:10] ==
             (5, 0, 1, 4096, 1024, 0x9FC0) and identity[:5] == (1, 1, 3, 0, 1), 'Gain descriptor bytes/shape differ')
        metadata = document(stem.with_suffix('.metadata.json'))
        need(metadata['language_revision'] == PIN and metadata['backend'] == backend and metadata['llvm_opt'] == opt and
             metadata['fallback'] is False and metadata['numerical_policy'] == 'strict-f32-ftz-daz-0x9fc0' and
             metadata['target'] == 'x86_64-pc-windows-msvc' and metadata.get('llvm_literals', 'legacy') == 'legacy' and
             metadata.get('llvm_interval_divisions', 'legacy') == 'legacy', 'pin/backend/policy metadata differs')
        need(document(stem.with_suffix('.build-state.json'))['status'] == 'accepted', 'compiler build-state differs')
        need(data(stem.with_suffix('.source.aud')) == data(ATTEMPT / 'reference/inputs/gain.aud'), 'copied source differs')
        facts = {'cell': cell, 'command_index': index, 'command_exit_code': 0, 'metadata': metadata,
                 'descriptor_header': list(header), 'identity_header': list(identity), 'coff': coff(stem.with_suffix('.obj')),
                 'pe': pe(stem.with_suffix('.dll'), descriptor), 'wav': wav(stem.with_suffix('.wav'))}
        observations.append(facts)
        rows = [row for row in declaration['historical_bindings'] if row['cell'] == cell]
        for row in rows:
            current = stem.with_suffix('.' + row['suffix'])
            historical = ROOT / row['path']
            need(sha256(data(historical)).hexdigest() == row['sha256'], 'historical declared authority changed')
            result = {'cell': cell, 'suffix': row['suffix'], **difference(current, historical)}
            comparisons.append(result)
            if backend == 'native':
                need(result['raw_equal'], 'Native completed declared historical admission differs')
                native_bindings.append({**row, 'reference_path': str(current), 'command_index': 23})
    admission = document(ATTEMPT / 'reference/gain-native-O3.admission.json')
    need(len(native_bindings) == 6 and admission == {'cell': 'gain-native-O3', 'command_index': 23,
         'comparisons': [], 'historical_comparisons': native_bindings, 'waveform_comparisons': []}, 'Native complete historical admission differs')
    native_cell = document(ATTEMPT / 'reference/gain-native-O3.cell.json')
    need(native_cell['frames'] == 480 and native_cell['binary_facts']['coff'] == observations[0]['coff'] and
         native_cell['metadata'] == observations[0]['metadata'], 'Native cell facts differ')
    need(not os.path.lexists(ATTEMPT / 'reference/gain-llvm-O0.cell.json') and
         not os.path.lexists(ATTEMPT / 'reference/gain-llvm-O0.admission.json'), 'failed LLVM row was accepted')
    object_comparison = next(row for row in comparisons if row['cell'] == 'gain-llvm-O0' and row['suffix'] == 'obj')
    need(not object_comparison['raw_equal'], 'actual negative whole-object evidence disappeared')
    all_changes_are_timestamp = bool(object_comparison['changed_bytes']) and all(4 <= row['offset'] < 8
                                                                               for row in object_comparison['changed_bytes'])
    old_object = ROOT / object_comparison['historical_path']
    current_object = ROOT / object_comparison['current_path']
    timestamp_observation = {'current': coff(current_object)['timestamp'], 'historical': coff(old_object)['timestamp'],
        'all_changed_object_bytes_are_in_timestamp_field': all_changes_are_timestamp,
        'equal_extent': object_comparison['current_bytes'] == object_comparison['historical_bytes'],
        'timestamp_field_offset': 4, 'timestamp_field_bytes': 4,
        'diagnostic_only_no_bytes_normalized_or_admitted': True}
    need(observations[0]['wav']['sha256'] == observations[1]['wav']['sha256'] and
         data(ATTEMPT / 'reference/outputs/gain-native-O3/native.wav') == data(ATTEMPT / 'reference/outputs/gain-llvm-O0/llvm.wav'),
         'two actual Gain WAVs differ')
    reader_path = Path(__file__).resolve()
    reader_sha = sha256(data(reader_path)).hexdigest()
    result = {'schema': 1, 'decision': 'C026', 'status': 'C026_INDEPENDENT_NEGATIVE_REVIEW_COMPLETE',
        'campaign_status': 'C026_FAILED_RETAINED', 'qualification_pass': False,
        'native_or_compiler_execution_by_reviewer': False, 'normalization_or_recovery03_performed': False,
        'closed_failure_audits': audits, 'failure': failure, 'observations': observations,
        'historical_comparisons': comparisons, 'timestamp_observation': timestamp_observation,
        'native_complete_historical_admissions': 6, 'actual_reference_render_completions': 2,
        'observed_wav_frames_total': 960, 'relocated_compiler_builds': 0,
        'historical_llvm0_wav_present': os.path.lexists(old_object.with_suffix('.wav')),
        'reader_path': reader_path.relative_to(ROOT).as_posix(), 'reader_sha256': reader_sha,
        'evidence_hashes': dict(sorted(used.items()))}
    target = DOC / 'negative-review.json'
    payload = (json.dumps(result, sort_keys=True, indent=2) + '\n').encode('utf-8')
    with target.open('xb') as stream:
        stream.write(payload)
        stream.flush()
        os.fsync(stream.fileno())
    print(json.dumps({'status': result['status'], 'receipt_sha256': sha256(payload).hexdigest(),
        'timestamp_observation': timestamp_observation, 'object_changed_bytes': object_comparison['changed_bytes'],
        'comparison_outcomes': [{'cell': row['cell'], 'suffix': row['suffix'], 'equal': row['raw_equal']} for row in comparisons],
        'observations': observations, 'qualification_pass': False}, sort_keys=True))


if __name__ == '__main__':
    main()
