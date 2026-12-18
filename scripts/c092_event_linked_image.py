import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import struct
import sys
import traceback

P = Path(__file__).resolve().parent.parent
SELF = P / 'scripts/c092_event_linked_image.py'
PARSER = P / 'scripts/c091_function_transfer.py'
PARSER_SHA = '6c87773067f18ac01ba403ac7ec5d2bb30b468213c8f847813b081ee4ea3e96b'
H, PD, A = (P / path for path in ('artifacts/development-C092', 'docs/development/C092', 'artifacts/checkpoint-C092-01'))
INPUTS, FREEZE, OUTPUT = H / 'INPUTS_01.json', PD / 'SOURCE_FREEZE_01.json', A / 'admission'
INPUTS_SHA = '058d33cd3fa7c84662ee456511c45c9b9e045fc807f8e8577b2e62456735b5a3'
CAP = 2 * 1024**2
EXPORTS = ('aud_query', 'aud_prepare', 'aud_reset', 'aud_release', 'aud_set_param', 'aud_process',
           'aud_completion_info_v1', 'aud_completion_read_v1', 'aud_query_events', 'aud_process_events')
ROLES = {(profile, opt) for profile in ('incoming', 'computed', 'latched') for opt in (0, 3)}
CONTROL_EXPECTATIONS = {
    'changed-query-code': {'stage': 'image_text', 'reason': 'complete relocated object text bytes', 'optimizations': [0, 3]},
    'query-events-export-alias': {'stage': 'image_exports', 'reason': 'ten distinct direct export starts', 'optimizations': [0, 3]},
    'process-events-forwarder': {'stage': 'image_exports', 'reason': 'no forwarded export', 'optimizations': [0, 3]},
    'runtime-end': {'stage': 'image_unwind', 'reason': 'exact object runtime range', 'optimizations': [0, 3]},
    'event-unwind-allocation': {'stage': 'image_unwind', 'reason': 'exact object unwind bytes', 'optimizations': [0, 3]},
    'writable-text': {'stage': 'image_sections', 'reason': 'RX text and RO NX metadata', 'optimizations': [0, 3]},
    'import-directory': {'stage': 'image_directories', 'reason': 'only export and exception directories', 'optimizations': [0, 3]},
    'executable-padding': {'stage': 'image_padding', 'reason': 'inert executable file padding', 'optimizations': [0, 3]},
    'image-overlay': {'stage': 'image_layout', 'reason': 'no image overlay', 'optimizations': [0, 3]},
    'misaligned-literal': {'stage': 'image_literals', 'reason': 'aligned readonly literal target', 'optimizations': [3]},
    'changed-literal-payload': {'stage': 'image_literals', 'reason': 'exact object literal payload', 'optimizations': [3]}}


class ImageRefusal(ValueError):
    def __init__(self, stage, reason, **details):
        self.stage, self.reason, self.details = stage, reason, details
        super().__init__(stage + ': ' + reason)


class PrerequisiteError(ValueError):
    pass


class ControlConstructionError(ValueError):
    pass


def need(condition, reason):
    if not condition:
        raise PrerequisiteError(reason)


def require(condition, stage, reason, **details):
    if not condition:
        raise ImageRefusal(stage, reason, **details)


def sha_bytes(data):
    return hashlib.sha256(data).hexdigest()


def ordinary(path):
    path = Path(path)
    need(path.is_absolute(), 'absolute physical path')
    for component in path.parts[1:]:
        need(component not in ('', '.', '..') and component[-1:] not in ('.', ' ') and
             not any(ord(c) < 32 or c in '<>:"/\\|?*' for c in component) and
             component.split('.')[0].upper() not in {'CON', 'PRN', 'AUX', 'NUL',
             *(f'COM{i}' for i in range(1, 10)), *(f'LPT{i}' for i in range(1, 10))}, 'safe Windows components')
    for item in (path, *path.parents):
        if item.exists():
            need(not item.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT, 'no reparse path')
    return path


