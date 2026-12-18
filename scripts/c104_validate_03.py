import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import sys
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
H, PD, A, B, T = (P / x for x in ('artifacts/development-C104', 'docs/development/C104',
    'artifacts/checkpoint-C104-01', 'artifacts/build-C104-01', 'artifacts/temp-C104-01'))
SELF, DELEGATE = P / 'scripts/c104_validate_03.py', P / 'scripts/c104_validate.py'
POLICY, FREEZE, REVIEW = (PD / x for x in ('RESOURCE_POLICY_03.json', 'RESOURCE_FREEZE_03.json', 'RESOURCE_SOURCE_REVIEW_03.md'))
DELEGATE_REVIEW = PD / 'SOURCE_REVIEW_01.md'
DELEGATE_SHA = '375814214402519e151e058d33564c08237f4f22b39632ba5bf4a848c1dd5ef4'
DELEGATE_REVIEW_SHA = 'e577358c0f3c2c4b4de83339805c6ab2210293056aad74a5d51b7a365b6dfc90'
POLICY_SHA = '10a26963029cbbc6d1fb13ef0993c88af9ce79e4f8c570f5952a4911c91c0651'
OLD_POLICY = PD / 'RESOURCE_POLICY_02.json'
OLD_POLICY_SHA = '12034cdf3e81f19f8a1f90ee296fad7bbce47f91fceedb39733437354039155d'
BUILD_SEAL = H / 'BUILD_CAPACITY_CURRENT_SEAL_03.json'
TEMP_SEAL = H / 'TEMPORARY_CAPACITY_CURRENT_SEAL_03.json'
CHECKOUT_INDEX = H / 'checkout-capacity-04/INDEX_04.json'
CREDIT, ORIGINAL_C, REQUIRED_C, REQUIRED_D = 21770676256, 103355619261, 81584943005, 4294967296
W = Path(r'C:\Users\profe\.codex\worktrees')
OLD_ROOTS = [W / 'c35/MusicalQCompiler/artifacts/build-C053-01', W / 'c35/MusicalQCompiler/artifacts/temp-C055-01',
    W / 'c057-native-completion-events/MusicalQCompiler/artifacts/temp-C057-01',
    W / 'c060-native-event-arithmetic/MusicalQCompiler/artifacts/temp-C060-01',
    W / 'c060-native-event-arithmetic-r2/MusicalQCompiler/artifacts/temp-C060-02',
    P / 'artifacts/temp-C064-01', P / 'artifacts/temp-C064-02']
BUILDS = [
    ('C053-success02', W / 'c35/MusicalQCompiler/artifacts/build-C053-02', 53, 5368709120, 74474714, 31, 14),
    ('C083', P / 'artifacts/build-C083-01', 83, 2147483648, 905047473, 296, 51),
    ('C085', P / 'artifacts/build-C085-01', 85, 67108864, 27857408, 2, 0),
    ('C097', P / 'artifacts/build-C097-01', 97, 2147483648, 930379848, 303, 52),
    ('C098', P / 'artifacts/build-C098-01', 98, 2147483648, 1020970139, 310, 53),
    ('C099', P / 'artifacts/build-C099-01', 99, 268435456, 36799488, 2, 0),
    ('C100', P / 'artifacts/build-C100-01', 100, 134217728, 22588928, 2, 0),
    ('C101', P / 'artifacts/build-C101-01', 101, 134217728, 93673608, 5, 0),
    ('C103', P / 'artifacts/build-C103-01', 103, 67108864, 22332928, 2, 0)]
TEMP_ERAS = list(range(83, 102)) + [103]
CHECKOUTS = {
    'C057': (57, 295747757, 2112, [
        (W / 'c057-native-completion-events/MusicalQCompiler', 'original_tracked_projection_only', False)]),
    'C060': (60, 593520700, 4262, [
        (W / 'c060-native-event-arithmetic/MusicalQCompiler', 'original_tracked_projection_plus_git_pointer', False),
        (W / 'c060-native-event-arithmetic-r2/MusicalQCompiler', 'original_tracked_projection_plus_git_pointer', False)]),
    'C064': (64, 599637249, 4350, [
        (W / 'c064-incoming-native-events/MusicalQCompiler', 'whole_current_checkout_saved_file_membership', True),
        (W / 'c064-incoming-native-events-r2/MusicalQCompiler', 'original_tracked_projection_plus_git_and_two_support_files', False)])}
EXTRA_OPERATIONAL = {
    P / 'scripts/c104_validate_02.py': 'd96733f1474404493a86399e2df7a610e3c89b2ba17535440ffa325bbf9bca47',
    P / 'scripts/toolchain_inventory.py': '639fa750a1bca7bd95f92c6cd5107214ee86fceb11c0d1a1d16c2caf7886a282',
    P / 'scripts/test_toolchain_inventory.py': '6a59c08f2c88f89b1efce7b00ad79fed4feb4e526be0e77d732bcbc4f61c4253'}
