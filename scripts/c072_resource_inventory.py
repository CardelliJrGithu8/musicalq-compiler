"""Compose bounded measured inventories without invoking or relaxing readers.

This module is pure: no filesystem, process, environment or native API calls.
The caller supplies actual unchanged-reader observations and expected ownership.
Composition verifies their flat measured core, not physical files or the truth
of a measurement provider. Provider sources and fresh scans remain caller gates.
"""
import hashlib
import json
import ntpath

SCHEMA = 'MQ-bounded-resource-inventory-v1'
READER_SCHEMA = 'C050-resource-inventory-v1'
PRIOR_SCHEMA = 'C071-composed-resource-inventory-v1'
READER_ROOT_LIMIT = 11
ROOT_LIMIT = 32
COMPONENT_LIMIT = 8
FILE_LIMIT = ENTRY_LIMIT = 100000
COUNTERS = ('file_count', 'file_bytes', 'entry_count')
TOTALS = {'total_file_count': 'file_count', 'total_file_bytes': 'file_bytes',
          'total_entry_count': 'entry_count'}
ROW_KEYS = {'path', 'exists', *COUNTERS, 'inventory_sha256'}


def _need(condition, message):
    if not condition:
        raise ValueError('bounded resource inventory: ' + message)


def digest(value):
    """The unchanged reader's canonical ASCII JSON digest convention."""
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':'),
                                    ensure_ascii=True).encode('ascii')).hexdigest()


def _sha(value):
    return (type(value) is str and len(value) == 64
            and all(char in '0123456789abcdef' for char in value))


def _name(value):
    return type(value) is str and 1 <= len(value) <= 80 and not any(
        ord(char) < 32 for char in value)


def canonical(path):
    """Ordinary absolute Windows drive paths; resolve no physical ancestors."""
    _need(type(path) is str and bool(path), 'path string')
    _need(not any(ord(char) < 32 or char in '/"<>|?*' for char in path), 'path characters')
    drive, tail = ntpath.splitdrive(path)
    _need(len(drive) == 2 and drive[0].isascii() and drive[0].isalpha()
          and drive[1] == ':' and tail.startswith('\\'), 'absolute drive path')
    parts = tail[1:].split('\\')
    _need(all(part and part not in ('.', '..') and ':' not in part
              and not part.endswith(('.', ' ')) for part in parts), 'path components')
    return ntpath.normcase(ntpath.normpath(path))


def _disjoint(paths):
    _need(len(set(paths)) == len(paths), 'duplicate physical root')
    for index, first in enumerate(paths):
        for second in paths[index + 1:]:
            if ntpath.splitdrive(first)[0] != ntpath.splitdrive(second)[0]:
                continue
            _need(ntpath.commonpath((first, second)) not in (first, second),
                  'ancestor-overlapping roots')