def sha(path):
    value = hashlib.sha256()
    with ordinary(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            value.update(block)
    return value.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read_bytes(path, expected=None):
    path = ordinary(path)
    size = path.stat().st_size
    need(0 <= size <= CAP, 'small bounded input before allocation')
    with path.open('rb') as source:
        data = source.read(CAP + 1)
    need(len(data) == size <= CAP and (expected is None or sha_bytes(data) == expected), 'actual bounded input SHA and size')
    return data


def read_bound(record):
    need(type(record) is dict and set(record) == {'path', 'sha256'} and
         re.fullmatch('[0-9a-f]{64}', record['sha256']) is not None, 'bound record')
    return read_bytes(record['path'], record['sha256'])


def unique_json(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, 'no duplicate JSON key')
        result[key] = value
    return result


def parsed(data):
    return json.loads(data, object_pairs_hook=unique_json)


def read(record):
    return parsed(read_bound(record))


def dependencies():
    return {str(PARSER): PARSER_SHA}


def metadata_module():
    need(sha(PARSER) == PARSER_SHA and sys.dont_write_bytecode, 'immutable metadata definition source and -B')
    name = '_c091_metadata_for_c092'
    if name in sys.modules:
        module = sys.modules[name]
        need(Path(module.__file__).resolve() == PARSER, 'metadata module origin')
        return module
    spec = importlib.util.spec_from_file_location(name, PARSER)
    need(spec is not None and spec.loader is not None and Path(spec.origin).resolve() == PARSER, 'normal metadata module origin')
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def object_metadata(obj, listing, profile, optimization, retained):
    try:
        module = metadata_module()
        need(type(obj) is bytes and type(listing) is str and (profile, optimization) in ROLES and
             type(optimization) is int and len(obj) <= CAP and len(listing.encode()) <= CAP, 'finite immutable object role')
        need(retained['profile'] == profile and retained['optimization'] == optimization and
             retained['object']['sha256'] == sha_bytes(obj) and retained['listing']['sha256'] == sha_bytes(listing.encode()) and
             retained['source']['sha256'] == module.CANONICAL[profile], 'same accepted finite source/object/listing role')
        report = retained['structural']
        need(report['profile'] == profile and report['optimization'] == optimization and
             report['object_sha256'] == sha_bytes(obj) and report['listing_sha256'] == sha_bytes(listing.encode()) and
             report['raw_instruction_binding'] is True and report['structural_only'] is True and
             report['function_count'] == 10 and retained['retained_finite_named_qualification'] is True,
             'retained whole-text structural and named finite prerequisites')
        coff = module.parse_coff(obj)
        rows = module.listing_rows(coff, listing)
        need(set(coff['functions']) == set(EXPORTS), 'ten exact COFF function names')
        names = {item['name']: item for item in report['functions']}
        need(set(names) == set(EXPORTS) and len(report['functions']) == 10, 'retained structural function inventory')
        records, literal_rows = {}, []
        for name in EXPORTS:
            record = module.function_record(coff, rows, name)
            need((record['begin'], record['end']) == (names[name]['begin'], names[name]['end']), 'retained active function domain')
            records[name] = record
            for literal in record['literals']:
                need(literal['width'] == 16 and literal['target_offset'] + 16 <= len(bytes.fromhex(literal['target_bytes'])), 'sixteen-byte object literal')
                literal_rows.append({**literal, 'site': record['begin'] + literal['site'], 'function': name})
        runtime = module.runtime_functions(coff)
        need(len(runtime) == (10 if optimization == 0 else 2) and
             set(runtime) <= set(coff['functions'].values()) and
             {item['site'] for item in literal_rows} == {at for at, _, _ in coff['text']['relocations']} and
             len(literal_rows) == (0 if optimization == 0 else 5 if profile == 'latched' else 6),
             'all actual COFF runtime and text literal records owned')
        for begin, item in runtime.items():
            name = next(name for name, value in coff['functions'].items() if value == begin)
            need(item['end'] == records[name]['end'], 'runtime active endpoint')
        return coff, records, sorted(literal_rows, key=lambda item: item['site']), runtime
    except Exception as error:
        if isinstance(error, PrerequisiteError):
            raise
        raise PrerequisiteError('object/source/retained metadata prerequisite: ' + str(error)) from error


def inspect(imagebytes, objectbytes, listing, profile, optimization, retained_binding):
    coff, records, literals, object_runtime = object_metadata(objectbytes, listing, profile, optimization, retained_binding)
    try:
        return image_binding(imagebytes, objectbytes, coff, records, literals, object_runtime, profile, optimization, retained_binding)
    except ImageRefusal:
        raise
    except Exception as error:
        raise PrerequisiteError('image parser prerequisite: ' + str(error)) from error


def image_binding(data, obj, coff, records, object_literals, object_runtime, profile, optimization, retained):
    require(type(data) is bytes and 512 <= len(data) <= CAP, 'image_format', 'bounded immutable image')
    def part(at, size):
        require(type(at) is int and type(size) is int and 0 <= at <= len(data) and
                0 <= size <= len(data) - at, 'image_layout', 'complete raw backing')
        return data[at:at + size]
    def u16(at):
        return int.from_bytes(part(at, 2), 'little')
    def u32(at):
        return int.from_bytes(part(at, 4), 'little')
    def u64(at):
        return int.from_bytes(part(at, 8), 'little')
    require(part(0, 2) == b'MZ', 'image_format', 'DOS header')
    pe = u32(60)
    require(pe >= 64 and part(pe, 4) == b'PE\0\0', 'image_format', 'PE signature')
    require(u16(pe + 4) == 0x8664 and u32(pe + 8) == u32(pe + 12) == u32(pe + 16) == 0 and
            u16(pe + 22) & 0x2002 == 0x2002, 'image_format', 'deterministic AMD64 executable DLL')
    count, optional, optional_size = u16(pe + 6), pe + 24, u16(pe + 20)
    require(count == 3 and optional_size == 240 and u16(optional) == 0x20b and u32(optional + 16) == 0 and
            u32(optional + 108) == 16, 'image_format', 'strict no-entry PE32+')
    part(optional, optional_size)
    sa, fa, image_size, headers = u32(optional + 32), u32(optional + 36), u32(optional + 56), u32(optional + 60)
    require(512 <= fa <= 65536 and fa & (fa - 1) == 0 and sa >= 4096 and sa & (sa - 1) == 0 and sa >= fa,
            'image_layout', 'power-of-two section and file alignment')
    require(u64(optional + 24) > 0 and u64(optional + 24) % 65536 == 0 and u16(optional + 70) & 0x140 == 0x140,
            'image_format', 'aligned image base with NX and dynamicbase')
    table = optional + optional_size
    require(table + 40 * count <= headers <= len(data) and headers % fa == 0 and image_size % sa == 0,
            'image_layout', 'header and image extent')
    sections = []
    for index in range(count):
        at = table + 40 * index
        name = part(at, 8).split(b'\0', 1)[0].decode('ascii')
        vs, rva, size, raw = struct.unpack('<IIII', part(at + 8, 16))
        flags = u32(at + 36)
        require(name in ('.text', '.rdata', '.pdata') and name not in [item['name'] for item in sections],
                'image_sections', 'exact unique text rdata pdata sections')
        require(vs > 0 and size >= vs and rva >= sa and rva % sa == 0 and size % fa == 0 and
                raw >= headers and raw % fa == 0 and rva + max(vs, size) <= image_size,
                'image_layout', 'backed aligned section extents')
        part(raw, size)
        require(flags & 0xe0000000 == (0x60000000 if name == '.text' else 0x40000000),
                'image_sections', 'RX text and RO NX metadata')
        sections.append({'name': name, 'header_offset': at, 'rva': rva, 'virtual_size': vs,
                         'raw_size': size, 'raw_offset': raw, 'flags': flags})
    for ranges in ([(s['raw_offset'], s['raw_offset'] + s['raw_size']) for s in sections],
                   [(s['rva'], s['rva'] + max(s['virtual_size'], s['raw_size'])) for s in sections]):
        ranges.sort()
        require(all(left[1] <= right[0] for left, right in zip(ranges, ranges[1:])), 'image_layout', 'no section overlap')
    require(max(s['raw_offset'] + s['raw_size'] for s in sections) == len(data), 'image_layout', 'no image overlay')
    maximum = max(s['rva'] + max(s['virtual_size'], s['raw_size']) for s in sections)
    require(image_size == (maximum + sa - 1) // sa * sa, 'image_layout', 'exact aligned image size')
    def mapped(rva, size, executable=False):
        require(type(rva) is int and type(size) is int and size > 0 and 0 <= rva and rva + size <= 0x100000000,
                'image_layout', 'bounded RVA arithmetic')
        found = [s for s in sections if s['rva'] <= rva and rva + size <= s['rva'] + min(s['virtual_size'], s['raw_size'])]
        require(len(found) == 1, 'image_layout', 'unique complete raw-backed RVA')
        section = found[0]
        require(bool(section['flags'] & 0x20000000) == executable, 'image_sections', 'RVA executable ownership')
        return section['raw_offset'] + rva - section['rva'], section
    directories = []
    for index in range(16):
        at = optional + 112 + index * 8
        rva, size = struct.unpack('<II', part(at, 8))
        require(bool(rva) == bool(size), 'image_directories', 'paired directory RVA and size')
        require(index in (0, 3) or (rva, size) == (0, 0), 'image_directories', 'only export and exception directories')
        directories.append({'index': index, 'file_offset': at, 'rva': rva, 'size': size})
    er, es = directories[0]['rva'], directories[0]['size']
    require(es >= 40, 'image_exports', 'export directory present')
    ep, export_section = mapped(er, es)
    require(export_section['name'] == '.rdata', 'image_exports', 'readonly export directory')
    characteristic, stamp, major, minor, dll_name, base, nf, nn, ft, nt, ot = struct.unpack('<IIHHIIIIIII', part(ep, 40))
    require(characteristic == stamp == major == minor == 0 and base == 1 and nf == nn == 10,
            'image_exports', 'ten exports with ordinal base one')
    def export_owned(rva, size):
        require(er <= rva and rva + size <= er + es, 'image_exports', 'export table and string ownership')
        return mapped(rva, size)[0]
    export_owners = [(ep, ep + 40)]
    def string(rva):
        at = export_owned(rva, 1)
        end = data.find(b'\0', at, min(ep + es, at + 129))
        require(end > at and all(32 <= value < 127 for value in part(at, end - at)), 'image_exports', 'bounded nonempty ASCII export string')
        export_owned(rva, end - at + 1)
        export_owners.append((at, end + 1))
        return part(at, end - at).decode('ascii'), at
    dll_string, dll_at = string(dll_name)
    ft_at, nt_at, ot_at = export_owned(ft, 40), export_owned(nt, 40), export_owned(ot, 20)
    export_owners.extend(((ft_at, ft_at + 40), (nt_at, nt_at + 40), (ot_at, ot_at + 20)))
    exports, names, ordinals = [], [], set()
    for index in range(10):
        name, name_at = string(u32(nt_at + index * 4))
        ordinal = u16(ot_at + index * 2)
        require(ordinal < 10 and ordinal not in ordinals, 'image_exports', 'unique complete export ordinal table')
        ordinals.add(ordinal)
        rva = u32(ft_at + ordinal * 4)
        require(not er <= rva < er + es, 'image_exports', 'no forwarded export')
        file_at, _ = mapped(rva, 1, True)
        exports.append({'name': name, 'rva': rva, 'file_offset': file_at, 'ordinal': base + ordinal,
                        'eat_offset': ft_at + ordinal * 4, 'name_file_offset': name_at})
        names.append(name)
    require(names == sorted(EXPORTS) and len({row['rva'] for row in exports}) == 10 and ordinals == set(range(10)),
            'image_exports', 'ten distinct direct export starts')
    deltas = {row['rva'] - coff['functions'][row['name']] for row in exports}
    require(len(deltas) == 1, 'image_exports', 'one exact named object text placement')
    text_rva = deltas.pop()
    text_section = next(s for s in sections if s['name'] == '.text')
    text = coff['text']
    require(text_rva == text_section['rva'] and text_section['virtual_size'] == len(text['data']),
            'image_text', 'whole executable text is one original object')
    text_file, _ = mapped(text_rva, len(text['data']), True)
    owners = []
    def own(at, size, kind):
        end = at + size
        for left, right, other in owners:
            if at < right and left < end:
                require((at, end, kind) == (left, right, other), 'image_metadata', 'no partial or cross-kind metadata overlap')
                return
        owners.append((at, end, kind))
    own(ep, es, 'exports')
    expected_text, literal_bindings = bytearray(text['data']), []
    for literal in object_literals:
        site = literal['site']
        field, _ = mapped(text_rva + site, 4, True)
        patched = part(field, 4)
        displacement = int.from_bytes(patched, 'little', signed=True)
        target = text_rva + site + 4 + displacement
        require(0 <= target and target + 16 <= 0x100000000 and
                u64(optional + 24) + target + 16 <= 1 << 64 and target % 16 == 0,
                'image_literals', 'aligned readonly literal target')
        at, section = mapped(target, 16)
        require(section['name'] == '.rdata' and not section['flags'] & (0x80000000 | 0x20000000),
                'image_literals', 'aligned readonly literal target')
        expected = bytes.fromhex(literal['target_bytes'])[literal['target_offset']:literal['target_offset'] + 16]
        require(part(at, 16) == expected, 'image_literals', 'exact object literal payload')
        own(at, 16, 'literal')
        expected_text[site:site + 4] = patched
        literal_bindings.append({**literal, 'target_rva': target, 'target_file_offset': at,
                                 'displacement_file_offset': field, 'linked_displacement': displacement,
                                 'hex': expected.hex()})
    require(part(text_file, len(expected_text)) == expected_text, 'image_text', 'complete relocated object text bytes')
    require(all(value in (0, 0xcc) for value in part(text_section['raw_offset'] + len(expected_text),
            text_section['raw_size'] - len(expected_text))), 'image_padding', 'inert executable file padding')
    pr, ps = directories[3]['rva'], directories[3]['size']
    require(ps == 12 * len(object_runtime) and ps > 0, 'image_unwind', 'exact complete runtime entry count')
    pp, psection = mapped(pr, ps)
    require(psection['name'] == '.pdata' and pr == psection['rva'] and ps == psection['virtual_size'],
            'image_unwind', 'complete readonly runtime table')
    expected_runtime = dict(object_runtime)
    runtime, previous = [], 0
    for index in range(ps // 12):
        at = pp + index * 12
        begin, end, unwind = struct.unpack('<III', part(at, 12))
        relative = begin - text_rva
        require(previous <= begin < end and relative in expected_runtime, 'image_unwind', 'exact ordered object runtime starts')
        previous = end
        source = expected_runtime.pop(relative)
        require(end == text_rva + source['end'], 'image_unwind', 'exact object runtime range')
        mapped(begin, end - begin, True)
        raw = bytes.fromhex(source['bytes'])
        require(unwind % 4 == 0, 'image_unwind', 'aligned linked unwind')
        up, section = mapped(unwind, len(raw))
        require(section['name'] == '.rdata' and part(up, len(raw)) == raw, 'image_unwind', 'exact object unwind bytes')
        own(up, len(raw), 'unwind')
        name = next(name for name, value in coff['functions'].items() if value == relative)
        runtime.append({'name': name, 'begin_rva': begin, 'end_rva': end, 'unwind_rva': unwind,
                        'pdata_file_offset': at, 'unwind_file_offset': up, 'unwind_hex': raw.hex(),
                        'object_unwind_file_offset': source['physical'], 'stack_metadata_bound_to_object': True})
    require(not expected_runtime, 'image_unwind', 'all original runtime entries retained')
    def zero_unowned(begin, end, ranges):
        cursor = begin
        for first, last in sorted(ranges):
            require(begin <= first < last <= end and cursor <= first, 'image_metadata', 'disjoint complete metadata owners')
            require(not any(part(cursor, first - cursor)), 'image_metadata', 'zero unowned metadata bytes')
            cursor = last
        require(not any(part(cursor, end - cursor)), 'image_metadata', 'zero unowned metadata bytes')
    zero_unowned(ep, ep + es, export_owners)
    rdata = next(s for s in sections if s['name'] == '.rdata')
    zero_unowned(rdata['raw_offset'], rdata['raw_offset'] + rdata['raw_size'], [(left, right) for left, right, _ in owners])
    zero_unowned(psection['raw_offset'], psection['raw_offset'] + psection['raw_size'], [(pp, pp + ps)])
    return {'status': 'C092_LLVM_EVENT_IMAGE_ADMITTED', 'profile': profile, 'optimization': optimization,
            'image_sha256': sha_bytes(data), 'object_sha256': sha_bytes(obj), 'image_bytes': len(data),
            'listing_sha256': retained['listing']['sha256'],
            'source': retained['source'], 'retained_structural_report': retained['structural_report'],
            'retained_transfer': retained['transfer_certificate'], 'retained_event_pair': retained['event_pair'],
            'pe_offset': pe, 'optional_offset': optional, 'section_headers': sections, 'directory_rows': directories,
            'dll_name': dll_string, 'dll_name_file_offset': dll_at, 'export_directory_rva': er,
            'export_directory_bytes': es, 'exports': exports, 'text_rva': text_rva, 'text_file_offset': text_file,
            'text_bound_bytes': len(text['data']), 'whole_text_bound': True, 'text_fixups': len(literal_bindings),
            'literal_bindings': literal_bindings, 'runtime_functions': runtime,
            'metadata_owners': [{'file_offset': first, 'bytes': last - first, 'kind': kind} for first, last, kind in owners],
            'linked_image_admission': True, 'finite_canonical_only': True, 'fresh_model_calls': 0,
            'old_campaign_replays': 0, 'generated_DSP_executions': 0, 'host_executions': 0,
            'full_public_module_authority': False, 'external_alias_safety': False,
            'native_runner_authority': False, 'runtime_DSP_evidence': False}


def allocation_byte(unwind):
    data = bytes.fromhex(unwind)
    if len(data) < 4 or data[0] != 1:
        raise ControlConstructionError('version1 unwind selector')
    slots, index = data[2], 0
    while index < slots:
        at = 4 + index * 2
        if at + 2 > len(data):
            raise ControlConstructionError('unwind code selector extent')
        operation, info = data[at + 1] & 15, data[at + 1] >> 4
        if operation == 2:
            return at + 1, 0x10
        if operation == 1 and info in (0, 1):
            if index + (2 if info == 0 else 3) > slots:
                raise ControlConstructionError('large allocation selector extent')
            return at + 2, 1
        if operation != 0:
            raise ControlConstructionError('closed allocation selector operation')
        index += 1
    raise ControlConstructionError('event allocation selector absent')


def mutations(report, image):
    if type(image) is not bytes or report.get('status') != 'C092_LLVM_EVENT_IMAGE_ADMITTED' or report['image_sha256'] != sha_bytes(image):
        raise ControlConstructionError('actual positive report/image identity')
    rows = {item['name']: item for item in report['exports']}
    sections = {item['name']: item for item in report['section_headers']}
    runtime = {item['name']: item for item in report['runtime_functions']}
    result = []
    def changed(label, at, payload):
        if type(at) is not int or type(payload) is not bytes or not 0 <= at <= len(image) - len(payload) or image[at:at + len(payload)] == payload:
            raise ControlConstructionError('actual bounded changed bytes: ' + label)
        value = bytearray(image)
        value[at:at + len(payload)] = payload
        result.append({'label': label, 'image': bytes(value), **CONTROL_EXPECTATIONS[label]})
    changed('changed-query-code', rows['aud_query']['file_offset'], bytes([image[rows['aud_query']['file_offset']] ^ 1]))
    changed('query-events-export-alias', rows['aud_query_events']['eat_offset'], struct.pack('<I', rows['aud_query']['rva']))
    dll_rva = report['export_directory_rva'] + report['dll_name_file_offset'] - next(
        owner['file_offset'] for owner in report['metadata_owners'] if owner['kind'] == 'exports')
    changed('process-events-forwarder', rows['aud_process_events']['eat_offset'], struct.pack('<I', dll_rva))
    chosen = runtime['aud_query' if report['optimization'] == 0 else 'aud_process']
    changed('runtime-end', chosen['pdata_file_offset'] + 4, struct.pack('<I', chosen['end_rva'] + 1))
    chosen = runtime['aud_process_events']
    offset, mask = allocation_byte(chosen['unwind_hex'])
    at = chosen['unwind_file_offset'] + offset
    changed('event-unwind-allocation', at, bytes([image[at] ^ mask]))
    changed('writable-text', sections['.text']['header_offset'] + 36, struct.pack('<I', sections['.text']['flags'] | 0x80000000))
    changed('import-directory', report['directory_rows'][1]['file_offset'], struct.pack('<II', sections['.rdata']['rva'], 8))
    text = sections['.text']
    if text['raw_size'] <= text['virtual_size']:
        raise ControlConstructionError('existing executable file padding selector')
    changed('executable-padding', text['raw_offset'] + text['virtual_size'], b'\x90')
    result.append({'label': 'image-overlay', 'image': image + b'\0', **CONTROL_EXPECTATIONS['image-overlay']})
    if report['optimization'] == 3:
        if not report['literal_bindings']:
            raise ControlConstructionError('existing first REL32 literal selector')
        literal = report['literal_bindings'][0]
        changed('misaligned-literal', literal['displacement_file_offset'], struct.pack('<i', literal['linked_displacement'] + 1))
        at = literal['target_file_offset']
        changed('changed-literal-payload', at, bytes([image[at] ^ 1]))
    expected = [label for label, item in CONTROL_EXPECTATIONS.items() if report['optimization'] in item['optimizations']]
    if [item['label'] for item in result] != expected or len({item['image'] for item in result}) != len(expected):
        raise ControlConstructionError('exact distinct applicable control inventory')
    return result


def retained_bindings(inputs, frozen):
    module = metadata_module()
    roles = inputs['roles']
    records = {name: read(record) for name, record in roles.items() if Path(record['path']).suffix == '.json'}
    outer, child, certificate = (records[name] for name in ('c091_receipt', 'c091_child_receipt', 'c091_transfer'))
    previous = records['c091_inputs']
    need(all(previous[key] == inputs[key] for key in ('event_objects', 'canonical_sources', 'structural_reports')),
         'same exact C091 object/source/structural maps')
    need(outer['status'] == 'C091_RETAINED_FUNCTION_TRANSFER_TESTS_PASS' and
         outer['transfer']['receipt'] == roles['c091_child_receipt'] and outer['postcheck'] == roles['c091_postcheck'] and
         outer['source_freeze_sha256'] == roles['c091_source_freeze']['sha256'] and
         outer['source_review_sha256'] == roles['c091_source_review']['sha256'] and
         child['status'] == 'C091_RETAINED_FUNCTION_TRANSFER_PASS' and
         child['source_freeze_sha256'] == roles['c091_source_freeze']['sha256'] and
         child['inputs'] == roles['c091_inputs'] and
         child['artifacts']['TRANSFER_01.json'] == roles['c091_transfer']['sha256'] and
         child['transferred_functions'] == 48 and child['retained_report_bindings'] == 30 and
         child['ordinary_object_comparisons'] == 6 and child['transfer_controls'] == 7 and
         child['finite_named_export_qualification_complete'] is True and child['named_exports_per_profile'] == 10,
         'accepted data-only C091 transfer and source chain')
    need(records['c091_postcheck']['action_error'] is None and records['c091_postcheck']['errors'] == [] and
         records['c091_checkpoint']['commit'] == inputs['parent_commit'] == records['c091_checkpoint_postcheck']['commit'] and
         records['c091_checkpoint_postcheck']['status'] == 'PASS', 'closed passing C091 parent')
    need(all(child[key] is False for key in ('full_public_module_authority', 'external_alias_safety',
         'linked_image_admission', 'runtime_DSP_evidence')) and child['fresh_model_calls'] == 0 and
         child['old_campaign_replays'] == 0 and child['generated_DSP_executions'] == 0, 'retained finite limits unchanged')
    event_pair = child['separately_retained_event_pair']
    for record in (event_pair['receipt'], event_pair['selected_receipt']):
        need(frozen['sources'].get(record['path']) == record['sha256'], 'nested consumed C090 receipt frozen explicitly')
    event_receipt = read(event_pair['receipt'])
    selected = read(event_pair['selected_receipt'])
    need(event_receipt['status'] == 'C090_EVENT_SELECTED_SEMANTIC_TESTS_PASS' and
         selected['status'] == 'C090_EVENT_SELECTED_SEMANTICS_PASS' and
         event_receipt['semantics']['receipt'] == event_pair['selected_receipt'] and
         selected['selected_functions'] == ['aud_query_events', 'aud_process_events'] and
         selected['positive_profiles'] == 6 and selected['total_calls'] == 156 and
         selected['baseline_successful_frames'] == 30, 'separate accepted C090 event pair without replay')
    need(frozen['sources'].get(event_receipt['inputs']['path']) == event_receipt['inputs']['sha256'],
         'nested consumed C090 input authority frozen explicitly')
    event_inputs = read(event_receipt['inputs'])
    need(all(event_inputs[key] == inputs[key] for key in ('event_objects', 'canonical_sources', 'structural_reports')),
         'same exact C090 selected event object identities')
    current, structural = module.role_map(inputs['event_objects']), module.role_map(inputs['structural_reports'])
    canonical = {row['profile']: row['source'] for row in inputs['canonical_sources']}
    need(set(canonical) == set(module.PROFILES) and len(inputs['canonical_sources']) == 3, 'three canonical source roles')
    joined = {}
    for item in certificate['function_joins']:
        key = (item['profile'], item['optimization'], item['name'])
        need(key not in joined, 'unique48 retained function joins')
        joined[key] = item
    need(set(joined) == {(profile, opt, name) for profile, opt in ROLES for name in module.EXPORTS}, 'exact48 named retained qualifications')
    result = {}
    for role, row in current.items():
        for name in module.EXPORTS:
            item = joined[(*role, name)]
            need(item['current_object'] == row['object'] and item['structural_report'] == structural[role]['report'] and
                 item['canonical_source'] == canonical[role[0]] and item['same_bytes_and_environment'] is True,
                 'each exact named role joins current object/source/structure')
        result[role] = {'profile': role[0], 'optimization': role[1], 'object': row['object'], 'listing': row['listing'],
                        'source': canonical[role[0]], 'structural_report': structural[role]['report'],
                        'structural': read(structural[role]['report']), 'transfer_certificate': roles['c091_transfer'],
                        'event_pair': event_pair, 'retained_finite_named_qualification': True}
    return result


def write(path, data):
    path = ordinary(path)
    need(path.is_relative_to(OUTPUT), 'write only fresh admission output')
    path.parent.mkdir(parents=True, exist_ok=True)
    ordinary(path.parent)
    with path.open('xb') as destination:
        destination.write(data)


def save(path, value):
    data = (json.dumps(value, sort_keys=True, indent=2) + '\n').encode()
    need(len(data) <= CAP, 'small output metadata')
    write(path, data)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--inputs', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and os.name == 'nt' and
         Path(__file__).resolve() == SELF and args.inputs == INPUTS and args.output == OUTPUT, 'fixed isolated admission invocation')
    frozen = parsed(read_bytes(FREEZE))
    need(frozen['adapter_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(PARSER)) == PARSER_SHA == sha(PARSER) and
         frozen['sources'].get(str(INPUTS)) == INPUTS_SHA == sha(INPUTS) and
         frozen['control_expectations'] == CONTROL_EXPECTATIONS and frozen['expected_image_controls'] == 60,
         'frozen fixed source/intake and sixty controls')
    inputs = parsed(read_bytes(INPUTS, INPUTS_SHA))
    need(inputs['schema'] == 'C092-inputs-v1' and inputs['status'] == 'C092_LINK_IMAGE_INPUTS_READY' and
         inputs['expected_image_controls'] == 60 and inputs['expected_link_jobs'] == 6 and
         inputs['expected_offline_admission_jobs'] == 1 and inputs['expected_profiles'] == 6 and
         inputs['expected_exports'] == list(EXPORTS) and inputs['generated_DSP_executions'] == 0 and
         inputs['old_campaign_replay_authorized'] is False and inputs['host_execution_authorized'] is False,
         'finite offline linked-image intake')
    def authenticate(value):
        if isinstance(value, dict):
            if set(value) == {'path', 'sha256'}:
                need(frozen['sources'].get(value['path'], frozen['tools'].get(value['path'])) == value['sha256'], 'every consumed bound role frozen')
                if value['path'] != inputs['linker']['path']:
                    read_bound(value)
            else:
                for item in value.values():
                    authenticate(item)
        elif isinstance(value, list):
            for item in value:
                authenticate(item)
    authenticate(inputs)
    bindings = retained_bindings(inputs, frozen)
    need(not OUTPUT.exists(), 'exclusive fresh admission root')
    OUTPUT.mkdir(parents=True)
    positives, controls = [], []
    try:
        for role in sorted(ROLES):
            profile, opt = role
            binding = bindings[role]
            image_path = A / 'linked' / (profile + '-' + str(opt)) / 'wrapper.dll'
            image = read_bytes(image_path)
            obj, listing = read_bound(binding['object']), read_bound(binding['listing']).decode('utf-8')
            report = inspect(image, obj, listing, profile, opt, binding)
            save(OUTPUT / (profile + '-O' + str(opt) + '-positive.json'), report)
            positives.append(report)
            for mutant in mutations(report, image):
                label = mutant['label']
                stem = OUTPUT / (profile + '-O' + str(opt) + '-' + label)
                write(stem.with_suffix('.dll'), mutant['image'])
                diagnostic = None
                try:
                    inspect(mutant['image'], obj, listing, profile, opt, binding)
                except ImageRefusal as error:
                    diagnostic = {'profile': profile, 'optimization': opt, 'label': label,
                                  'stage': error.stage, 'reason': error.reason, 'details': error.details,
                                  'changed_image_sha256': sha_bytes(mutant['image']), 'original_image_sha256': sha_bytes(image)}
                    save(stem.with_suffix('.json'), diagnostic)
                need(diagnostic is not None and diagnostic['stage'] == mutant['stage'] and diagnostic['reason'] == mutant['reason'],
                     'exact typed intended image-control cause: ' + label)
                controls.append(diagnostic)
        need(len(positives) == 6 and len(controls) == 60 and sum(len(row['exports']) for row in positives) == 60 and
             sum(len(row['runtime_functions']) for row in positives) == 36 and
             sum(row['text_fixups'] for row in positives) == 17 and
             sum(row['text_bound_bytes'] for row in positives) == 19963, 'exact finite image totals')
        save(OUTPUT / 'CONTROLS_01.json', controls)
        artifacts = {path.relative_to(OUTPUT).as_posix(): sha(path) for path in OUTPUT.rglob('*') if path.is_file()}
        save(OUTPUT / 'RECEIPT_01.json', {'status': 'C092_LLVM_EVENT_LINKED_IMAGE_ADMISSION_PASS',
             'inputs': {'path': str(INPUTS), 'sha256': INPUTS_SHA}, 'source_freeze_sha256': sha(FREEZE),
             'adapter_sha256': sha(SELF), 'dependencies': dependencies(), 'control_expectations': CONTROL_EXPECTATIONS,
             'positive_profiles': 6, 'image_controls': 60, 'exported_functions': 60, 'runtime_entries': 36,
             'literal_fixups': 17, 'whole_text_bound_bytes': 19963, 'fresh_model_calls': 0, 'old_campaign_replays': 0,
             'generated_DSP_executions': 0, 'host_executions': 0, 'linked_image_admission': True,
             'full_public_module_authority': False, 'external_alias_safety': False, 'native_runner_authority': False,
             'runtime_DSP_evidence': False, 'artifacts': artifacts})
    except BaseException:
        save(OUTPUT / 'FAILED_01.json', {'error': traceback.format_exc(), 'unchanged_retry_authorized': False,
             'fresh_model_calls': 0, 'generated_DSP_executions': 0, 'host_executions': 0})
        raise
    print('C092 six LLVM event images and sixty typed image controls passed; no model, host or DSP execution')


if __name__ == '__main__':
    main()