ROWS = [
    (83, 96288217021, 'free disk below unchanged inherited holds plus C083 additions'),
    (85, 96623761341, 'C085 actual free disk below inherited holds plus new three pools'),
    (86, 96757979069, 'C086 actual free disk below inherited holds plus output and temporary pools'),
    (87, 96892196797, 'C087 actual free disk below inherited holds plus output and temporary pools'),
    (88, 97026414525, 'C088 actual free disk below inherited holds plus output and temporary pools'),
    (89, 97160632253, 'C089 actual free disk below inherited holds plus output and temporary pools'),
    (90, 97294849981, 'C090 actual free disk below inherited holds plus output and temporary pools'),
    (91, 97429067709, 'C091 actual free disk below inherited holds plus output and temporary pools'),
    (92, 97563285437, 'C092 actual free disk below inherited holds plus output and temporary pools'),
    (93, 97697503165, 'C093 actual free disk below inherited holds plus output and temporary pools'),
    (94, 97715328957, 'C094 free disk below inherited holds plus new capture/temp capacity'),
    (95, 97749931965, 'C095 free disk below inherited holds plus32MiB output/1MiB temp'),
    (96, 97784534973, 'C096 free disk below inherited holds plus32MiB output/1MiB temp'),
    (97, 100066236349, 'C097 free disk below all old holds plus2GiB build/64MiB output/64MiB temp'),
    (98, 102347937725, 'C098 free disk below all old holds plus2GiB build/64MiB output/64MiB temp'),
    (99, 102750590909, 'C099 free disk below all old holds plus256MiB build/64MiB output/64MiB temp'),
    (100, 102951917501, 'C100 free disk below inherited holds plus128MiB build/32MiB output/32MiB temp'),
    (101, 103153244093, 'C101 free disk below retained holds plus128MiB build/32MiB output/32MiB temp'),
    (103, 103254955965, 'retained holds plus C102 metadata and C10364/16/16MiB'),
    (104, 103355619261, 'retained holds plus C104 additional96MiB')]
CHAIN = [104, 103, 101, 100, 99, 98, 97, 96, 95, 94, 94, 94, 93, 93, 92, 91, 90, 89, 88, 87, 86, 85, 83]


def need(value, reason):
    if not value:
        raise ValueError('C104 resource03 refused: ' + reason)


def ordinary(path, directory=False):
    path = Path(path)
    need(path.is_absolute(), 'absolute ordinary path')
    for item in (path, *path.parents):
        row = item.lstat()
        need(not stat.S_ISLNK(row.st_mode) and not row.st_file_attributes & 0x400, 'ordinary ancestor ' + str(item))
    row = path.lstat()
    need(stat.S_ISDIR(row.st_mode) if directory else stat.S_ISREG(row.st_mode), 'ordinary type ' + str(path))
    return row


def sha(path):
    ordinary(path)
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def pairs(rows):
    out = {}
    for key, value in rows:
        need(key not in out, 'duplicate JSON key')
        out[key] = value
    return out


def read_bytes(path):
    ordinary(path)
    need(Path(path).stat().st_size <= 2 * 1024**2, 'bounded metadata before allocation')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'bounded actual metadata read')
    return raw


def decode(raw):
    return json.loads(raw, object_pairs_hook=pairs,
        parse_constant=lambda value: need(False, 'nonfinite JSON token ' + value))


def read(path):
    return decode(read_bytes(path))


def read_authenticated(path, wanted):
    raw = read_bytes(path)
    need(hashlib.sha256(raw).hexdigest() == wanted, 'same authenticated metadata bytes before parsing')
    return decode(raw)


def save(path, value):
    raw = (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as out:
        out.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'bounded metadata prefix retained')


def exact(a, b):
    if type(a) is not type(b):
        return False
    if type(b) is dict:
        return a.keys() == b.keys() and all(exact(a[k], v) for k, v in b.items())
    if type(b) is list:
        return len(a) == len(b) and all(exact(x, y) for x, y in zip(a, b))
    return a == b


def relative(value):
    need(type(value) is str and 0 < len(value) <= 4096 and '\\' not in value, 'bounded slash-relative path')
    for part in value.split('/'):
        need(part not in ('', '.', '..') and not part.endswith(('.', ' ')) and
             not any(ord(c) < 32 or c in '<>:"|?*' for c in part), 'unambiguous relative component')
        stem = part.split('.', 1)[0].upper()
        need(stem not in {'CON', 'PRN', 'AUX', 'NUL', 'CONIN$', 'CONOUT$'} and
             stem not in {'COM' + c for c in '123456789\u00b9\u00b2\u00b3'} and
             stem not in {'LPT' + c for c in '123456789\u00b9\u00b2\u00b3'}, 'ordinary component name')
    return value


def extended(path):
    return Path('\\\\?\\' + str(path))


def metadata(row):
    return {'bytes': row.st_size, 'device': row.st_dev, 'inode': row.st_ino, 'mtime_ns': row.st_mtime_ns}


def walk_error(error):
    raise error


