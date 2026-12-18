import argparse
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import re
import stat
import struct
import sys
import traceback

P = Path(__file__).resolve().parent.parent
SELF = P / 'scripts/c091_function_transfer.py'
FREEZE = P / 'docs/development/C091/SOURCE_FREEZE_01.json'
INPUTS = P / 'artifacts/development-C091/INPUTS_01.json'
OUTPUT = P / 'artifacts/checkpoint-C091-01/transfer'
INPUTS_SHA = 'fecc1779416eacba629f160f351c78ff3fea5a4597ecaea41ca8d087500b8080'
META_CAP, REPORT_CAP = 2 * 1024**2, 24 * 1024**2
PROFILES = ('incoming', 'computed', 'latched')
ROLES = {(profile, opt) for profile in PROFILES for opt in (0, 3)}
EXPORTS = ('aud_query', 'aud_prepare', 'aud_reset', 'aud_release', 'aud_set_param',
           'aud_process', 'aud_completion_info_v1', 'aud_completion_read_v1')
EVENTS = ('aud_query_events', 'aud_process_events')
FAMILIES = {
    'C040': (('aud_completion_read_v1',), 'C040_FINITE_READ_CONTRACT_ACCEPTED'),
    'C041': (('aud_query', 'aud_completion_info_v1'), 'C041_FINITE_STATIC_QUERY_CONTRACT_ACCEPTED'),
    'C042': (('aud_reset', 'aud_release'), 'C042_FINITE_LIFECYCLE_CONTRACT_ACCEPTED'),
    'C043': (('aud_prepare', 'aud_set_param'), 'C043_FINITE_PREPARE_PARAMETER_CONTRACT_ACCEPTED'),
    'C046': (('aud_process',), 'C046_FINITE_SYNTHETIC_PRIVATE_FRAME_ACCEPTED')}
CANONICAL = {
    'incoming': '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980',
    'computed': 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9',
    'latched': 'd52c6dc166a1e21411d39b0b9dfdb1b22155059cd570e74d34aee712fdd5b411'}
CONTROL_EXPECTATIONS = {
    'code-word': {'stage': 'function_bytes', 'reason': 'named executable bytes differ'},
    'literal-environment': {'stage': 'literal_binding', 'reason': 'literal section permissions'},
    'unwind-allocation': {'stage': 'unwind_binding', 'reason': 'normalized unwind differs'},
    'branch-domain': {'stage': 'branch_binding', 'reason': 'direct branch outside named function'},
    'canonical-role': {'stage': 'canonical_role', 'reason': 'canonical source role differs'},
    'acceptance-validation': {'stage': 'retained_provenance', 'reason': 'acceptance validation SHA differs'},
    'validation-report': {'stage': 'retained_provenance', 'reason': 'selected audit binding differs'}}
ROW = re.compile(r'^\s*([0-9a-f]+):\s+((?:[0-9a-f]{2}\s+)+)(\S+)(?:\s+(.*))?$', re.I)


class PrerequisiteError(ValueError):
    pass


class TransferRefusal(ValueError):
    def __init__(self, stage, reason, **details):
        self.stage, self.reason, self.details = stage, reason, details
        super().__init__(stage + ': ' + reason)


def need(condition, reason):
    if not condition:
        raise PrerequisiteError(reason)


def check(condition, stage, reason, **details):
    if not condition:
        raise TransferRefusal(stage, reason, **details)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def safe_path(path):
    path = Path(path)
    need(path.is_absolute(), 'absolute physical path')
    for part in path.parts[1:]:
        need(part not in ('', '.', '..') and part[-1:] not in ('.', ' ') and
             not any(ord(c) < 32 or c in '<>:"/\\|?*' for c in part) and
             part.split('.')[0].upper() not in {'CON', 'PRN', 'AUX', 'NUL',
             *(f'COM{i}' for i in range(1, 10)), *(f'LPT{i}' for i in range(1, 10))},
             'unambiguous Windows path component')
    for item in (path, *path.parents):
        if item.exists():
            info = item.lstat()
            need(not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT, 'no reparse path')
    return path


def sha(path, cap=None):
    h = hashlib.sha256()
    total = 0
    with safe_path(path).open('rb') as source:
        while True:
            block = source.read(1024**2 if cap is None else min(1024**2, cap + 1 - total))
            if not block:
                break
            total += len(block)
            need(cap is None or total <= cap, 'bounded streaming hash read')
            h.update(block)
    return h.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read_bound(record, cap=META_CAP, size=None):
    need(type(record) is dict and set(record) == {'path', 'sha256'} and
         re.fullmatch('[0-9a-f]{64}', record['sha256']) is not None, 'bound record shape')
    path = safe_path(record['path'])
    before = path.stat().st_size
    need(before <= cap and (size is None or before == size), 'bounded declared file length')
    need(sha(path, cap) == record['sha256'], 'physical SHA before allocation and parse')
    with path.open('rb') as source:
        data = source.read(cap + 1)
    need(len(data) == before <= cap and digest(data) == record['sha256'], 'bounded read identity')
    return data


