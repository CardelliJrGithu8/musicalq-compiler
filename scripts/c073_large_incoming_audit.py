"""C073 finite large-block/two-bank Incoming admission; no native execution.

Reuse the pinned C065 structural decoder and its unchanged instruction loop.
Construct new storage directly; never retarget an imported class or instance.
The old single-bank witness is a positive prerequisite only, never a control.
"""
from hashlib import sha256
import importlib
import importlib.util
from pathlib import Path
import sys

ROOT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
LEGACY_PATH = ROOT / 'scripts/c065_incoming_event_audit.py'
LEGACY_SHA256 = '0ff18d9311fba49bb17830706b95112b571432bf9d831cd0b369d434ddbf9084'
WITNESS_PATH = ROOT / 'scripts/c073_large_incoming_witness.py'
WITNESS_SHA256 = '7a26b5f27a57f0bc45f1c24acef5a690e22347216dc709336d22f319a61aa659'
SOURCE_SHA256 = '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980'
ORIGINAL_OBJECT_SHA256 = '3b541d9fa8ffd929101fc8dc5b06bfa5708a21febb2fe94a5f0c4d60317c3275'
CONTRACT_PATH = ROOT / 'docs/development/C073/LITERAL_CONTRACT_01.md'
CONTRACT_SHA256 = '9445b97157170cd1184c133d676a0190747d01c00ae705ca2415c9aa1cd9cdb0'
STATE_BANKS = (0x200000, 0x200038)
OUTPUT_WORDS = 4096
LIMITS = {'calls': 512, 'steps_per_call': 500000, 'steps_per_campaign': 5000000}
WITNESS_REFUSAL_PREFIX = 'finite large Incoming witness: '


def need(ok, message):
    if not ok:
        raise ValueError('C073 large Incoming admission refused: ' + message)


class DependencyError(ValueError):
    pass


class StructureError(ValueError):
    pass


class PrerequisiteError(ValueError):
    def __init__(self, error):
        self.diagnostics = getattr(error, 'diagnostics', None)
        super().__init__('C073 prerequisite refused: ' + str(error))


class InterpreterError(ValueError):
    """Storage, ISA, dependency and budget failures cannot credit a control."""


class WitnessError(ValueError):
    """Only an explicit new independent-witness assertion has this type."""
    stage = 'new_witness'

    def __init__(self, reason, interpreted_calls, interpreted_steps):
        self.reason = str(reason)
        self.interpreted_calls = interpreted_calls
        self.interpreted_steps = interpreted_steps
        self.observed_counters = {'interpreted_calls': interpreted_calls,
                                  'interpreted_steps': interpreted_steps}
        super().__init__(self.reason)


def normal_module(path, wanted):
    if not sys.dont_write_bytecode:
        raise DependencyError('C073 immutable dependencies require Python -B')
    path = Path(path)
    if sha256(path.read_bytes()).hexdigest() != wanted:
        raise DependencyError('C073 physical source pin: ' + str(path))
    name, previous = path.stem, list(sys.path)
    try:
        sys.path.insert(0, str(path.parent))
        if name in sys.modules and Path(sys.modules[name].__file__).resolve() != path.resolve():
            raise DependencyError('C073 cached source origin: ' + name)
        spec = importlib.util.find_spec(name)
        if spec is None or spec.origin is None or Path(spec.origin).resolve() != path.resolve():
            raise DependencyError('C073 normal source origin: ' + name)
        module = importlib.import_module(name)
        if Path(module.__file__).resolve() != path.resolve():
            raise DependencyError('C073 loaded source origin: ' + name)
        return module
    finally:
        sys.path[:] = previous


def dependencies():
    """Definition-only import closure; this does not run a proof or witness."""
    legacy = normal_module(LEGACY_PATH, LEGACY_SHA256)
    try:
        _, _, inherited = legacy.dependencies()
    except Exception as error:
        raise DependencyError('C073 inherited definition dependency: ' + str(error)) from error
    return legacy, {str(LEGACY_PATH): LEGACY_SHA256,
                    str(legacy.WITNESS_PATH): legacy.WITNESS_SHA256, **inherited}


def structure(object_bytes, listing):
    """Full C065 raw/listing/COFF/CFG/frame checks, without either witness."""
    legacy, _ = dependencies()
    try:
        return legacy.structure(object_bytes, listing)
    except Exception as error:
        raise StructureError('C073 structural prerequisite refused: ' + str(error)) from error