def strict_walk(root, absent=False):
    root = Path(root)
    try:
        ordinary(extended(root), True)
    except FileNotFoundError:
        need(absent, 'required retained root missing ' + str(root))
        return {'exists': False, 'files': {}, 'directories': [], 'bytes': 0, 'entries': 0}
    files, directories, aliases = {}, [], set()
    for folder, names, leaves in os.walk(extended(root), followlinks=False, onerror=walk_error):
        for name in sorted(names + leaves):
            path = Path(folder) / name
            row = path.lstat()
            rel = relative(path.relative_to(extended(root)).as_posix())
            need(rel.casefold() not in aliases and not stat.S_ISLNK(row.st_mode) and
                 not row.st_file_attributes & 0x400, 'ordinary unique strict member')
            aliases.add(rel.casefold())
            need(len(aliases) <= 100000, 'strict resource namespace bound')
            if name in names:
                need(stat.S_ISDIR(row.st_mode), 'strict directory type')
                directories.append(rel)
            else:
                need(stat.S_ISREG(row.st_mode), 'strict regular-file type')
                files[rel] = metadata(row)
    return {'exists': True, 'files': files, 'directories': sorted(directories),
        'bytes': sum(row['bytes'] for row in files.values()), 'entries': len(aliases)}


def temporary_cap(era):
    return 1048576 if era in (94, 95, 96) else 33554432 if era in (100, 101) else 16777216 if era == 103 else 67108864


def expected_groups():
    groups = []
    old = [('C053-failed-attempt01-build-and-temp', 53, 5368709120), ('C055-temp', 55, 1073741824),
        ('C057-temp', 57, 1073741824), ('C060-shared-temp', 60, 1073741824), ('C064-shared-temp', 64, 1073741824)]
    for name, era, cap in old:
        groups.append({'id': name, 'introduced_era': era, 'capacity_bytes': cap, 'retained_bytes': 0,
            'credit_bytes': cap, 'seal_path': str(OLD_POLICY)})
    for name, root, era, cap, total, files, dirs in BUILDS:
        groups.append({'id': name + '-build', 'introduced_era': era, 'capacity_bytes': cap, 'retained_bytes': total,
            'credit_bytes': cap - total, 'seal_path': str(BUILD_SEAL)})
    for era in TEMP_ERAS:
        cap = temporary_cap(era)
        groups.append({'id': 'C%03d-temporary' % era, 'introduced_era': era, 'capacity_bytes': cap,
            'retained_bytes': 0, 'credit_bytes': cap, 'seal_path': str(TEMP_SEAL)})
    for name, (era, total, count, roots) in CHECKOUTS.items():
        groups.append({'id': name + '-checkout', 'introduced_era': era, 'capacity_bytes': 1073741824,
            'retained_bytes': total, 'credit_bytes': 1073741824 - total,
            'seal_path': str(CHECKOUT_INDEX.parent / (name + '_CURRENT_04.json'))})
    return groups


def expected_predicates():
    groups = expected_groups()
    return [{'era': 'C%03d' % era, 'original_required_c_bytes': minimum,
        'credit_bytes': sum(row['credit_bytes'] for row in groups if row['introduced_era'] <= era),
        'required_c_bytes': minimum - sum(row['credit_bytes'] for row in groups if row['introduced_era'] <= era),
        'error': error} for era, minimum, error in ROWS]


def policy_check(policy):
    expected = {'schema': 'C104-prospective-resource-policy-v3', 'status': 'PROSPECTIVE_UNUSED_CAPACITY_RETIREMENT',
        'credit_bytes': CREDIT, 'original_required_c_bytes': ORIGINAL_C, 'required_c_bytes': REQUIRED_C,
        'required_d_bytes': REQUIRED_D, 'contingency_bytes': 68719476736, 'active_C104_capacity_bytes': 100663296,
        'remaining_percentage_floor': None, 'inherited_policy': {'path': str(OLD_POLICY), 'sha256': OLD_POLICY_SHA}}
    need(all(key in policy and exact(policy[key], value) for key, value in expected.items()), 'exact prospective accounting')
    need(all(policy[key] is False for key in ('physical_deletion_authorized', 'retired_roots_future_writes_authorized',
        'execution_authorized', 'old_results_relabelled', 'existing_caps_changed', 'previous_build_credit_reapplied')), 'unchanged authority boundaries')
    groups = policy['retirement_groups']
    need(type(groups) is list and len(groups) == 37 and all(type(row) is dict and type(row.get('id')) is str for row in groups) and
         len({row['id'] for row in groups}) == 37, 'unique thirty-seven groups')
    need(exact(sorted(groups, key=lambda x: x['id']), sorted(expected_groups(), key=lambda x: x['id'])) and
         sum(row['credit_bytes'] for row in groups) == CREDIT and
         sum(row['retained_bytes'] for row in groups) == 4623030240 and
         exact(policy['era_predicates'], expected_predicates()), 'exact group extents and chronological predicates')
    refs = policy['retention_seals']
    paths = {str(BUILD_SEAL), str(TEMP_SEAL), str(CHECKOUT_INDEX)} | {
        str(CHECKOUT_INDEX.parent / (name + '_CURRENT_04.json')) for name in CHECKOUTS}
    need(type(refs) is list and len(refs) == 6 and {row.get('path') for row in refs} == paths,
         'six exact retention metadata roles')
    for label, records, cap in [('seal', refs, 6), ('basis', policy['basis'], 128)]:
        need(type(records) is list and 1 <= len(records) <= cap, 'bounded ' + label + ' identities')
        seen = set()
        for row in records:
            need(type(row) is dict and set(row) == {'path', 'sha256'} and type(row['path']) is str and
                 Path(row['path']).is_absolute() and row['path'].casefold() not in seen and
                 type(row['sha256']) is str and re.fullmatch('[0-9a-f]{64}', row['sha256']), 'unique explicit ' + label)
            seen.add(row['path'].casefold())