def no_duplicate_keys(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, 'no duplicate JSON key')
        result[key] = value
    return result


def parse_json(data):
    try:
        return json.loads(data, object_pairs_hook=no_duplicate_keys)
    except (UnicodeError, json.JSONDecodeError) as error:
        raise PrerequisiteError('valid authenticated JSON') from error


def read_json(record, cap=META_CAP, size=None):
    return parse_json(read_bound(record, cap, size))


def path_key(path, root=None):
    value = PureWindowsPath(path)
    need(value.is_absolute() or root is not None, 'relative binding has explicit worktree origin')
    if not value.is_absolute():
        need(not value.drive and all(part not in ('.', '..') for part in value.parts), 'safe relative binding')
        value = PureWindowsPath(root) / value
    return str(value).casefold()


def normalized_map(values, root=None):
    need(type(values) is dict, 'path hash map')
    result = {}
    for path, value in values.items():
        key = path_key(path, root)
        need(key not in result and re.fullmatch('[0-9a-f]{64}', value) is not None, 'no path aliases in hash map')
        result[key] = value
    return result


def role_map(rows):
    result = {}
    for row in rows:
        role = (row['profile'], row['optimization'])
        need(type(row['optimization']) is int and role in ROLES and role not in result, 'unique canonical finite role')
        result[role] = row
    need(set(result) == ROLES, 'exact six finite roles')
    return result


def canonical_role(profile, source_sha):
    check(profile in CANONICAL and source_sha == CANONICAL[profile], 'canonical_role',
          'canonical source role differs', profile=profile, actual=source_sha)


def retained_chain(family, acceptance, validation, validation_sha, ordinary, canonical):
    exports, status = FAMILIES[family['family']]
    check(tuple(family['exports']) == exports and acceptance['status'] == status,
          'retained_provenance', 'retained family export or acceptance differs')
    check(acceptance['receipt_sha256'] == validation_sha, 'retained_provenance', 'acceptance validation SHA differs')
    root = Path(family['source']['path']).parent.parent
    sources = normalized_map(validation['source_hashes'], root)
    artifacts = normalized_map(validation['artifact_hashes'], root)
    inputs = normalized_map(validation['input_hashes'])
    check(sources.get(path_key(family['source']['path'])) == family['source']['sha256'],
          'retained_provenance', 'auditor source binding differs')
    for profile, record in canonical.items():
        logical = root / 'docs/development/C035/fixtures' / (profile + '.aud')
        check(sources.get(path_key(logical)) == record['sha256'] == CANONICAL[profile],
              'canonical_role', 'canonical source role differs', profile=profile)
    for row in family['reports']:
        record = row['report']
        check(artifacts.get(path_key(record['path'])) == record['sha256'],
              'retained_provenance', 'selected audit binding differs', path=record['path'])
    for row in ordinary.values():
        for key in ('object', 'listing'):
            record = row[key]
            check(inputs.get(path_key(record['path'])) == record['sha256'],
                  'retained_provenance', 'ordinary object or listing binding differs', path=record['path'])
    for item in (acceptance, validation):
        need(item.get('native_execution', False) is False and item.get('linked_image', False) is False and
             item.get('native_executions', 0) == 0 and item.get('linked_images', 0) == 0,
             'retained evidence has no native or linked authority')


