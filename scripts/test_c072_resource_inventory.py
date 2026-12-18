"""Finite composer controls; no filesystem reader or parent helper is replayed.

Root runs this module after pinning it, the pure composer and the retained JSON.
Synthetic row digests denote opaque provider observations, not measured files.
"""
import copy
import hashlib
import json
from pathlib import Path
import re
import unittest

import c072_resource_inventory as inventory


P = Path(__file__).resolve().parents[1]
RETAINED = P / 'artifacts/development-C071/FINAL_CHECK_01.json'
RETAINED_SHA256 = 'e78c3dec36cdb530cf078a7f9e357e521836e19972f31af9a2c7e0bc96ff4905'
PRIOR_ROLES = {
    'artifacts': 'artifacts/checkpoint-C070-01',
    'docs': 'docs/development/C070',
    'records': 'artifacts/development-C070',
    'c068_artifacts': 'artifacts/checkpoint-C068-02',
    'c068_failed_artifacts': 'artifacts/checkpoint-C068-01',
    'c068_docs': 'docs/development/C068',
    'c068_records': 'artifacts/development-C068',
    'c069_artifacts': 'artifacts/checkpoint-C069-01',
    'c069_docs': 'docs/development/C069',
    'c069_records': 'artifacts/development-C069',
    'c071_artifacts': 'artifacts/checkpoint-C071-01',
    'c071_docs': 'docs/development/C071',
    'c071_records': 'artifacts/development-C071',
}


def reference_digest(value):
    # Independent encoding of the documented canonical-ASCII JSON convention.
    encoded = json.dumps(value, sort_keys=True, separators=(',', ':'),
                         ensure_ascii=True).encode('ascii')
    return hashlib.sha256(encoded).hexdigest()


def row(path, *, files=1, size=9, entries=2, exists=True):
    return {'path': path, 'exists': exists, 'file_count': files,
            'file_bytes': size, 'entry_count': entries,
            'inventory_sha256': reference_digest(
                ['opaque-provider-observation', files, size, entries])}


def absent(path):
    return {'path': path, 'exists': False, 'file_count': 0,
            'file_bytes': 0, 'entry_count': 0,
            'inventory_sha256': reference_digest([])}


def reseal(part):
    """Keep damaged examples coherent enough to reach the intended guard."""
    part['inventory_sha256'] = reference_digest(part['roots'])
    for total, counter in (('total_file_count', 'file_count'),
                           ('total_file_bytes', 'file_bytes'),
                           ('total_entry_count', 'entry_count')):
        part[total] = sum(value[counter] for value in part['roots'].values())
    return part


def measured(rows):
    return reseal({'schema': 'C050-resource-inventory-v1',
                   'measurement': 'regular-file-length', 'roots': rows,
                   'file_contents_hashed': False,
                   'allocated_blocks_measured': False,
                   'peak_growth_measured': False})


def expected(part):
    return {role: value['path'] for role, value in part['roots'].items()}


class ResourceInventoryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        raw = RETAINED.read_bytes()
        if hashlib.sha256(raw).hexdigest() != RETAINED_SHA256:
            raise AssertionError('retained C071 final record physical SHA256')
        cls.prior = json.loads(raw)['resources']['aggregate']
        cls.prior_expected = {role: str(P / relative)
                              for role, relative in PRIOR_ROLES.items()}

    def reject(self, reason, components, roots):
        with self.assertRaisesRegex(
                ValueError, re.escape('bounded resource inventory: ' + reason)):
            inventory.compose(components, roots)

    def test_actual_thirteen_plus_three_exact_core_and_immutability(self):
        extra = measured({'new_records': row(r'C:\C072\records', files=2, size=19, entries=3),
                          'new_docs': row(r'C:\C072\docs', files=1, size=11, entries=1),
                          'new_output': absent(r'D:\C072\output')})
        components = {'retained': copy.deepcopy(self.prior), 'new': extra}
        roots = {**self.prior_expected, **expected(extra)}
        before = copy.deepcopy((components, roots))
        result = inventory.compose(components, roots)
        self.assertEqual(len(result['roots']), 16)
        self.assertEqual(result['component_root_counts'], [13, 3])
        self.assertEqual(result['total_file_count'], 1005)
        self.assertEqual(result['total_entry_count'], 1144)
        self.assertEqual(result['total_file_bytes'], 27092355)
        self.assertEqual(result['roots'], {**self.prior['roots'], **extra['roots']})
        self.assertEqual(result['inventory_sha256'], reference_digest(result['roots']))
        self.assertEqual((components, roots), before)

    def test_nested_reuse_cross_drive_and_sibling_prefixes(self):
        first = measured({'c': row(r'C:\owned\same'), 'd': row(r'D:\owned\same'),
                          'sibling': row(r'C:\owned\same_suffix')})
        own = inventory.compose({'first': first}, expected(first))
        later = measured({'later': absent(r'D:\elsewhere')})
        result = inventory.compose({'nested': own, 'later': later},
                                   {**expected(first), **expected(later)})
        self.assertEqual(result['schema'], 'MQ-bounded-resource-inventory-v1')
        self.assertEqual(result['component_root_counts'], [3, 1])
        self.assertEqual(result['roots'], {**first['roots'], **later['roots']})
        self.assertEqual(result['total_file_count'], 3)
        self.assertEqual(result['total_entry_count'], 6)
        self.assertEqual(result['inventory_sha256'], reference_digest(result['roots']))

    def test_reader_composition_and_component_bounds(self):
        forged_reader = copy.deepcopy(self.prior)
        forged_reader['schema'] = 'C050-resource-inventory-v1'
        self.reject('component root limit', {'forged_reader': forged_reader}, self.prior_expected)
        rows = {f'r{i:02}': absent(r'C:\limits\r' + str(i)) for i in range(32)}
        components = {f'part{i}': measured(dict(list(rows.items())[i * 8:(i + 1) * 8]))
                      for i in range(4)}
        roots = {role: value['path'] for role, value in rows.items()}
        self.assertEqual(len(inventory.compose(components, roots)['roots']), 32)
        self.reject('expected root count', components, {**roots, 'r32': r'C:\limits\r32'})
        nine = {f'part{i}': measured({f'r{i}': absent(r'C:\nine\r' + str(i))})
                for i in range(9)}
        self.reject('component count', nine,
                    {f'r{i}': r'C:\nine\r' + str(i) for i in range(9)})
        self.reject('component count', {}, {'a': r'C:\a'})

    def test_expected_roles_are_exact_complete_and_distinct(self):
        one = measured({'a': row(r'C:\a')})
        two = measured({'b': row(r'C:\b')})
        self.reject('complete expected ownership', {'one': one},
                    {'a': r'C:\a', 'b': r'C:\b'})
        self.reject('exact distinct expected role', {'one': one, 'two': two}, {'a': r'C:\a'})
        self.reject('exact distinct expected role', {'one': one, 'again': one}, expected(one))
        self.reject('case-insensitive expected role names', {'one': one},
                    {'a': r'C:\a', 'A': r'C:\b'})
        self.reject('case-insensitive component names', {'one': one, 'ONE': two},
                    {**expected(one), **expected(two)})
        changed = copy.deepcopy(one)
        changed['roots']['a']['path'] = r'C:\other'
        self.reject('expected root path', {'one': reseal(changed)}, expected(one))

    def test_paths_refuse_folded_alias_ancestors_and_invalid_components(self):
        one = measured({'a': row(r'C:\owned')})
        for second, reason in ((r'c:\OWNED', 'duplicate physical root'),
                               (r'C:\owned\child', 'ancestor-overlapping roots')):
            with self.subTest(second=second):
                two = measured({'b': row(second)})
                self.reject(reason, {'one': one, 'two': two},
                            {**expected(one), **expected(two)})
        for path, reason in (('C:\\bad\tname', 'path characters'),
                             ('C:\\bad\x01name', 'path characters'),
                             (r'C:/bad', 'path characters'),
                             (r'C:\bad\..\elsewhere', 'path components'),
                             ('C:\\bad\\tail.', 'path components'),
                             ('C:\\bad\\tail ', 'path components'),
                             (r'\\server\share\root', 'absolute drive path'),
                             ('relative', 'absolute drive path')):
            with self.subTest(path=repr(path)):
                part = measured({'a': row(path)})
                self.reject(reason, {'part': part}, expected(part))

    def test_coherent_digest_and_total_damage_reaches_its_guard(self):
        base = measured({'a': row(r'C:\digest')})
        damaged = copy.deepcopy(base)
        damaged['inventory_sha256'] = '0' * 64
        self.reject('component digest', {'bad': damaged}, expected(base))
        damaged = copy.deepcopy(base)
        damaged['roots']['a']['inventory_sha256'] = 'G' * 64
        self.reject('row inventory digest', {'bad': reseal(damaged)}, expected(base))
        for total in ('total_file_count', 'total_file_bytes', 'total_entry_count'):
            for value in (True, base[total] + 1):
                with self.subTest(total=total, value=value):
                    damaged = copy.deepcopy(base)
                    damaged[total] = value
                    self.reject('component total ' + total, {'bad': damaged}, expected(base))

    def test_exact_row_shapes_types_and_counter_relationships(self):
        base = measured({'a': row(r'C:\types')})
        changes = [('exists', 1, 'existence boolean'),
                   ('file_count', True, 'exact nonnegative counters'),
                   ('file_bytes', True, 'exact nonnegative counters'),
                   ('entry_count', True, 'exact nonnegative counters'),
                   ('file_bytes', -1, 'exact nonnegative counters'),
                   ('file_count', 3, 'file/entry relationship'),
                   ('file_count', 0, 'no bytes without files')]
        for field, value, reason in changes:
            with self.subTest(field=field, value=value):
                damaged = copy.deepcopy(base)
                damaged['roots']['a'][field] = value
                self.reject(reason, {'bad': reseal(damaged)}, expected(base))
        damaged = copy.deepcopy(base)
        damaged['roots']['a']['unmeasured_extra'] = 1
        self.reject('measured row shape', {'bad': reseal(damaged)}, expected(base))

    def test_measurement_and_composed_flags_are_typed_and_honest(self):
        base = measured({'a': row(r'C:\flags')})
        for flag in ('file_contents_hashed', 'allocated_blocks_measured', 'peak_growth_measured'):
            for value in (True, 0):
                with self.subTest(flag=flag, value=value):
                    damaged = copy.deepcopy(base)
                    damaged[flag] = value
                    self.reject('honest measurement flags', {'bad': damaged}, expected(base))
        for field, value, reason in (('schema', 'invented', 'known measured schema'),
                                     ('measurement', 'allocated-blocks', 'measurement units')):
            damaged = copy.deepcopy(base)
            damaged[field] = value
            self.reject(reason, {'bad': damaged}, expected(base))
        own = inventory.compose({'one': base}, expected(base))
        for field, value in (('observations_atomic', True), ('observations_atomic', 0),
                             ('cross_component_disjointness_checked', 1),
                             ('unchanged_reader_root_limit', True),
                             ('combined_entry_and_file_limit', True)):
            with self.subTest(field=field, value=value):
                damaged = copy.deepcopy(own)
                damaged[field] = value
                self.reject('composed observation limitations', {'bad': damaged}, expected(base))

    def test_absent_roots_require_zero_counts_and_empty_digest(self):
        base = measured({'a': absent(r'C:\absent')})
        self.assertFalse(inventory.compose({'empty': base}, expected(base))['roots']['a']['exists'])
        for patch in ({'entry_count': 1},
                      {'file_count': 1, 'file_bytes': 9, 'entry_count': 1},
                      {'inventory_sha256': '0' * 64}):
            with self.subTest(patch=patch):
                damaged = copy.deepcopy(base)
                damaged['roots']['a'].update(patch)
                self.reject('absent root counters', {'bad': reseal(damaged)}, expected(base))

    def test_global_file_and_entry_limits_apply_across_components(self):
        for files, entries in ((50000, 50000), (0, 50000)):
            first = measured({'a': row(r'C:\global\a', files=files, size=0, entries=entries)})
            second = measured({'b': row(r'C:\global\b', files=files, size=0, entries=entries)})
            roots = {**expected(first), **expected(second)}
            result = inventory.compose({'one': first, 'two': second}, roots)
            self.assertEqual(result['total_entry_count'], 100000)
            changed = copy.deepcopy(second)
            changed['roots']['b']['entry_count'] += 1
            if files:
                changed['roots']['b']['file_count'] += 1
            with self.subTest(files=files, entries=entries):
                self.reject('combined global limits',
                            {'one': first, 'two': reseal(changed)}, roots)
        huge = measured({'a': row(r'C:\global\huge', files=100001, size=0, entries=100001)})
        self.reject('component global limits', {'huge': huge}, expected(huge))

    def test_output_rows_and_authority_are_separate_from_provider_diagnostics(self):
        part = measured({'a': row(r'C:\copy')})
        part.update({'resource_sample_grants_execution_authority': True,
                     'reservation_created': True, 'diagnostics': {'untrusted': 'ignored'}})
        before = copy.deepcopy(part)
        result = inventory.compose({'provider': part}, expected(part))
        self.assertFalse(result['resource_sample_grants_execution_authority'])
        self.assertFalse(result['reservation_created'])
        self.assertFalse(result['observations_atomic'])
        self.assertFalse(result['file_contents_hashed'])
        self.assertFalse(result['allocated_blocks_measured'])
        self.assertFalse(result['peak_growth_measured'])
        self.assertEqual(result['unchanged_reader_root_limit'], 11)
        self.assertEqual(result['composition_root_limit'], 32)
        self.assertEqual(result['combined_entry_and_file_limit'], 100000)
        self.assertNotIn('diagnostics', result)
        result['roots']['a']['file_bytes'] = 123
        self.assertEqual(part, before)


if __name__ == '__main__':
    unittest.main()