def machine_type(legacy, base):
    inherited = legacy.machine_type(base)

    class Machine(inherited):
        STATE_BANKS = STATE_BANKS
        OUTPUT_WORDS = OUTPUT_WORDS

        def __init__(self, rows, functions, aliases):
            # Deliberately do not construct a small machine then replace its maps.
            self.rows = {row['offset']: row for row in rows}
            self.functions = {row['name']: row for row in functions}
            self.aliases = aliases
            self.memory, self.regions = {}, []
            self.guards, self.slack_words = {}, {
                STATE_BANKS[0] + 44: 0xA5A50001,
                STATE_BANKS[1] + 44: 0xA5A50002,
            }
            arenas = (('state0', STATE_BANKS[0], 48, True),
                      ('state1', STATE_BANKS[1], 48, True),
                      ('output', self.OUTPUT, OUTPUT_WORDS * 4, True),
                      ('query', self.QUERY, 48, True),
                      ('report', self.REPORT, 24, True),
                      ('events', self.EVENTS, 49152, False))
            intervals = [(begin - 4, begin + size + 4) for _, begin, size, _ in arenas]
            intervals.append((self.STACK - 4096, self.STACK + 64))
            need(all(0 <= begin < end <= (1 << 64) for begin, end in intervals)
                 and all(end <= other_begin or other_end <= begin
                         for index, (begin, end) in enumerate(intervals)
                         for other_begin, other_end in intervals[index + 1:]),
                 'complete guarded arenas and stack are disjoint')
            for ordinal, (label, begin, size, writable) in enumerate(arenas):
                self.map(label + '-left-guard', begin - 4, 4, True)
                self.map(label, begin, size, writable)
                self.map(label + '-right-guard', begin + size, 4, True)
                for side, address in enumerate((begin - 4, begin + size)):
                    value = 0xC0731001 + ordinal * 2 + side
                    self.guards[address] = value
                    self.raw(address, 4, value)
            for address, value in self.slack_words.items():
                self.raw(address, 4, value)
            self.visited, self.read_sites, self.write_sites = set(), set(), set()
            self.call_count, self.instruction_steps, self.entry_mxcsr = 0, 0, 0x1F80
            self.case_records, self.frames = [], {}
            for name in ('aud_process', 'aud_process_events'):
                function = self.functions[name]
                selected = [row for row in rows if function['begin'] <= row['offset'] < function['end']
                            and row['mnemonic'] == 'movss' and row['operands'][0]['kind'] == 'mem'
                            and row['operands'][0]['base'] == 'rcx'
                            and row['operands'][0]['index'] is None
                            and row['operands'][0]['displacement'] == 4]
                need(len(selected) == 1, 'one Incoming scratch frame marker per process')
                preceding = [row for row in rows if row['offset'] + row['size'] == selected[0]['offset']]
                need(len(preceding) == 1 and preceding[0]['mnemonic'] == 'movss',
                     'complete preceding Incoming frame load')
                self.frames[name] = preceding[0]['offset']

    need(Machine.call is inherited.call, 'instruction-loop method is inherited unchanged')
    return Machine


def _new_evidence(object_bytes, listing, bundle=None):
    legacy, hashes = dependencies()
    base, numeric, _, sections, text, rows, functions = bundle or structure(object_bytes, listing)
    witness = normal_module(WITNESS_PATH, WITNESS_SHA256)
    machine = machine_type(legacy, base)(rows, functions, numeric.ALIASES)
    try:
        evidence = witness.run(machine)
    except ValueError as error:
        if str(error).startswith(WITNESS_REFUSAL_PREFIX):
            raise WitnessError(str(error), machine.call_count, machine.instruction_steps) from error
        raise InterpreterError('C073 non-witness failure (no control credit): ' + str(error)) from error
    need(type(evidence) is dict, 'independent large-block witness result')
    need(machine.call_count <= LIMITS['calls']
         and machine.instruction_steps <= LIMITS['steps_per_campaign'], 'new campaign counters')
    return {'object_sha256': sha256(object_bytes).hexdigest(), 'source_sha256': SOURCE_SHA256,
            'witness_source_sha256': WITNESS_SHA256, 'new_witness': evidence,
            'interpreted_calls': machine.call_count, 'interpreted_steps': machine.instruction_steps,
            'new_exercised_instruction_sites': len(machine.visited),
            'new_site_coverage_authority': False, 'limits': dict(LIMITS),
            'state_banks': list(STATE_BANKS), 'output_words': OUTPUT_WORDS,
            'guard_words': {str(address): value for address, value in machine.guards.items()},
            'slack_words': {str(address): value for address, value in machine.slack_words.items()},
            'native_execution': False, 'runtime_evidence': False, 'linked_image': False}