def compose(components, expected_roots):
    """Validate and merge exact expected scopes with one global finite limit.

    C050 components retain the eleven-root per-reader limit. C071 and this
    composer's own non-atomic flat inventories can be composed again. Internal
    provider diagnostics are not promoted into additional measurement authority.
    Callers still enforce their byte caps and actual free-space requirements.
    """
    _need(type(components) is dict and 1 <= len(components) <= COMPONENT_LIMIT,
          'component count')
    _need(all(_name(name) for name in components), 'component names')
    _need(len({name.casefold() for name in components}) == len(components),
          'case-insensitive component names')
    _need(type(expected_roots) is dict and 1 <= len(expected_roots) <= ROOT_LIMIT,
          'expected root count')
    _need(all(_name(role) for role in expected_roots), 'expected role names')
    _need(len({role.casefold() for role in expected_roots}) == len(expected_roots),
          'case-insensitive expected role names')
    expected = {role: canonical(path) for role, path in expected_roots.items()}
    _disjoint(list(expected.values()))
    roots, summaries, folded_roles = {}, {}, set()
    for name, part in components.items():
        _need(type(part) is dict, 'component mapping')
        schema = part.get('schema')
        _need(schema in (READER_SCHEMA, PRIOR_SCHEMA, SCHEMA), 'known measured schema')
        _need(part.get('measurement') == 'regular-file-length', 'measurement units')
        _need(all(part.get(key) is False for key in
                  ('file_contents_hashed', 'allocated_blocks_measured', 'peak_growth_measured')),
              'honest measurement flags')
        rows = part.get('roots')
        limit = READER_ROOT_LIMIT if schema == READER_SCHEMA else ROOT_LIMIT
        _need(type(rows) is dict and 1 <= len(rows) <= limit, 'component root limit')
        if schema != READER_SCHEMA:
            _need(part.get('observations_atomic') is False
                  and part.get('cross_component_disjointness_checked') is True
                  and type(part.get('unchanged_reader_root_limit')) is int
                  and part['unchanged_reader_root_limit'] == READER_ROOT_LIMIT
                  and type(part.get('combined_entry_and_file_limit')) is int
                  and part['combined_entry_and_file_limit'] == FILE_LIMIT,
                  'composed observation limitations')
        _need(_sha(part.get('inventory_sha256'))
              and part['inventory_sha256'] == digest(rows), 'component digest')
        for role, row in rows.items():
            _need(_name(role) and role in expected and role.casefold() not in folded_roles,
                  'exact distinct expected role')
            _need(type(row) is dict and set(row) == ROW_KEYS, 'measured row shape')
            _need(canonical(row['path']) == expected[role], 'expected root path')
            _need(type(row['exists']) is bool, 'existence boolean')
            _need(all(type(row[key]) is int and row[key] >= 0 for key in COUNTERS),
                  'exact nonnegative counters')
            _need(row['file_count'] <= row['entry_count'], 'file/entry relationship')
            _need(row['file_count'] != 0 or row['file_bytes'] == 0,
                  'no bytes without files')
            _need(_sha(row['inventory_sha256']), 'row inventory digest')
            if not row['exists']:
                _need(all(row[key] == 0 for key in COUNTERS)
                      and row['inventory_sha256'] == digest([]), 'absent root counters')
            roots[role] = dict(row)
            folded_roles.add(role.casefold())
        for total, counter in TOTALS.items():
            _need(type(part.get(total)) is int and part[total] >= 0
                  and part[total] == sum(row[counter] for row in rows.values()),
                  'component total ' + total)
        _need(part['total_file_count'] <= FILE_LIMIT
              and part['total_entry_count'] <= ENTRY_LIMIT, 'component global limits')
        summaries[name] = {'schema': schema, 'root_count': len(rows),
                           'inventory_sha256': part['inventory_sha256'],
                           **{total: part[total] for total in TOTALS}}
    _need(set(roots) == set(expected), 'complete expected ownership')
    _disjoint([canonical(row['path']) for row in roots.values()])
    totals = {total: sum(row[counter] for row in roots.values())
              for total, counter in TOTALS.items()}
    _need(totals['total_file_count'] <= FILE_LIMIT
          and totals['total_entry_count'] <= ENTRY_LIMIT, 'combined global limits')
    return {'schema': SCHEMA, 'measurement': 'regular-file-length', 'roots': roots,
            'inventory_sha256': digest(roots), **totals, 'components': summaries,
            'component_root_counts': [summary['root_count'] for summary in summaries.values()],
            'unchanged_reader_root_limit': READER_ROOT_LIMIT, 'composition_root_limit': ROOT_LIMIT,
            'combined_entry_and_file_limit': FILE_LIMIT, 'file_contents_hashed': False,
            'allocated_blocks_measured': False, 'peak_growth_measured': False,
            'cross_component_disjointness_checked': True, 'observations_atomic': False,
            'resource_sample_grants_execution_authority': False, 'reservation_created': False}