def sealed_members(row):
    need(type(row['files']) is dict and len(row['files']) <= 8192 and type(row['directories']) is list and
         row['directories'] == sorted(set(row['directories'])), 'bounded sealed file and directory map')
    names = list(row['files']) + row['directories']
    need(len({relative(name).casefold() for name in names}) == len(names), 'sealed names have no aliases')
    for file in row['files'].values():
        need(type(file) is dict and set(file) == {'bytes', 'sha256'} and type(file['bytes']) is int and
             0 <= file['bytes'] <= 1024**3 and type(file['sha256']) is str and
             re.fullmatch('[0-9a-f]{64}', file['sha256']), 'exact current content seal entry')


def catalog(context):
    policy, frozen = context['policy'], context['frozen']
    docs = {}
    for ref in policy['retention_seals']:
        need(frozen['additional_sources'].get(ref['path']) == ref['sha256'], 'pinned consumed retention seal')
        docs[ref['path']] = read_authenticated(ref['path'], ref['sha256'])
    result = []
    builds = docs[str(BUILD_SEAL)]
    need(builds['status'] == 'CURRENT_RETENTION_SEALED_NO_CREDIT_ADOPTED' and builds['file_count'] == 953 and
         builds['bytes'] == 3134124534 and builds['unused_capacity_candidate_bytes'] == 9348124170 and
         set(builds['roots']) == {str(row[1]) for row in BUILDS} and builds['execution_admission'] is False and
         builds['future_writes_authorized'] is False, 'nine complete current build seals')
    for name, root, era, cap, total, count, dirs in BUILDS:
        row = builds['roots'][str(root)]
        sealed_members(row)
        need((row['id'], row['cap_bytes'], row['bytes'], row['file_count'], row['directory_count']) ==
             (name, cap, total, count, dirs) and len(row['files']) == count and len(row['directories']) == dirs and
             sum(x['bytes'] for x in row['files'].values()) == total, 'literal build population ' + name)
        result.append({'root': root, 'whole': True, 'files': row['files'], 'directories': row['directories']})
    temps = docs[str(TEMP_SEAL)]
    need(temps['status'] == 'EMPTY_TEMPORARY_DOMAINS_SEALED_NO_CREDIT_ADOPTED' and temps['pool_count'] == 20 and
         temps['unused_capacity_candidate_bytes'] == 1026555904 and len(temps['roots']) == 20 and
         temps['credit_adopted'] == 0 and temps['execution_admission'] is False and temps['future_writes_authorized'] is False,
         'twenty current empty temporary seals')
    expected_temps = {'C%03d-temporary' % era: era for era in TEMP_ERAS}
    need({row['id'] for row in temps['roots']} == set(expected_temps), 'exact temporary group identities')
    for row in temps['roots']:
        era = expected_temps[row['id']]
        root = P / ('artifacts/temp-C%03d-01' % era)
        need(row['path'] == str(root) and row['introduced_era'] == era and row['cap_bytes'] == temporary_cap(era) and
             row['bytes'] == 0 and row['files'] == {} and row['directories'] == [] and row['enumeration_errors_raise'] is True,
             'literal empty temporary namespace')
        authority = row['historical_authority']
        need(frozen['additional_sources'].get(authority['path']) == authority['sha256'], 'temporary historical authority pinned')
        result.append({'root': root, 'whole': True, 'files': {}, 'directories': []})
    index = docs[str(CHECKOUT_INDEX)]
    need(index['schema'] == 'C104-source-charged-checkout-current-retention-v4' and
         index['status'] == 'CURRENT_CHARGED_RETENTION_SEALED_NO_CREDIT_ADOPTED' and
         (index['file_count'], index['bytes'], index['unused_capacity_candidate_bytes'], index['credit_adopted_bytes']) ==
         (10724, 1488905706, 1732319766, 0) and set(index['groups']) == set(CHECKOUTS) and
         index['execution_admission'] is False and index['future_writes_authorized'] is False,
         'successful current three-group checkout04 authority')
    for authority in index['basis'].values():
        need(frozen['additional_sources'].get(authority['path']) == authority['sha256'], 'checkout declaration basis pinned')
    for name, (era, total, count, roots) in CHECKOUTS.items():
        path = CHECKOUT_INDEX.parent / (name + '_CURRENT_04.json')
        binding = index['groups'][name]
        need(binding['path'] == str(path) and binding['sha256'] == sha(path), 'index to exact checkout seal')
        group = docs[str(path)]
        need((group['id'], group['cap_bytes'], group['bytes'], group['file_count']) == (name, 1073741824, total, count) and
             group['status'] == 'CURRENT_CHARGED_RETENTION_SEALED_NO_CREDIT_ADOPTED' and
             group['historical_content_identity_asserted'] is False and
             set(group['roots']) == {str(row[0]) for row in roots}, 'exact charged checkout population')
        actual_count = actual_total = 0
        for root, selection, whole in roots:
            row = group['roots'][str(root)]
            sealed_members(row)
            need(row['selection'] == selection and row['whole_root_namespace_asserted'] is whole and
                 row['unselected_paths_inventoried_or_credited'] is False and
                 row['same_namespace_and_metadata_before_after'] is True, 'whole versus projection boundary')
            actual_count += len(row['files'])
            actual_total += sum(file['bytes'] for file in row['files'].values())
            result.append({'root': root, 'whole': whole, 'files': row['files'], 'directories': row['directories']})
        need((actual_count, actual_total) == (count, total), 'exact shared checkout aggregate')
    for i, root in enumerate(OLD_ROOTS):
        result.append({'root': root, 'whole': True, 'files': {}, 'directories': ['temp'] if i == 0 else []})
    need(len(result) == 41 and len({str(row['root']).casefold() for row in result}) == 41,
         'exact distinct full/projection retention domains')
    return result