def parse_coff(data):
    need(20 <= len(data) <= META_CAP, 'small COFF object')
    machine, count = struct.unpack_from('<HH', data)
    symbol_offset, symbol_count = struct.unpack_from('<II', data, 8)
    need(machine == 0x8664 and 1 <= count <= 32 and struct.unpack_from('<H', data, 16)[0] == 0 and
         symbol_count <= 4096 and 20 + 40 * count <= len(data), 'AMD64 ordinary COFF header')
    strings = symbol_offset + 18 * symbol_count
    need(strings + 4 <= len(data), 'COFF string table extent')
    string_size = struct.unpack_from('<I', data, strings)[0]
    need(4 <= string_size and strings + string_size <= len(data), 'COFF string table size')
    def string(offset):
        need(4 <= offset < string_size, 'COFF long name offset')
        end = data.find(b'\0', strings + offset, strings + string_size)
        need(end >= 0, 'COFF name terminator')
        return data[strings + offset:end].decode('ascii')
    sections = []
    for index in range(count):
        at = 20 + index * 40
        name = data[at:at + 8].split(b'\0', 1)[0].decode('ascii')
        if name.startswith('/'):
            name = string(int(name[1:]))
        size, raw, reloc = struct.unpack_from('<III', data, at + 16)
        number = struct.unpack_from('<H', data, at + 32)[0]
        flags = struct.unpack_from('<I', data, at + 36)[0]
        need(raw + size <= len(data) and reloc + number * 10 <= len(data), 'section raw and relocation extents')
        sections.append({'name': name, 'data': data[raw:raw + size], 'raw': raw, 'header': at,
                         'flags': flags, 'relocations': [struct.unpack_from('<IIH', data, reloc + n * 10)
                                                        for n in range(number)]})
    symbols, index = {}, 0
    while index < symbol_count:
        at = symbol_offset + index * 18
        short = data[at:at + 8]
        name = string(struct.unpack_from('<I', short, 4)[0]) if short[:4] == b'\0' * 4 else short.split(b'\0', 1)[0].decode('ascii')
        value, section, kind, storage, aux = struct.unpack_from('<IhHBB', data, at + 8)
        need(index + aux < symbol_count, 'symbol auxiliary extent')
        symbols[index] = {'name': name, 'value': value, 'section': section, 'kind': kind, 'storage': storage}
        index += 1 + aux
    texts = [n + 1 for n, s in enumerate(sections) if s['name'] == '.text']
    need(len(texts) == 1, 'one text section')
    text_index = texts[0]
    functions = {}
    for symbol in symbols.values():
        if symbol['storage'] == 2 and symbol['kind'] == 0x20:
            need(symbol['section'] == text_index and symbol['name'] not in functions, 'unique text function symbol')
            functions[symbol['name']] = symbol['value']
    need(set(functions) in (set(EXPORTS), set(EXPORTS + EVENTS)) and
         len(set(functions.values())) == len(functions), 'exact named function set')
    return {'data': data, 'sections': sections, 'symbols': symbols, 'functions': functions,
            'text_index': text_index, 'text': sections[text_index - 1]}


def listing_rows(coff, listing):
    rows = {}
    for line in listing.splitlines():
        match = ROW.match(line)
        if match:
            address = int(match[1], 16)
            raw = bytes.fromhex(match[2])
            need(address not in rows and raw and address + len(raw) <= len(coff['text']['data']) and
                 coff['text']['data'][address:address + len(raw)] == raw, 'listing binds actual text bytes')
            rows[address] = {'pc': address, 'raw': raw, 'mnemonic': match[3].lower(), 'args': match[4] or ''}
    need(rows, 'nonempty retained listing')
    return rows