def audit(object_bytes, listing):
    """Fresh original C065 prerequisite, then separately bounded new evidence."""
    legacy, hashes = dependencies()
    need(sha256(CONTRACT_PATH.read_bytes()).hexdigest() == CONTRACT_SHA256, 'literal contract source pin')
    try:
        prior = legacy.audit(object_bytes, listing)
    except Exception as error:
        raise PrerequisiteError(error) from error
    need(prior['machine_admitted'] is True and prior['finite_incoming_only'] is True
         and prior['runtime_evidence'] is False and prior['native_execution'] is False,
         'finite admitted Incoming prerequisite identity')
    result = _new_evidence(object_bytes, listing)
    combined_calls = prior['interpreted_calls'] + result['interpreted_calls']
    combined_steps = prior['interpreted_steps'] + result['interpreted_steps']
    need(combined_calls <= LIMITS['calls'] and combined_steps <= LIMITS['steps_per_campaign'],
         'combined prerequisite and new-campaign call/step bounds')
    hashes.update({str(WITNESS_PATH): WITNESS_SHA256, str(CONTRACT_PATH): CONTRACT_SHA256})
    result.update(schema=1, workload='C073/Incoming/finite-two-bank-large-block-v1',
                  dependencies=hashes, machine_admitted=True, finite_incoming_only=True,
                  finite_event_only=True, finite_large_block_only=True,
                  finite_two_bank_only=True, finite_raw_word_only=True,
                  full_public_module_authority=False,
                  full_legacy18_cell_authority=False, physical_host_isolation=False,
                  prerequisite={'role': 'fresh recheck of unchanged original C065 finite admission',
                      'auditor_source_sha256': LEGACY_SHA256, 'object_sha256': prior['object_sha256'],
                      'instruction_count': prior['instruction_count'], 'text_size': prior['text_size'],
                      'exercised_instruction_sites': prior['exercised_instruction_sites'],
                      'interpreted_calls': prior['interpreted_calls'], 'interpreted_steps': prior['interpreted_steps'],
                      'new_coverage': False, 'semantic_witness': prior['semantic_witness']},
                  rows=prior['rows'], functions=prior['functions'],
                  text_size=prior['text_size'], text_file_offset=prior['text_file_offset'],
                  instruction_count=prior['instruction_count'], public_layout=prior['public_layout'],
                  private_context=prior['private_context'])
    result['combined_prerequisite_and_new'] = {'interpreted_calls': combined_calls,
        'interpreted_steps': combined_steps, 'limits': dict(LIMITS)}
    return result


# Expected reasons are independently specified before root executes any control.
CONTROL_EXPECTATIONS = {
    'event current-on load reads off token': {'stage': 'new_witness', 'reason': 'per-frame selected raw parameter reads'},
    'event same-frame application is skipped': {'stage': 'new_witness', 'reason': 'ordered event stores before frame'},
    'event import reads peer quiet': {'stage': 'new_witness', 'reason': 'peer bank read/write is forbidden'},
    'event final quiet writes peer': {'stage': 'new_witness', 'reason': 'peer bank read/write is forbidden'},
    'event output stride skips words': {'stage': 'new_witness', 'reason': 'exact output address/value sequence'},
    'event loop executes extra frame': {'stage': 'new_witness', 'reason': 'exact requested frame count'},
}


def control_probe(object_bytes, listing):
    """Structure plus ONLY new witness; old C065 witness is never a control."""
    bundle = structure(object_bytes, listing)
    return _new_evidence(object_bytes, listing, bundle)


def mutants(object_bytes, listing):
    """Six real same-extent COFF edits; root obtains each fresh trusted listing."""
    _, _, _, _, text, rows, functions = structure(object_bytes, listing)
    event = next(row for row in functions if row['name'] == 'aud_process_events')
    selected_rows = [row for row in rows if event['begin'] <= row['offset'] < event['end']]
    answer = []

    def select(encoded):
        chosen = [row for row in selected_rows if row['bytes'] == encoded]
        need(len(chosen) == 1, 'unique original event control instruction ' + encoded)
        return chosen[0]

    def following(row):
        chosen = [other for other in selected_rows if other['offset'] == row['offset'] + row['size']]
        need(len(chosen) == 1, 'adjacent original event control instruction')
        return chosen[0]

    def alter(label, row, at, replacement):
        original = bytes.fromhex(row['bytes'])
        need(label in CONTROL_EXPECTATIONS and 0 <= at <= len(original) - len(replacement), 'bounded declared edit')
        changed = bytearray(object_bytes)
        offset = text['raw'] + row['offset'] + at
        changed[offset:offset + len(replacement)] = replacement
        need(bytes(changed) != object_bytes and len(changed) == len(object_bytes), 'actual same-extent COFF damage')
        answer.append((label, bytes(changed)))

    alter('event current-on load reads off token', select('f30f108200000000'), 4, (4).to_bytes(4, 'little'))
    compare = following(select('4439d8'))
    need(compare['mnemonic'] == 'ja' and bytes.fromhex(compare['bytes'])[:2] == b'\x0f\x87',
         'original application equal-frame branch')
    alter('event same-frame application is skipped', compare, 1, b'\x83')
    alter('event import reads peer quiet', select('8b8110000000'), 2, (72).to_bytes(4, 'little'))
    alter('event final quiet writes peer', select('41898010000000'), 3, (72).to_bytes(4, 'little'))
    alter('event output stride skips words', select('4983c204'), 3, b'\x08')
    loop = following(select('3b842418000000'))
    need(loop['mnemonic'] == 'jb' and bytes.fromhex(loop['bytes'])[:2] == b'\x0f\x82', 'original strict frame bound')
    alter('event loop executes extra frame', loop, 1, b'\x86')
    need(len(answer) == len(CONTROL_EXPECTATIONS) == 6
         and {label for label, _ in answer} == set(CONTROL_EXPECTATIONS)
         and len({sha256(data).hexdigest() for _, data in answer}) == len(answer), 'exact distinct control inventory')
    return answer