def projection(row):
    root = row['root']
    ordinary(extended(root), True)
    directories = set()
    for name in row['files']:
        parent = Path(name).parent
        while parent != Path('.'):
            directories.add(parent.as_posix())
            parent = parent.parent
    need(sorted(directories) == row['directories'], 'exact selected-file ancestor namespace')
    for name in directories:
        ordinary(extended(root / name), True)
    files = {}
    for name in row['files']:
        item = extended(root / name).lstat()
        need(stat.S_ISREG(item.st_mode) and not stat.S_ISLNK(item.st_mode) and not item.st_file_attributes & 0x400,
             'ordinary selected projection file')
        files[name] = metadata(item)
    return {'exists': True, 'files': files, 'directories': sorted(directories),
        'bytes': sum(file['bytes'] for file in files.values()), 'entries': len(files) + len(directories)}


def content_hash(path, expected):
    need(expected['bytes'] <= 1024**3, 'bounded retained individual file')
    digest, observed = hashlib.sha256(), 0
    with extended(path).open('rb') as source:
        need(metadata(os.fstat(source.fileno())) == expected, 'same retained opened identity')
        while data := source.read(min(1024**2, expected['bytes'] - observed + 1)):
            observed += len(data)
            need(observed <= expected['bytes'], 'bounded retained extent')
            digest.update(data)
        need(metadata(os.fstat(source.fileno())) == expected and observed == expected['bytes'], 'same retained final identity')
    return digest.hexdigest()


def retention_check(context, full=False, cache=None):
    cache = {} if cache is None else cache
    records, before = catalog(context), {}
    for row in records:
        root = str(row['root'])
        state = strict_walk(row['root']) if row['whole'] else projection(row)
        need(set(state['files']) == set(row['files']) and state['directories'] == row['directories'] and
             all(state['files'][name]['bytes'] == file['bytes'] for name, file in row['files'].items()),
             'exact sealed current namespace/lengths ' + root)
        before[root] = state
        if row['whole']:
            cache[root] = state
    verified = context.get('_verified_retention_metadata')
    if verified is not None:
        need(before == verified, 'same-process verified retained identities and metadata remain unchanged')
    hashed = total = 0
    if full and verified is None:
        for row in records:
            state = before[str(row['root'])]
            for name, file in row['files'].items():
                need(content_hash(row['root'] / name, state['files'][name]) == file['sha256'], 'current retained content seal')
                hashed += 1
                total += file['bytes']
        for row in records:
            after = strict_walk(row['root']) if row['whole'] else projection(row)
            need(after == before[str(row['root'])], 'same complete or selected metadata after full content checks')
        context['_verified_retention_metadata'] = before
    return {'domains': len(records), 'complete_content_checked': full, 'files_hashed': hashed,
        'bytes_hashed': total, 'projection_is_not_whole_checkout_authority': True,
        'same_process_previously_hashed_content_reused': verified is not None,
        'content_reuse_scope': 'Only this operational process, unchanged namespace/device/inode/size/mtime. No protection against malicious same-identity timestamp restoration is claimed.',
        'enumeration_errors_raise': True, 'future_writes_authorized': False}


def authority_check(context):
    need(context['freeze_record'] == bound(FREEZE) and context['review_record'] == bound(REVIEW), 'unchanged successor authority')
    need(bound(POLICY) == context['frozen']['policy'] and sha(POLICY) == POLICY_SHA and
         sha(OLD_POLICY) == OLD_POLICY_SHA, 'unchanged exact prospective and inherited policies')
    policy_check(context['policy'])
    seen = set()
    for path, digest in context['frozen']['additional_sources'].items():
        need(Path(path).is_absolute() and path.casefold() not in seen and re.fullmatch('[0-9a-f]{64}', digest), 'unique absolute successor source')
        seen.add(path.casefold())
        need(sha(path) == digest, 'successor physical source ' + path)
    for record in context['policy']['basis'] + context['policy']['retention_seals'] + [context['policy']['inherited_policy']]:
        need(context['frozen']['additional_sources'].get(record['path']) == record['sha256'] == sha(record['path']), 'every consumed policy role pinned')
    for path, digest in EXTRA_OPERATIONAL.items():
        need(context['frozen']['additional_sources'].get(str(path)) == digest == sha(path), 'preserved operational source charge')
    return {'additional_sources': len(seen), 'basis_files': len(context['policy']['basis']),
        'retention_seals': len(context['policy']['retention_seals']), 'policy': bound(POLICY)}