def runtime_functions(coff):
    result = {}
    for section in coff['sections']:
        if section['name'] != '.pdata':
            continue
        need(len(section['data']) % 12 == 0, 'runtime function records')
        relocations = {at: (symbol, kind) for at, symbol, kind in section['relocations']}
        need(len(relocations) == len(section['relocations']) == len(section['data']) // 4, 'runtime relocation coverage')
        for offset in range(0, len(section['data']), 12):
            targets = []
            for at in (offset, offset + 4, offset + 8):
                symbol, kind = relocations[at]
                need(kind == 3 and symbol in coff['symbols'], 'ADDR32NB runtime relocation')
                target = coff['symbols'][symbol]
                value = target['value'] + struct.unpack_from('<I', section['data'], at)[0]
                targets.append((target['section'], value))
            begin, end, unwind = targets
            need(begin[0] == end[0] == coff['text_index'] and begin[1] < end[1] <= len(coff['text']['data']) and
                 begin[1] not in result and 1 <= unwind[0] <= len(coff['sections']), 'runtime text function domain')
            xd = coff['sections'][unwind[0] - 1]
            at = unwind[1]
            need(xd['name'] == '.xdata' and at + 4 <= len(xd['data']), 'unwind section and header')
            version, _, codes, frame = xd['data'][at:at + 4]
            length = (4 + codes * 2 + 3) & ~3
            need(version == 1 and frame == 0 and at + length <= len(xd['data']), 'simple version1 handler-free unwind')
            result[begin[1]] = {'end': end[1], 'bytes': xd['data'][at:at + length].hex(),
                                  'physical': xd['raw'] + at, 'length': length}
    return result


def function_record(coff, rows, name):
    begin = coff['functions'][name]
    following = [v for v in coff['functions'].values() if v > begin]
    limit = min(following) if following else len(coff['text']['data'])
    selected = [row for pc, row in sorted(rows.items()) if begin <= pc < limit]
    returns = [row for row in selected if row['mnemonic'] == 'ret']
    need(returns and all(row['raw'] == b'\xc3' for row in returns), 'bounded exact near returns')
    end = max(row['pc'] + len(row['raw']) for row in returns)
    selected = [row for row in selected if row['pc'] < end]
    cursor, branches = begin, []
    starts = {row['pc'] for row in selected}
    for row in selected:
        need(row['pc'] == cursor, 'complete contiguous named instruction bytes')
        cursor += len(row['raw'])
        raw, mnemonic, pc = row['raw'], row['mnemonic'], row['pc']
        check(not mnemonic.startswith('call') and mnemonic not in ('syscall', 'sysenter', 'int'),
              'branch_binding', 'unbound external code dependency')
        if mnemonic.startswith('j'):
            if len(raw) == 2 and (raw[0] == 0xeb or 0x70 <= raw[0] <= 0x7f):
                displacement = struct.unpack_from('<b', raw, 1)[0]
            elif len(raw) == 5 and raw[0] == 0xe9:
                displacement = struct.unpack_from('<i', raw, 1)[0]
            elif len(raw) == 6 and raw[0] == 0x0f and 0x80 <= raw[1] <= 0x8f:
                displacement = struct.unpack_from('<i', raw, 2)[0]
            else:
                raise TransferRefusal('branch_binding', 'unbound indirect or unsupported branch')
            target = pc + len(raw) + displacement
            listed = re.match(r'0x([0-9a-f]+)(?:\s|$)', row['args'], re.I)
            check(listed is not None and int(listed[1], 16) == target, 'branch_binding', 'raw and listed branch target differ')
            check(begin <= target < end and target in starts, 'branch_binding', 'direct branch outside named function',
                  function=name, pc=pc, target=target, begin=begin, end=end)
            branches.append([pc - begin, raw[0:2].hex() if raw[0] == 0x0f else raw[:1].hex(), target - begin])
    need(cursor == end, 'named instruction coverage through final RET')
    literals = []
    for site, symbol_index, kind in coff['text']['relocations']:
        if not begin <= site < end:
            continue
        check(kind == 4 and site + 4 <= end and symbol_index in coff['symbols'], 'literal_binding', 'bound REL32 literal relocation')
        symbol = coff['symbols'][symbol_index]
        check(1 <= symbol['section'] <= len(coff['sections']) and symbol['section'] != coff['text_index'],
              'literal_binding', 'no external or code relocation target')
        section = coff['sections'][symbol['section'] - 1]
        flags = section['flags']
        check(flags & 0x40000000 and not flags & (0x80000000 | 0x20000000), 'literal_binding', 'literal section permissions')
        alignment_code = (flags >> 20) & 15
        alignment = 1 << (alignment_code - 1) if alignment_code else 0
        addend = struct.unpack_from('<i', coff['text']['data'], site)[0]
        target = symbol['value'] + addend
        containing = [row for row in selected if row['pc'] <= site and site + 4 <= row['pc'] + len(row['raw'])]
        check(len(containing) == 1 and 'rip' in containing[0]['args'], 'literal_binding', 'literal relocation has RIP-relative owner')
        width = 16 if 'xmmword ptr' in containing[0]['args'] else 4 if 'dword ptr' in containing[0]['args'] else 0
        check(width > 0 and alignment >= width and target >= 0 and target % width == 0 and
              target + width <= len(section['data']), 'literal_binding', 'literal target extent and alignment')
        literals.append({'site': site - begin, 'type': kind, 'addend': addend, 'symbol_value': symbol['value'],
                         'target_offset': target, 'target_section': section['name'], 'target_bytes': section['data'].hex(),
                         'flags': flags, 'alignment': alignment, 'width': width})
    runtime = runtime_functions(coff).get(begin)
    need(runtime is None or runtime['end'] == end, 'runtime domain matches named active code')
    return {'name': name, 'begin': begin, 'end': end, 'code': coff['text']['data'][begin:end].hex(),
            'branches': branches, 'literals': literals, 'unwind': None if runtime is None else runtime['bytes'],
            'runtime_length': None if runtime is None else runtime['end'] - begin, 'runtime': runtime,
            'instruction_rows': len(selected)}


def compare_function(original, current, name):
    check(original['code'] == current['code'], 'function_bytes', 'named executable bytes differ', function=name)
    check(original['branches'] == current['branches'], 'branch_binding', 'normalized branch domains differ', function=name)
    check(original['literals'] == current['literals'], 'literal_binding', 'normalized literal binding differs', function=name)
    check((original['unwind'], original['runtime_length']) == (current['unwind'], current['runtime_length']),
          'unwind_binding', 'normalized unwind differs', function=name)
    return {'name': name, 'original_begin': original['begin'], 'current_begin': current['begin'],
            'executable_bytes': len(bytes.fromhex(original['code'])), 'code_sha256': digest(bytes.fromhex(original['code'])),
            'instruction_rows': current['instruction_rows'], 'branch_domains': current['branches'],
            'literal_bindings': current['literals'], 'unwind_bytes': current['unwind'],
            'runtime_length': current['runtime_length'], 'same_bytes_and_environment': True}


def ir_function(ir, name):
    match = re.search(r'^define [^\n]*@' + re.escape(name) + r'\([^\n]*\{\n(.*?)^\}', ir, re.M | re.S)
    need(match is not None, 'retained IR named function')
    return match[0]


def descriptor(ir):
    text = ir_function(ir, 'aud_query')
    values = re.findall(r'store i32 (\d+), ptr %q(\d+), align 4', text)
    need(len(values) == 12 and [int(index) for _, index in values] == list(range(12)), 'exact query layout descriptor')
    return [int(value) for value, _ in values]


def report_summary(report):
    need(type(report['case_count']) is int and 0 < report['case_count'] <= 50000 and
         report['synthetic_execution'] is True and report['native_execution'] is False and
         report['linked_image'] is False and report['external_alias_safety'] is False and
         report.get('full_public_module_authority', report.get('public_module_authority')) is False,
         'retained finite report authority')
    if 'kinds' in report:
        need(sum(item['case_count'] for item in report['kinds'].values()) == report['case_count'] and
             all(len(item['case_results']) == item['case_count'] for item in report['kinds'].values()), 'retained case membership')
    else:
        need(len(report['case_results']) == report['case_count'], 'retained case membership')
    return {key: value for key, value in report.items() if not isinstance(value, (dict, list))}


def stored_descriptor(stores):
    need(type(stores) is list and 0 < len(stores) <= 12, 'bounded actual descriptor stores')
    base = stores[0]['address']
    need(type(base) is int and base % 4 == 0, 'actual descriptor aligned base')
    data = bytearray()
    for store in stores:
        address, width, value = (store[key] for key in ('address', 'width', 'value'))
        need(type(address) is int and type(width) is int and width in (4, 16) and
             type(value) is int and 0 <= value < 1 << (8 * width) and
             address == base + len(data) and len(data) + width <= 48,
             'ordered nonoverlapping bounded descriptor store bytes')
        data.extend(value.to_bytes(width, 'little'))
    need(len(data) == 48, 'complete actual descriptor byte coverage')
    return list(struct.unpack('<12I', data))


def selected_bindings(inputs):
    result = []
    for family in inputs['retained_families']:
        result.extend(family[key] for key in ('source', 'acceptance', 'validation'))
        result.extend(row['report'] for row in family['reports'])
    for row in inputs['ordinary_objects']:
        result.extend(row[key] for key in ('object', 'listing', 'c083_object', 'c083_ir', 'c084_compatibility'))
    need(len(result) == 75 and len({path_key(row['path']) for row in result}) == 75 and
         set(inputs['retained_file_sizes']) == {row['path'] for row in result} and
         sum(inputs['retained_file_sizes'].values()) == inputs['retained_total_bytes'] == 163318407,
         'exact selected75 inventory')
    return result


def transfer(inputs):
    ordinary, current, structural = (role_map(inputs[name]) for name in ('ordinary_objects', 'event_objects', 'structural_reports'))
    canonical = {row['profile']: row['source'] for row in inputs['canonical_sources']}
    need(set(canonical) == set(PROFILES) and len(inputs['canonical_sources']) == 3, 'three canonical source roles')
    for profile, record in canonical.items():
        canonical_role(profile, digest(read_bound(record)))
    need({family['family'] for family in inputs['retained_families']} == set(FAMILIES) and
         len(inputs['retained_families']) == 5, 'exact retained families')
    families, provenance, query_layouts = {}, [], {}
    for family in inputs['retained_families']:
        role_map(family['reports'])
        read_bound(family['source'])
        accepted, validated = (read_json(family[key]) for key in ('acceptance', 'validation'))
        retained_chain(family, accepted, validated, family['validation']['sha256'], ordinary, canonical)
        families[family['family']] = (family, accepted, validated)
        for row in family['reports']:
            record = row['report']
            report = read_json(record, REPORT_CAP, inputs['retained_file_sizes'][record['path']])
            summary = report_summary(report)
            if family['family'] == 'C046':
                need((report['mode'], report['optimization']) == (row['profile'], row['optimization']), 'process report role')
            if family['family'] == 'C041':
                successful = next((case for case in report['kinds']['query']['case_results'] if case['status'] == 0), None)
                need(successful is not None, 'retained query successful descriptor')
                query_layouts[(row['profile'], row['optimization'])] = stored_descriptor(successful['stores'])
            provenance.append({'family': family['family'], 'profile': row['profile'], 'optimization': row['optimization'],
                               'exports': family['exports'], 'acceptance': family['acceptance'], 'validation': family['validation'],
                               'auditor': family['source'], 'report': record, 'retained_observation': summary})
            del report
    joins, pairs, controls_context = [], [], {}
    for role in sorted(ROLES):
        old, event = ordinary[role], current[role]
        original_bytes = read_bound(old['object'])
        need(read_bound(old['c083_object']) == original_bytes and read_json(old['c084_compatibility']) ==
             {'ir_equal': True, 'object_equal': True}, 'retained ordinary whole-object compatibility')
        original, now = parse_coff(original_bytes), parse_coff(read_bound(event['object']))
        need(set(original['functions']) == set(EXPORTS) and set(now['functions']) == set(EXPORTS + EVENTS), 'ordinary8 event10 function inventories')
        old_listing, new_listing = (read_bound(record).decode('utf-8') for record in (old['listing'], event['listing']))
        old_rows, new_rows = listing_rows(original, old_listing), listing_rows(now, new_listing)
        old_ir, new_ir = (read_bound(record).decode('utf-8') for record in (old['c083_ir'], event['ir']))
        layout = descriptor(old_ir)
        check(layout == descriptor(new_ir) == query_layouts[role], 'canonical_role', 'canonical query layout differs')
        check(layout == [1, 48, 48 if role[0] == 'latched' else 44, 4, 2, 0, 1, 4096, 0, 0, 8000, 192000],
              'canonical_role', 'canonical finite layout differs')
        for name in ('aud_query', 'aud_prepare', 'aud_completion_info_v1'):
            check(ir_function(old_ir, name) == ir_function(new_ir, name), 'canonical_role', 'retained source layout IR differs', function=name)
        structural_report = read_json(structural[role]['report'])
        need((structural_report['profile'], structural_report['optimization']) == role and
             structural_report['object_sha256'] == event['object']['sha256'] and
             structural_report['listing_sha256'] == event['listing']['sha256'] and
             structural_report['function_count'] == 10 and structural_report['raw_instruction_binding'] is True and
             structural_report['structural_only'] is True, 'same retained current whole-text structural authority')
        by_name = {item['name']: item for item in structural_report['functions']}
        need(set(by_name) == set(EXPORTS + EVENTS) and len(structural_report['functions']) == 10, 'structural named inventory')
        for name in EXPORTS:
            left, right = function_record(original, old_rows, name), function_record(now, new_rows, name)
            need(by_name[name]['begin'] == right['begin'] and by_name[name]['end'] == right['end'], 'same admitted active function domain')
            proof = compare_function(left, right, name)
            family = next(family for family, (names, _) in FAMILIES.items() if name in names)
            report = next(item for item in provenance if item['family'] == family and
                          (item['profile'], item['optimization']) == role)
            joins.append({'profile': role[0], 'optimization': role[1], **proof, 'family': family,
                          'retained_report': report['report'], 'original_object': old['object'],
                          'current_object': event['object'], 'structural_report': structural[role]['report'],
                          'canonical_source': canonical[role[0]], 'public_descriptor': layout})
        pairs.append({'profile': role[0], 'optimization': role[1], 'original': old['object'],
                      'baseline': old['c083_object'], 'compatibility': old['c084_compatibility'],
                      'whole_ordinary_object_equal': True, 'structural_report': structural[role]['report']})
        if role in (('incoming', 0), ('incoming', 3)):
            controls_context[role[1]] = (original, now, old_rows, new_rows, old_listing, new_listing)
    need(len(joins) == 48 and len(provenance) == 30 and len(pairs) == 6, 'finite transfer counts')
    return {'function_joins': joins, 'retained_reports': provenance, 'ordinary_comparisons': pairs}, controls_context, families, canonical


def retained_events(inputs):
    roles = inputs['roles']
    receipt = read_json(roles['c090_receipt'])
    post = read_json(roles['c090_postcheck'])
    point = read_json(roles['c090_checkpoint'])
    final = read_json(roles['c090_checkpoint_postcheck'])
    need(receipt['status'] == 'C090_EVENT_SELECTED_SEMANTIC_TESTS_PASS' and
         receipt['postcheck'] == roles['c090_postcheck'] and post['action_error'] is None and post['errors'] == [] and
         point['commit'] == final['commit'] == inputs['parent_commit'] and
         final['status'] == 'C090_CHECKPOINT_POSTCHECK_PASS', 'accepted retained event phase and committed parent')
    semantics = receipt['semantics']
    need(semantics['positive_profiles'] == 6 and semantics['selected_functions'] == list(EVENTS) and
         semantics['baseline_calls'] == 144 and semantics['control_probe_calls'] == 12 and
         semantics['total_calls'] == 156 and semantics['baseline_successful_frames'] == 30 and
         semantics['selected_function_semantic_admission'] is True and semantics['all_export_semantic_admission'] is False,
         'separate finite event pair authority')
    child = read_json(semantics['receipt'])
    previous_inputs = read_json(receipt['inputs'])
    need(all(previous_inputs[key] == inputs[key] for key in ('event_objects', 'canonical_sources', 'structural_reports')),
         'same exact retained event object/source/structural role maps')
    need(child['status'] == 'C090_EVENT_SELECTED_SEMANTICS_PASS' and
         child['generated_DSP_executions'] == 0 and child['all_export_semantic_admission'] is False and
         child['linked_image_admission'] is False and child['runtime_DSP_evidence'] is False and
         child['inputs'] == receipt['inputs'] and
         all(child[key] == semantics[key] for key in ('positive_profiles', 'selected_functions', 'baseline_calls',
         'control_probe_calls', 'total_calls', 'baseline_successful_frames', 'aggregate_steps')) and
         child['source_freeze_sha256'] == receipt['source_freeze_sha256'] == roles['c090_source_freeze']['sha256'],
         'original event pair source and actual receipt join')
    return {'receipt': roles['c090_receipt'], 'selected_receipt': semantics['receipt'],
            'actual_review': roles['c090_actual_review'], 'checkpoint': roles['c090_checkpoint'],
            'selected_functions': list(EVENTS), 'retained_calls': 156, 'retained_baseline_successful_frames': 30,
            'replayed': False, 'all_export_semantic_admission': False}


def write(path, data):
    path = safe_path(path)
    need(path.is_relative_to(OUTPUT), 'current output only')
    path.parent.mkdir(parents=True, exist_ok=True)
    safe_path(path.parent)
    with path.open('xb') as destination:
        destination.write(data)


def save(path, value):
    data = (json.dumps(value, sort_keys=True, indent=2) + '\n').encode()
    need(len(data) <= META_CAP, 'small output metadata')
    write(path, data)


def changed_listing(coff, listing, changed, address=None, target=None):
    result = []
    for line in listing.splitlines():
        match = ROW.match(line)
        if match:
            pc = int(match[1], 16)
            raw = bytes.fromhex(match[2])
            new_raw = changed[coff['text']['raw'] + pc:coff['text']['raw'] + pc + len(raw)]
            args = match[4] or ''
            if pc == address and target is not None:
                args = '0x%x' % target
            line = ' %x: %s  %s %s' % (pc, new_raw.hex(' '), match[3], args)
        result.append(line)
    return '\n'.join(result) + '\n'


def controls(contexts, families, canonical, ordinary):
    original, current, old_rows, rows, _, listing = contexts[0]
    old_record = function_record(original, old_rows, 'aud_query')
    current_record = function_record(current, rows, 'aud_query')
    actions = {}
    code = bytearray(current['data'])
    first = rows[current_record['begin']]
    need(first['raw'][:1] == b'\x50', 'frozen code-word control first PUSH anchor')
    immediate = next(row for row in rows.values() if current_record['begin'] <= row['pc'] < current_record['end'] and
                     row['mnemonic'] == 'mov' and row['raw'] == b'\xb8\x01\x00\x00\x00')
    code[current['text']['raw'] + immediate['pc'] + len(immediate['raw']) - 1] ^= 1
    actions['code-word'] = (bytes(code), changed_listing(current, listing, code), 'aud_query', 'compare')
    unwind = bytearray(current['data'])
    runtime = current_record['runtime']
    need(runtime is not None and runtime['length'] >= 8 and unwind[runtime['physical'] + 5] & 15 == 2,
         'frozen small unwind-allocation control anchor')
    unwind[runtime['physical'] + 5] ^= 0x10
    actions['unwind-allocation'] = (bytes(unwind), listing, 'aud_query', 'compare')
    branch = bytearray(current['data'])
    candidate = next(row for row in rows.values() if current_record['begin'] <= row['pc'] < current_record['end'] and
                     len(row['raw']) == 2 and row['raw'][0] == 0x75)
    target = current_record['end']
    need(-128 <= target - candidate['pc'] - 2 <= 127, 'frozen short branch control extent')
    struct.pack_into('<b', branch, current['text']['raw'] + candidate['pc'] + 1, target - candidate['pc'] - 2)
    actions['branch-domain'] = (bytes(branch), changed_listing(current, listing, branch, candidate['pc'], target), 'aud_query', 'record')
    o3_original, o3_current, o3_old_rows, o3_rows, _, o3_listing = contexts[3]
    literal = bytearray(o3_current['data'])
    relocation = o3_current['text']['relocations'][0]
    symbol = o3_current['symbols'][relocation[1]]
    section = o3_current['sections'][symbol['section'] - 1]
    struct.pack_into('<I', literal, section['header'] + 36, section['flags'] | 0x80000000)
    actions['literal-environment'] = (bytes(literal), o3_listing, 'aud_query', 'record')
    results = []
    for label, expected in CONTROL_EXPECTATIONS.items():
        root = OUTPUT / 'controls' / label
        diagnostic = None
        if label in actions:
            raw, text, name, action = actions[label]
            write(root / 'changed.obj', raw)
            write(root / 'synthetic-listing.txt', text.encode())
            save(root / 'input.json', {'source': 'explicit byte change and synthetic listing, no tool execution', 'label': label,
                 'original_object_sha256': digest((o3_current if label == 'literal-environment' else current)['data']),
                 'changed_object_sha256': digest(raw), 'expected': expected})
            def invoke():
                coff = parse_coff(raw)
                value = function_record(coff, listing_rows(coff, text), name)
                if action == 'compare':
                    compare_function(old_record, value, name)
        elif label == 'canonical-role':
            value = {'profile': 'incoming', 'source_sha256': canonical['latched']['sha256']}
            save(root / 'changed.json', value)
            def invoke():
                canonical_role(value['profile'], value['source_sha256'])
        else:
            family, accepted, validated = families['C040']
            accepted, validated = json.loads(json.dumps(accepted)), json.loads(json.dumps(validated))
            if label == 'acceptance-validation':
                accepted['receipt_sha256'] = '0' * 64
                save(root / 'changed.json', accepted)
            else:
                record = family['reports'][0]['report']
                origin = Path(family['source']['path']).parent.parent
                key = next(key for key in validated['artifact_hashes'] if path_key(key, origin) == path_key(record['path']))
                validated['artifact_hashes'][key] = '0' * 64
                save(root / 'changed.json', validated)
            def invoke():
                retained_chain(family, accepted, validated, family['validation']['sha256'], ordinary, canonical)
        try:
            invoke()
        except TransferRefusal as error:
            diagnostic = {'label': label, 'stage': error.stage, 'reason': error.reason, 'details': error.details}
            save(root / 'diagnostic.json', diagnostic)
        need(diagnostic is not None and diagnostic['stage'] == expected['stage'] and diagnostic['reason'] == expected['reason'],
             'causal control refused at exact intended transfer predicate: ' + label)
        results.append(diagnostic)
    return results


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--inputs', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and os.name == 'nt' and
         Path(__file__).resolve() == SELF and args.inputs == INPUTS and args.output == OUTPUT, 'fixed isolated reader invocation')
    frozen = read_json(bound(FREEZE))
    need(frozen['reader_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(INPUTS)) == sha(INPUTS) == INPUTS_SHA and
         frozen['control_expectations'] == CONTROL_EXPECTATIONS and frozen['expected_transfer_controls'] == 7 and
         frozen['retained_report_json_cap_bytes'] == REPORT_CAP, 'frozen reader, intake, controls and report bound')
    inputs = read_json({'path': str(INPUTS), 'sha256': INPUTS_SHA})
    need(inputs['schema'] == 'C091-inputs-v1' and inputs['status'] == 'C091_RETAINED_TRANSFER_INPUTS_READY' and
         inputs['retained_report_json_cap_bytes'] == REPORT_CAP and inputs['old_campaign_replay_authorized'] is False and
         inputs['generated_DSP_executions'] == 0, 'data-only retained intake')
    records = selected_bindings(inputs)
    def authenticate(value):
        if isinstance(value, dict):
            if set(value) == {'path', 'sha256'}:
                need(frozen['sources'].get(value['path']) == value['sha256'], 'every consumed role frozen before reads')
            else:
                for item in value.values():
                    authenticate(item)
        elif isinstance(value, list):
            for item in value:
                authenticate(item)
    authenticate(inputs)
    for record in inputs['roles'].values():
        read_bound(record)
    for record in records:
        need(safe_path(record['path']).stat().st_size == inputs['retained_file_sizes'][record['path']] and
             sha(record['path'], REPORT_CAP) == record['sha256'], 'fresh selected75 SHA and exact length before report parsing')
    need(not OUTPUT.exists(), 'fresh exclusive transfer root')
    OUTPUT.mkdir(parents=True)
    try:
        evidence, context, families, canonical = transfer(inputs)
        events = retained_events(inputs)
        save(OUTPUT / 'TRANSFER_01.json', evidence)
        results = controls(context, families, canonical, role_map(inputs['ordinary_objects']))
        save(OUTPUT / 'CONTROLS_01.json', results)
        artifacts = {path.relative_to(OUTPUT).as_posix(): sha(path) for path in OUTPUT.rglob('*') if path.is_file()}
        receipt = {'status': 'C091_RETAINED_FUNCTION_TRANSFER_PASS', 'inputs': {'path': str(INPUTS), 'sha256': INPUTS_SHA},
                   'source_freeze_sha256': sha(FREEZE), 'reader_sha256': sha(SELF), 'artifacts': artifacts,
                   'transferred_functions': 48, 'retained_report_bindings': 30, 'ordinary_object_comparisons': 6,
                   'transfer_controls': len(results), 'control_expectations': CONTROL_EXPECTATIONS,
                   'fresh_model_calls': 0, 'old_campaign_replays': 0, 'generated_DSP_executions': 0,
                   'finite_named_export_qualification_complete': True, 'named_exports_per_profile': 10,
                   'transferred_exports': list(EXPORTS), 'separately_retained_event_pair': events,
                   'full_public_module_authority': False, 'external_alias_safety': False,
                   'linked_image_admission': False, 'runtime_DSP_evidence': False,
                   'unselected_validation_artifacts_revalidated': False, 'report_cap_bytes': REPORT_CAP,
                   'metadata_cap_bytes': META_CAP, 'selected_retained_files': len(records)}
        save(OUTPUT / 'RECEIPT_01.json', receipt)
    except BaseException:
        save(OUTPUT / 'FAILED_01.json', {'error': traceback.format_exc(), 'unchanged_retry_authorized': False,
             'fresh_model_calls': 0, 'old_campaign_replays': 0, 'generated_DSP_executions': 0})
        raise
    print('C091 transferred48 named retained finite functions with7 causal controls; no model or DSP execution')


if __name__ == '__main__':
    main()