def load_definition(path, wanted, name):
    raw = read_bytes(path)
    need(hashlib.sha256(raw).hexdigest() == wanted, 'exact definition bytes before normal module import')
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    exec(compile(raw, str(path), 'exec', dont_inherit=True), module.__dict__)
    return module


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         Path(__file__).resolve() == SELF, 'fixed isolated Windows successor')
    need(re.fullmatch('[0-9a-f]{64}', review_sha), 'accepted successor review digest shape')
    review_raw, freeze_raw = read_bytes(REVIEW), read_bytes(FREEZE)
    need(hashlib.sha256(review_raw).hexdigest() == review_sha, 'exact accepted successor review bytes')
    freeze_record = {'path': str(FREEZE), 'sha256': hashlib.sha256(freeze_raw).hexdigest()}
    frozen, text = decode(freeze_raw), review_raw.decode('utf-8')
    need('Status: C104_RESOURCE_SUCCESSOR_ACCEPTED' in text and freeze_record['sha256'] in text and
         frozen['schema'] == 'C104-resource-successor-freeze-v3' and frozen['status'] == 'SOURCE_FROZEN_NOT_EXECUTED' and
         frozen['execution_authorized'] is False, 'accepted frozen plan without execution permission')
    need(type(frozen['expected_reset']) is int and frozen['expected_reset'] == 1793382055 and
         frozen['remaining_percentage_floor'] is None and exact(frozen['expected_commands'], {'build': 1, 'emit': 1, 'artifacts': 7}) and
         all(frozen[key] is False for key in ('generated_DSP_execution_authorized', 'old_campaign_replay_authorized',
             'unchanged_retry_authorized', 'retired_roots_future_writes_authorized')), 'exact reset counts and scope')
    need(frozen['runner'] == bound(SELF) and frozen['delegate'] == bound(DELEGATE) and sha(DELEGATE) == DELEGATE_SHA and
         frozen['delegate_review'] == bound(DELEGATE_REVIEW) and sha(DELEGATE_REVIEW) == DELEGATE_REVIEW_SHA and
         frozen['policy'] == bound(POLICY) and sha(POLICY) == POLICY_SHA, 'fixed definitions and authority before import')
    context = {'frozen': frozen, 'policy': read_authenticated(POLICY, POLICY_SHA), 'freeze_record': freeze_record,
        'review_record': {'path': str(REVIEW), 'sha256': review_sha}}
    for record in [frozen[key] for key in ('runner', 'delegate', 'delegate_review', 'policy')]:
        need(frozen['additional_sources'].get(record['path']) == record['sha256'], 'consumed successor role pinned')
    authority_check(context)
    catalog(context)
    delegate = load_definition(DELEGATE, DELEGATE_SHA, '_c104_original_definitions_for_resource03')
    context.update(delegate=delegate, inherited=delegate.admission(DELEGATE_REVIEW_SHA))
    return context


def source_check(context, full=True):
    own = authority_check(context)
    old = context['delegate'].source_check(context['inherited'], full)
    frozen = context['inherited']['inherited']['frozen']
    namespaces = frozen['source_namespaces']
    need(len(namespaces) == 4, 'exact four current compiler namespace roots')
    for root, names in namespaces.items():
        state = strict_walk(Path(root))
        need(sorted(state['files']) == names, 'complete raising source namespace walk ' + root)
    retained = retention_check(context, full)
    return {'definition_epoch': bound(DELEGATE), 'unchanged_definition_sources': old, 'successor': own,
        'strict_source_namespaces': len(namespaces), 'retention': retained, 'operational_launcher': bound(SELF), 'project_semantic_calls': 0}


def qualify_resource_sample(raw, policy):
    policy_check(policy)
    rules = {minimum: (era, error) for era, minimum, error in ROWS}
    minima = {era: minimum for era, minimum, error in ROWS}
    revised = {int(row['era'][1:]): row for row in policy['era_predicates']}
    nodes, node = [], raw
    for depth in range(32):
        need(type(node) is dict and type(node.get('required_c_bytes')) is int and node['required_c_bytes'] in rules and
             type(node.get('required_d_bytes')) is int and node['required_d_bytes'] == REQUIRED_D and
             type(node.get('errors')) is list and all(type(x) is str for x in node['errors']), 'exact local resource schema')
        nodes.append(node)
        children = [key for key in node if key.startswith('inherited_C')]
        need(len(children) <= 1, 'one resource ancestry edge')
        if not children:
            break
        node = node[children[0]]
    else:
        need(False, 'bounded resource ancestry')
    need([row['required_c_bytes'] for row in nodes] == [minima[era] for era in CHAIN], 'exact twenty-three resource nodes')
    actual = nodes[-1]
    free_c, free_d = actual.get('free_c_bytes'), actual.get('free_d_bytes')
    need(type(free_c) is type(free_d) is int and free_c >= 0 and free_d >= 0, 'actual unchanged free byte observations')
    known = {error for era, minimum, error in ROWS}
    qualified, verdicts = [], []
    if free_d < REQUIRED_D:
        qualified.append('unchanged actual D free-space requirement failed')
    for i, local in enumerate(nodes):
        child = nodes[i + 1] if i + 1 < len(nodes) else None
        prior = child['errors'] if child else []
        need(local['errors'][:len(prior)] == prior, 'preserved cumulative error prefix')
        own = local['errors'][len(prior):]
        minimum = local['required_c_bytes']
        era, disk_error = rules[minimum]
        if child is None or child['required_c_bytes'] != minimum:
            old_failure = free_c < minimum or free_d < REQUIRED_D
            need(own.count(disk_error) == int(old_failure), 'old local OR(C,D) flag matches actual era observation')
            need(not any(error in known and error != disk_error for error in own), 'no foreign era disk flag')
            target = revised[era]
            if free_c < target['required_c_bytes']:
                qualified.append('C%03d actual C free bytes below prospective %d' % (era, target['required_c_bytes']))
            verdicts.append({'era': 'C%03d' % era, 'original_required_c_bytes': minimum,
                'credit_bytes_for_era': target['credit_bytes'], 'prospective_required_c_bytes': target['required_c_bytes'],
                'raw_disk_error_present': old_failure, 'actual_c_bytes': free_c, 'actual_d_bytes': free_d,
                'prospective_C_eligible': free_c >= target['required_c_bytes'], 'unchanged_D_eligible': free_d >= REQUIRED_D})
            qualified.extend(error for error in own if error != disk_error)
        else:
            need(not any(error in known for error in own), 'recovery does not own another disk predicate')
            qualified.extend(own)
    return {'raw_definition_resources': raw, 'raw_definition_errors': list(raw['errors']), 'credit_bytes': CREDIT,
        'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'era_verdicts': verdicts,
        'actual_free_c_bytes': free_c, 'actual_free_d_bytes': free_d, 'errors': qualified,
        'raw_observations_or_errors_modified': False, 'new_percentage_floor': None}


def strict_resource_walk(raw, cache):
    inventories = []
    def visit(value, depth=0):
        need(depth <= 64, 'bounded supplementary raw-resource schema traversal')
        if type(value) is dict:
            if 'path' in value and any(key in value for key in ('files', 'entries', 'nested_stream_overflows')):
                need(all(key in value for key in ('path', 'files', 'entries', 'bytes', 'nested_stream_overflows')) and
                     type(value['files']) is type(value['entries']) is type(value['bytes']) is int and
                     0 <= value['files'] <= value['entries'] <= 100000 and value['bytes'] >= 0 and
                     type(value['nested_stream_overflows']) is list, 'complete known raw inventory schema')
                inventories.append(value)
            for child in value.values():
                if type(child) in (dict, list):
                    visit(child, depth + 1)
        elif type(value) is list:
            for child in value:
                if type(child) in (dict, list):
                    visit(child, depth + 1)
    visit(raw)
    need(1 <= len(inventories) <= 256, 'bounded declared raw inventory domains')
    current, summaries, aliases = {str(root) for root in (H, PD, A, B, T)}, {}, {}
    for row in inventories:
        root = row['path']
        vanished = row.get('vanished_during_nonatomic_sample', 0)
        need(type(root) is str and Path(root).is_absolute() and type(vanished) is int and vanished == 0,
             'no dropped resource members or foreign paths')
        need(root.casefold() not in aliases or aliases[root.casefold()] == root, 'no raw resource-root aliases')
        aliases[root.casefold()] = root
        if root not in cache:
            cache[root] = strict_walk(Path(root), absent=root in {str(A), str(B), str(T)})
        state = cache[root]
        if root not in current:
            need((len(state['files']), state['entries'], state['bytes']) == (row['files'], row['entries'], row['bytes']),
                 'complete strict retained inventory agrees with raw sample ' + root)
        overflows = [name for name, file in state['files'].items() if name.endswith(('.stdout.bin', '.stderr.bin')) and file['bytes'] > 2 * 1024**2]
        need(not overflows, 'strict nested stream cap')
        summaries[root] = {'files': len(state['files']), 'entries': state['entries'], 'bytes': state['bytes'],
            'exists': state['exists'], 'enumeration_errors_raise': True}
    for root in (H, PD, A, B, T):
        need(str(root) in summaries, 'current C104 pool participates in strict observation')
    return summaries


def resources(context, windows, job=None, include_git=False):
    physical = authority_check(context)
    raw = context['delegate'].resources(context['inherited'], windows, job, include_git)
    try:
        result = qualify_resource_sample(raw, context['policy'])
    except BaseException:
        result = {'raw_definition_resources': raw, 'raw_definition_errors': list(raw.get('errors', [])),
            'errors': list(raw.get('errors', [])) + ['prospective resource transformation refused'],
            'transformation_error': traceback.format_exc(), 'raw_observations_or_errors_modified': False}
    try:
        cache = {}
        result['retention'] = retention_check(context, False, cache)
        result['strict_inventory'] = strict_resource_walk(raw, cache)
        strict = result['strict_inventory']
        operational = SELF.stat().st_size + sum(path.stat().st_size for path in EXTRA_OPERATIONAL)
        total = sum(strict[str(root)]['bytes'] for root in (H, PD, A)) + DELEGATE.stat().st_size + operational
        caps = context['delegate'].POLICY
        need(total <= caps['output_cap_bytes'] and strict[str(B)]['bytes'] <= caps['build_cap_bytes'] and
             strict[str(T)]['bytes'] <= caps['temporary_cap_bytes'], 'strict current pool caps including all operational sources')
        result.update(output_total_bytes=total, output_cap_bytes=caps['output_cap_bytes'],
            operational_launcher_and_retained_metadata_sources_bytes=operational,
            strict_observations_are_nonatomic_not_OS_quotas=True)
    except BaseException:
        result['errors'].append('strict supplementary retention/resource traversal refused')
        result['strict_traversal_error'] = traceback.format_exc()
    result.update(successor_physical_authority=physical, resource_policy=bound(POLICY))
    return result


def provenance(context):
    return {'runner': bound(DELEGATE), 'definition_epoch': bound(DELEGATE), 'operational_launcher': bound(SELF),
        'resource_policy': bound(POLICY), 'resource_source_freeze': bound(FREEZE), 'resource_source_review': bound(REVIEW),
        'source_freeze': context['inherited']['source_freeze'], 'inputs': context['inherited']['frozen']['inputs']}


def predecessor(context, phase):
    if phase == 'build':
        return
    old = 'build' if phase == 'emit' else 'emit'
    receipt_path, post_path, attempt_path = A / old / 'RECEIPT_01.json', H / (old.upper() + '_POSTCHECK_01.json'), H / (old.upper() + '_ATTEMPT_01.json')
    receipt, post, attempt = read(receipt_path), read(post_path), read(attempt_path)
    for value in (receipt, post, attempt):
        need(all(value.get(key) == expected for key, expected in provenance(context).items()), 'same launcher policy and epoch in predecessor')
    need(post['action_error'] is None and post['errors'] == [] and post['receipt'] == bound(receipt_path), 'clean accepted predecessor postcheck')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', choices=('build', 'emit', 'artifacts'), required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual usage context')
    context = admission(args.source_review_sha256)
    delegate, old = context['delegate'], context['inherited']
    old['usage_context'] = bound(args.usage_context)
    api = old['job_api']
    windows = api.Windows()
    usage = old['inherited']['inherited']['parent'].Usage(api, args.usage_context)
    phase = args.phase.upper()
    save(H / (phase + '_ATTEMPT_01.json'), {**provenance(context), 'phase': args.phase,
        'usage_context': old['usage_context'], 'unchanged_retry_authorized': False})
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (args.phase + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    def invoke(argv, stem, dependencies):
        def check():
            observed = source_check(context, False)
            for record in dependencies:
                need(bound(record['path']) == record, 'accepted artifact input before job')
            return {'source': observed, 'actual_artifact_inputs': dependencies}
        executable = {'path': argv[0], 'sha256': old['frozen']['tools'][argv[0]]} if argv[0] in old['frozen']['tools'] else bound(B / 'c104_internal_llvm_emission.exe')
        raw, result = old['helper'].command(api, windows, usage, argv, env, stem, executable, check, resource_provider)
        for record in dependencies:
            need(bound(record['path']) == record, 'same accepted artifact input after job')
        return raw, result
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['usage_before'] = usage.check()
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        predecessor(context, args.phase)
        env = delegate.environment(old)
        need(exact(env, old['frozen']['environment']), 'unchanged frozen explicit environment')
        outcome = {'build': delegate.build, 'emit': delegate.emit, 'artifacts': delegate.artifacts}[args.phase](old, invoke, env)
        outcome.update(**provenance(context), runtime_admission=False, reference_ticks=0, host_calls=0, generated_DSP_executions=0, benchmarks=0)
        if args.phase != 'build':
            before = 'build' if args.phase == 'emit' else 'emit'
            outcome.update(predecessor_receipt=bound(A / before / 'RECEIPT_01.json'), predecessor_postcheck=bound(H / (before.upper() + '_POSTCHECK_01.json')))
        save(receipt, outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / (phase + '_FAILED_01.json'), {**provenance(context), 'action_error': error, 'completed_outcome': outcome, 'generated_DSP_executions': 0})
    finally:
        for label, action in [('source', lambda: source_check(context)), ('resources', lambda: resource_provider('postcheck')), ('usage', usage.check)]:
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        save(H / (phase + '_POSTCHECK_01.json'), {**provenance(context), 'action_error': error, 'errors': errors, 'checks': checks,
            'receipt': bound(receipt) if receipt.exists() else None, 'generated_DSP_executions': 0})
    need(error is None and not errors and outcome is not None, 'phase and full final checks passed')
    print('C104 resource03 ' + args.phase + ' PASS; static construction only; no generated DSP executed')


if __name__ == '__main__':
    main()
