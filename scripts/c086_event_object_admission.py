import argparse
import hashlib
import importlib.util
import json
import re
import struct
import sys
from collections import Counter, deque
from pathlib import Path

P = Path(__file__).resolve().parents[1]
W = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts')
PROVIDERS = {
    'c037_frame_audit': '0c58d94919e7510b474efb0317edbd6f2669abf4e857e02835adae6a77d189e5',
    'c038_stack_alias_audit': '507fa6510a84e21037484dc00ca6d2b4e829e3e4ab8446ea265cf172630a8fc1',
    'c039_instruction_bindings': '3f25d7341c3a60524a3e42d60b77dcaade53fe38fe447ee52a19d7c2f5d376e7',
    'c040_read_address_audit': 'bb7c7eede28597f5fd4153ff81d845829ab565d46164ea3b8215d0cfe4e6d691',
    'c041_static_query_audit': 'c8404f613a22838f15cc5ba9bbdbfe37e55366af04f0ed74dfa2b8a660d30781',
}
FUNCTIONS = ('aud_query', 'aud_prepare', 'aud_reset', 'aud_release', 'aud_set_param',
             'aud_process', 'aud_completion_info_v1', 'aud_completion_read_v1',
             'aud_query_events', 'aud_process_events')
PROFILES = ('incoming', 'computed', 'latched')
NV = ('rbx', 'rbp', 'rsi', 'rdi', 'r12', 'r13', 'r14', 'r15')
TOP = 'ambiguous-entry-stack-origin'
CONTROL_EXPECTATIONS = {
    'unsupported-conditional-move': {'stage': 'instruction', 'reason_fragment': 'closed conditional-move encoding'},
    'listing-byte-lie': {'stage': 'listing', 'reason_fragment': 'independent instruction boundary and bytes'},
    'export-address-alias': {'stage': 'coff', 'reason_fragment': 'ten distinct function definitions'},
    'unwind-allocation': {'stage': 'frame', 'reason_fragment': 'unwind allocation matches raw prolog'},
    'argument-five-crosses-windows': {'stage': 'frame', 'reason_fragment': 'exact read-only event argument slots'},
    'argument-six-widened': {'stage': 'frame', 'reason_fragment': 'exact read-only event argument slots'},
    'caller-argument-store': {'stage': 'frame', 'reason_fragment': 'exact read-only event argument slots'},
    'local-write-crosses-allocation': {'stage': 'frame', 'reason_fragment': 'direct stack access inside live local allocation'},
    'partial-entry-stack-source': {'stage': 'stack_alias', 'reason_fragment': 'no partial tracked pointer read'},
    'indexed-entry-stack-source': {'stage': 'stack_alias', 'reason_fragment': 'one unscaled tracked stack base'},
}
PRIMITIVE_EXPECTATION = {
    'label': 'local-pop-preserves-pointer-provenance',
    'stage': 'stack_alias',
    'reason_fragment': 'no tracked pointer return escape',
    'raw_hex': '504889e04889042458c3',
    'scope': 'synthetic raw decoder and alias regression only; no COFF or frame admission',
}


class PrerequisiteError(RuntimeError):
    pass


class AdmissionError(ValueError):
    def __init__(self, stage, reason):
        self.stage, self.reason = stage, reason
        super().__init__('C086 structural admission refused: ' + stage + ': ' + reason)


def need(ok, stage, reason):
    if not ok:
        raise AdmissionError(stage, reason)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def _providers():
    modules = {}
    for name, expected in PROVIDERS.items():
        path = W / (name + '.py')
        if sha(path.read_bytes()) != expected:
            raise PrerequisiteError('provider physical SHA: ' + str(path))
        module = sys.modules.get(name)
        if module is None:
            spec = importlib.util.spec_from_file_location(name, path)
            module = importlib.util.module_from_spec(spec)
            sys.modules[name] = module
            try:
                spec.loader.exec_module(module)
            except BaseException:
                sys.modules.pop(name, None)
                raise
        if Path(module.__file__).resolve() != path.resolve():
            raise PrerequisiteError('provider normal import origin: ' + name)
        modules[name] = module
    return modules


def dependencies():
    _providers()
    return {str(W / (name + '.py')): value for name, value in PROVIDERS.items()}


def _coff(data):
    need(type(data) is bytes and 20 <= len(data) <= 1048576, 'coff', 'bounded immutable COFF')
    def part(at, size):
        need(type(at) is int and type(size) is int and 0 <= at <= len(data) and 0 <= size <= len(data)-at, 'coff', 'COFF byte extent')
        return data[at:at+size]
    def u16(at): return int.from_bytes(part(at, 2), 'little')
    def u32(at): return int.from_bytes(part(at, 4), 'little')
    count, sym_at, sym_count = u16(2), u32(8), u32(12)
    need(u16(0) == 0x8664 and u32(4) == 0 and u16(16) == 0 and 1 <= count <= 32, 'coff', 'deterministic standard AMD64 COFF')
    headers = 20 + count*40
    part(0, headers)
    need(sym_at >= headers and 0 < sym_count <= 1024, 'coff', 'bounded symbol table')
    strings = sym_at + sym_count*18
    part(sym_at, sym_count*18)
    string_size = u32(strings)
    need(string_size >= 4 and strings+string_size == len(data), 'coff', 'complete string table')
    def name(raw, section=False):
        if section and raw.startswith(b'/'):
            token = raw[1:].split(b'\0')[0]
            need(token.isdigit(), 'coff', 'section string offset')
            offset = int(token)
        elif not section and raw[:4] == b'\0'*4:
            offset = int.from_bytes(raw[4:], 'little')
        else:
            try: return raw.split(b'\0')[0].decode('ascii')
            except UnicodeError as error: raise AdmissionError('coff', 'ASCII symbol name') from error
        need(4 <= offset < string_size, 'coff', 'string offset')
        tail = part(strings+offset, string_size-offset)
        need(b'\0' in tail, 'coff', 'terminated string')
        try: return tail.split(b'\0')[0].decode('ascii')
        except UnicodeError as error: raise AdmissionError('coff', 'ASCII long name') from error
    extents = [(0, headers), (sym_at, strings), (strings, len(data))]
    sections = []
    for i in range(count):
        at = 20+i*40
        n = name(part(at, 8), True)
        size, raw, rel, rc, flags = u32(at+16), u32(at+20), u32(at+24), u16(at+32), u32(at+36)
        need(n in {'.text', '.data', '.bss', '.rdata', '.pdata', '.xdata', '.llvm_addrsig'}, 'coff', 'closed section names')
        need(not flags & 0x01000000 and bool(flags & 0x20000000) == (n == '.text') and not(size and flags & 0x80000000), 'coff', 'executable and read-only section ownership')
        need(u16(at+34) == 0 and u32(at+28) == 0, 'coff', 'no COFF line numbers')
        for pos, length in ((raw, size), (rel, rc*10)):
            if length:
                need(pos >= headers, 'coff', 'raw table excludes headers')
                part(pos, length)
                extents.append((pos, pos+length))
        sections.append({'name': n, 'size': size, 'raw': raw, 'rel': rel, 'rc': rc, 'flags': flags})
    for i, (a, b) in enumerate(extents):
        for c, d in extents[i+1:]:
            need(b <= c or d <= a, 'coff', 'disjoint COFF physical extents')
    for n in ('.text', '.pdata', '.xdata'):
        need(sum(s['name'] == n for s in sections) == 1, 'coff', 'unique structural sections')
    text_index = next(i for i,s in enumerate(sections) if s['name'] == '.text')
    text = sections[text_index]
    need(text['size'] > 0, 'coff', 'nonempty text')
    symbols, functions, symbol_records = {}, {}, {}
    i = 0
    while i < sym_count:
        at = sym_at+i*18
        sec = int.from_bytes(part(at+12, 2), 'little', signed=True)
        value, ty, storage, aux = u32(at+8), u16(at+14), data[at+16], data[at+17]
        n = name(part(at, 8))
        need(i+aux < sym_count and -2 <= sec <= count and (sec <= 0 or value <= sections[sec-1]['size']), 'coff', 'symbol ownership and auxiliary extent')
        symbols[i] = {'name': n, 'section': sec, 'value': value, 'storage': storage, 'type': ty}
        if storage == 2:
            need(sec > 0, 'coff', 'no undefined external helpers')
            if ty == 32:
                need(n in FUNCTIONS and sec == text_index+1 and value < text['size'] and value not in functions and n not in functions.values(), 'coff', 'ten distinct function definitions')
                functions[value] = n
                symbol_records[n] = at
            else:
                section = sections[sec-1]
                need(ty == 0 and section['name'] == '.rdata' and not section['flags'] & 0xa0000000 and aux == 0 and value == 0, 'coff', 'closed external data ownership')
                raw = part(section['raw'], section['size'])
                valid = n == '_fltused' and raw == b'\0'*4
                valid |= re.fullmatch(r'__xmm@[0-9a-fA-F]{32}', n) is not None and len(raw) == 16 and raw == bytes.fromhex(n[6:])[::-1]
                need(valid, 'coff', 'exact fltused or named literal bytes')
        i += 1+aux
    need(set(functions.values()) == set(FUNCTIONS) and len(functions) == 10 and min(functions) == 0, 'coff', 'ten distinct function definitions')
    relocations = {}
    for index, section in enumerate(sections):
        rr = {}
        for i in range(section['rc']):
            at = section['rel']+10*i
            site, which, kind = u32(at), u32(at+4), u16(at+8)
            need(site+4 <= section['size'] and site not in rr and which in symbols, 'coff', 'relocation site and nonauxiliary target')
            target = symbols[which]
            need(target['section'] > 0, 'coff', 'defined relocation target')
            destination = sections[target['section']-1]
            allowed = section['name'] == '.pdata' and kind == 3
            allowed |= section['name'] == '.text' and kind == 4 and destination['name'] == '.rdata' and not destination['flags'] & 0xa0000000
            need(allowed, 'coff', 'closed relocation meanings')
            rr[site] = (target['section']-1, target['value'], kind)
        relocations[index] = rr
    return {'data': data, 'part': part, 'u16': u16, 'u32': u32, 'sections': sections, 'text': text, 'text_index': text_index, 'functions': dict(sorted(functions.items())), 'symbols': symbol_records, 'relocations': relocations}


def _decoder_type(base):
    class Decoder(base.Decoder):
        def row(self):
            start = self.at
            probe = start
            if probe < len(self.code) and 0x40 <= self.code[probe] <= 0x4f:
                probe += 1
            if probe >= len(self.code):
                return super().row()
            op = self.code[probe]
            second = self.code[probe+1] if op == 15 and probe+1 < len(self.code) else None
            extension = op in (0x3b, 0x29, 0x6b, 0x76) or op == 15 and second in (0x42, 0x43, 0x92)
            if op == 15 and second is not None and 0x40 <= second <= 0x4f:
                need(second in (0x42, 0x43), 'instruction', 'closed conditional-move encoding')
            if not extension:
                try: return super().row()
                except ValueError as error: raise AdmissionError('instruction', str(error)) from error
            self.rex = 0
            op = self.byte()
            if 0x40 <= op <= 0x4f:
                self.rex = op
                op = self.byte()
            width = 64 if self.rex & 8 else 32
            if op in (0x3b, 0x29):
                _, selected, other = self.modrm(width)
                mnemonic = 'cmp' if op == 0x3b else 'sub'
                operands = [selected, other] if op == 0x3b else [other, selected]
            elif op == 0x6b:
                need(width == 64, 'instruction', 'closed multiply-by-twelve encoding')
                _, selected, other = self.modrm(width)
                immediate = self.integer(1, True)
                need(immediate == 12 and other['kind'] == 'reg', 'instruction', 'closed multiply-by-twelve encoding')
                mnemonic, operands = 'imul', [selected, other, base.imm(immediate, 64)]
            elif op == 0x76:
                need(self.rex == 0, 'instruction', 'closed short JBE encoding')
                delta = self.integer(1, True)
                mnemonic, operands = 'jbe', [{'kind': 'target', 'value': self.at+delta}]
            else:
                second = self.byte()
                if second == 0x92:
                    need(not self.rex & 4, 'instruction', 'closed SETB encoding')
                    group, _, other = self.modrm(8)
                    need(group == 0, 'instruction', 'closed SETB encoding')
                    mnemonic, operands = 'setb', [other]
                else:
                    need(width == 32, 'instruction', 'closed conditional-move encoding')
                    _, selected, other = self.modrm(width)
                    need(other['kind'] == 'reg', 'instruction', 'closed conditional-move encoding')
                    mnemonic, operands = ('cmovb' if second == 0x42 else 'cmovae'), [selected, other]
            for i, operand in enumerate(operands):
                if operand['kind'] == 'mem':
                    operand['access'] = 'read' if mnemonic in ('cmp', 'imul') else 'write' if mnemonic == 'setb' else 'read_write' if i == 0 else 'read'
            need(self.at-start <= 15, 'instruction', 'bounded extended instruction')
            return {'offset': start, 'size': self.at-start, 'bytes': self.code[start:self.at].hex(), 'mnemonic': mnemonic, 'operands': operands}
    return Decoder


def _decode(coff, listing, modules):
    base = modules['c039_instruction_bindings']
    decoder = _decoder_type(base)(coff['part'](coff['text']['raw'], coff['text']['size']))
    rows = []
    while decoder.at < len(decoder.code):
        try: rows.append(decoder.row())
        except AdmissionError: raise
        except ValueError as error: raise AdmissionError('instruction', str(error)) from error
    need(type(listing) is str and len(listing.encode()) <= 2097152, 'listing', 'bounded listing text')
    shown, section = [], None
    for line in listing.splitlines():
        if line.startswith('Disassembly of section '):
            section = line[len('Disassembly of section '):-1]
        match = re.match(r'^\s*([0-9a-f]+):\s+((?:[0-9a-f]{2}\s+)+)\s*(\S+)(.*)$', line)
        if not match:
            continue
        need(section == '.text', 'listing', 'listing section ownership')
        at, raw, mnemonic = int(match[1], 16), bytes.fromhex(match[2]), match[3]
        text = match[4].split('#', 1)[0].strip()
        if mnemonic.startswith('j'):
            text = text.split('<', 1)[0].strip()
        try: operands = [] if mnemonic == 'nop' or not text else [base.listing_operand(s) for s in text.split(',')]
        except ValueError as error: raise AdmissionError('listing', str(error)) from error
        if mnemonic == 'shl' and len(operands) == 1:
            operands.append({'kind': 'imm', 'value': 1})
        shown.append((at, raw, mnemonic, operands))
    need(len(shown) == len(rows), 'listing', 'complete raw/listing row count')
    for row, (at, raw, mnemonic, operands) in zip(rows, shown):
        need(at == row['offset'] and raw.hex() == row['bytes'] and len(raw) == row['size'], 'listing', 'independent instruction boundary and bytes')
        need(mnemonic == row['mnemonic'] and len(operands) == len(row['operands']), 'listing', 'independent mnemonic and operand count')
        for expected, actual in zip(row['operands'], operands):
            if expected['kind'] in ('imm', 'target'):
                valid = actual['kind'] == 'imm'
                if expected['kind'] == 'target': valid &= actual.get('value') == expected['value']
                else:
                    bits = expected['width']
                    value = actual.get('value', 1 << bits)
                    valid &= -(1 << (bits-1)) <= value < 1 << bits and value & ((1 << bits)-1) == expected['value']
                need(valid, 'listing', 'raw immediate or branch target')
            else:
                need(actual == {k:v for k,v in expected.items() if k != 'access'}, 'listing', 'independent register memory width direction and access')
    return rows


def _shape(name, profile, optimization):
    if optimization == 0:
        allocation = {'aud_query':8, 'aud_prepare':24, 'aud_reset':8, 'aud_release':8, 'aud_set_param':16, 'aud_process':208 if profile == 'latched' else 176, 'aud_completion_info_v1':8, 'aud_completion_read_v1':32, 'aud_query_events':8, 'aud_process_events':320 if profile == 'latched' else 288}[name]
        pushed = ('rbx',) if name == 'aud_process' else ('rsi','rdi','rbx') if name == 'aud_process_events' else ()
    elif name == 'aud_process':
        allocation, pushed = (48, ('rsi','rdi','rbx')) if profile == 'computed' else (56, ('rsi','rdi'))
    elif name == 'aud_process_events':
        allocation, pushed = (64 if profile == 'latched' else 48), ('r15','r14','r12','rsi','rdi','rbp','rbx')
    else:
        allocation, pushed = 0, ()
    return allocation, pushed


def _slot(name, address, width, access):
    return name == 'aud_process_events' and access == 'read' and (address, width) in ((40, 8), (48, 4))


def _frames(coff, rows, profile, optimization, modules):
    sections, rr = coff['sections'], coff['relocations']
    pdata_index = next(i for i,s in enumerate(sections) if s['name'] == '.pdata')
    xdata_index = next(i for i,s in enumerate(sections) if s['name'] == '.xdata')
    pdata, xdata = sections[pdata_index], sections[xdata_index]
    expected_entries = 10 if optimization == 0 else 2
    need(pdata['size'] == expected_entries*12 and len(rr[pdata_index]) == expected_entries*3, 'frame', 'complete runtime table and relocations')
    starts = {r['offset']:r for r in rows}
    runtime, xextents = {}, []
    for at in range(0, pdata['size'], 12):
        fields = []
        for field in (0,4,8):
            sec, value, kind = rr[pdata_index][at+field]
            fields.append((sec, value+coff['u32'](pdata['raw']+at+field)))
        (bs, begin), (es, end), (xs, unwind) = fields
        need(bs == es == coff['text_index'] and begin in coff['functions'] and begin < end <= coff['text']['size'] and xs == xdata_index and begin not in runtime, 'frame', 'runtime function range ownership')
        need(end in starts or end == coff['text']['size'], 'frame', 'runtime end is an instruction boundary')
        head = coff['part'](xdata['raw']+unwind, 4)
        size = 4+((head[2]+1)//2)*4
        need(head[0] == 1 and head[3] == 0 and unwind+size <= xdata['size'], 'frame', 'version-one no-handler no-chain unwind')
        xextents.append((unwind, unwind+size))
        codes, i, last = [], 0, 256
        while i < head[2]:
            pos = xdata['raw']+unwind+4+2*i
            offset, code = coff['part'](pos,2)
            op, info = code & 15, code >> 4
            need(0 < offset <= head[1] and offset < last, 'frame', 'strict unwind prolog code order')
            last = offset
            if op == 0:
                need(info in modules['c037_frame_audit'].NV, 'frame', 'unwind nonvolatile register')
                kind, value, slots = 'push', modules['c037_frame_audit'].NV[info], 1
            elif op == 2: kind, value, slots = 'allocate', info*8+8, 1
            else:
                need(op == 1 and info == 0 and i+1 < head[2], 'frame', 'closed unwind allocation opcode')
                kind, value, slots = 'allocate', coff['u16'](pos+2)*8, 2
                need(value >= 136, 'frame', 'canonical large allocation')
            codes.append((offset, kind, value))
            i += slots
        need(i == head[2] and all(v == 0 for v in coff['part'](xdata['raw']+unwind+4+head[2]*2, size-4-head[2]*2)), 'frame', 'unwind padding and slot extent')
        runtime[begin] = {'end':end, 'prolog':head[1], 'codes':list(reversed(codes)), 'unwind_file_offset':xdata['raw']+unwind}
    used = set()
    for a,b in xextents:
        need(not used.intersection(range(a,b)), 'frame', 'nonoverlapping unwind records')
        used.update(range(a,b))
    need(used == set(range(xdata['size'])), 'frame', 'complete unwind byte ownership')
    answer = []
    aliases = modules['c040_read_address_audit'].ALIASES
    functions = list(coff['functions'].items())
    for index, (begin, name) in enumerate(functions):
        next_begin = functions[index+1][0] if index+1 < len(functions) else coff['text']['size']
        allocation, pushed = _shape(name, profile, optimization)
        entry = runtime.get(begin)
        need(bool(entry) == bool(allocation or pushed), 'frame', 'literal physical frame shape')
        if entry:
            end = entry['end']
            need(end <= next_begin, 'frame', 'runtime stays within one function')
        else:
            owned = [r for r in rows if begin <= r['offset'] < next_begin and r['mnemonic'] != 'nop']
            need(bool(owned), 'frame', 'nonempty leaf function')
            end = owned[-1]['offset']+owned[-1]['size']
        body = {at:r for at,r in starts.items() if begin <= at < end}
        need(begin in body and all(r['mnemonic'] == 'nop' for r in rows if end <= r['offset'] < next_begin), 'frame', 'whole text and nop padding ownership')
        prolog, cursor = {}, begin
        if entry:
            declared_push, declared_alloc = [], 0
            for offset, kind, value in entry['codes']:
                need(cursor in body, 'frame', 'unwind prolog instruction boundary')
                row = body[cursor]
                if kind == 'push':
                    need(row['mnemonic'] == 'push' and row['operands'] == [{'kind':'reg','name':value,'width':64}], 'frame', 'unwind push matches raw prolog')
                    declared_push.append(value)
                else:
                    args = row['operands']
                    valid = row['mnemonic'] == 'sub' and args[0].get('name') == 'rsp' and args[1].get('value') == value
                    valid |= value == 8 and row['mnemonic'] == 'push' and args[0].get('name') == 'rax'
                    need(valid, 'frame', 'unwind allocation matches raw prolog')
                    declared_alloc += value
                need(cursor+row['size'] == begin+offset, 'frame', 'unwind exact prolog offsets')
                prolog[cursor] = (kind, value)
                cursor += row['size']
            need(declared_alloc == allocation and tuple(declared_push) == pushed and cursor == begin+entry['prolog'], 'frame', 'literal physical frame shape')
        maximum = allocation+8*len(pushed)
        queue, incoming, reached, returns, caller_sites = deque([(begin, ())]), {}, set(), 0, []
        while queue:
            pc, segments = queue.popleft()
            need(pc in body, 'frame', 'CFG owned instruction boundary')
            if pc in incoming:
                need(incoming[pc] == segments, 'frame', 'exact physical frame at CFG merge')
                continue
            incoming[pc], reached = segments, reached | {pc}
            row = body[pc]
            m, args = row['mnemonic'], row['operands']
            if m == 'push':
                need(pc in prolog, 'frame', 'only declared prolog pushes')
                kind, value = prolog[pc]
                segments += (('save',value),) if kind == 'push' else (('local',value),)
            elif m == 'pop':
                register = args[0]['name']
                need(bool(segments) and (segments[-1] == ('save',register) or segments[-1] == ('local',8) and register not in NV and register != 'rsp'), 'frame', 'exact LIFO nonvolatile restoration')
                segments = segments[:-1]
            elif args and args[0].get('kind') == 'reg' and args[0].get('name') == 'rsp' and m in ('sub','add'):
                amount = args[1].get('value')
                if m == 'sub':
                    need(prolog.get(pc) == ('allocate',amount), 'frame', 'only declared fixed local allocation')
                    segments += (('local',amount),)
                else:
                    need(bool(segments) and segments[-1] == ('local',amount), 'frame', 'exact fixed local restoration')
                    segments = segments[:-1]
            elif args and args[0].get('kind') == 'reg' and m not in ('cmp','test','jmp') and not m.startswith('j'):
                register = args[0]['name']
                if register in aliases:
                    full = modules['c040_read_address_audit'].NAMES[aliases[register][0]]
                    need(full != 'rsp' and (full not in NV or ('save',full) in segments), 'frame', 'nonvolatile and stack register ownership')
            depth = sum(8 if kind == 'save' else value for kind,value in segments)
            need(0 <= depth <= maximum, 'frame', 'declared physical stack depth')
            local = segments[-1][1] if segments and segments[-1][0] == 'local' else 0
            for operand in args:
                if operand['kind'] == 'reg' and operand['name'].startswith('xmm'):
                    need(int(operand['name'][3:]) < 6, 'frame', 'volatile SIMD register scope')
                if operand['kind'] != 'mem' or operand['base'] != 'rsp': continue
                need(operand['index'] is None, 'frame', 'nonindexed direct stack memory')
                disp, width = operand['displacement'], operand['width']//8
                relative = disp-depth
                if relative >= 0 or relative+width > 0:
                    need(_slot(name, relative, width, operand['access']), 'frame', 'exact read-only event argument slots')
                    caller_sites.append({'pc':pc,'entry_offset':relative,'width':width,'access':operand['access']})
                else:
                    need(local > 0 and 0 <= disp and disp+width <= local, 'frame', 'direct stack access inside live local allocation')
            if m == 'ret':
                need(not segments, 'frame', 'return restores complete physical frame')
                returns += 1
                continue
            after = (pc+row['size'],segments)
            if m.startswith('j'):
                target = args[0]['value']
                need(target in body, 'frame', 'branch stays within owned function')
                queue.append((target,segments))
                if m == 'jmp': continue
            need(after[0] in body, 'frame', 'fallthrough stays inside function')
            queue.append(after)
        need(returns > 0 and all(at in reached or row['mnemonic'] == 'nop' for at,row in body.items()), 'frame', 'complete reachable body and returns')
        if name == 'aud_process_events':
            need(sorted((s['entry_offset'],s['width'],s['access']) for s in caller_sites) == [(40,8,'read'),(48,4,'read')], 'frame', 'exact two event argument loads')
        answer.append({'name':name,'begin':begin,'end':end,'allocation_bytes':allocation,'pushed_nonvolatile':list(pushed),'maximum_depth_bytes':maximum,'returns':returns,'instruction_rows':len(body),'caller_argument_sites':caller_sites,'unwind_file_offset':entry['unwind_file_offset'] if entry else None})
    return answer


def _aliases(rows, frames, modules):
    aliases = modules['c040_read_address_audit'].ALIASES
    names = modules['c040_read_address_audit'].NAMES
    def regname(operand):
        return names[aliases[operand['name']][0]] if operand['kind'] == 'reg' and operand['name'] in aliases else None
    counts = Counter()
    for frame in frames:
        body = {r['offset']:r for r in rows if frame['begin'] <= r['offset'] < frame['end']}
        registers = dict.fromkeys(names)
        registers['rsp'] = 0
        queue = deque([(frame['begin'], (0,0,registers,{}))])
        incoming, visits = {}, 0
        while queue:
            pc, (depth,local,regs,memory) = queue.popleft()
            need(pc in body, 'stack_alias', 'owned alias CFG boundary')
            if pc in incoming:
                old = incoming[pc]
                need(old[:2] == (depth,local), 'stack_alias', 'exact alias frame at merge')
                merge = lambda a,b: a if a == b else TOP if a is not None or b is not None else None
                regs = {r:merge(old[2][r],regs[r]) for r in names}
                memory = {k:merge(old[3].get(k),memory.get(k)) for k in old[3].keys() | memory.keys()}
                memory = {k:v for k,v in memory.items() if v is not None}
                if regs == old[2] and memory == old[3]: continue
            incoming[pc] = (depth,local,dict(regs),dict(memory))
            regs, memory = dict(regs), dict(memory)
            visits += 1
            need(visits <= len(body)*32, 'stack_alias', 'bounded alias fixed point')
            row = body[pc]
            m, args = row['mnemonic'], row['operands']
            def rvalue(operand):
                full = regname(operand)
                value = regs[full] if full else None
                need(value is None or operand['width'] == 64, 'stack_alias', 'no partial tracked pointer read')
                return value
            def address(operand, forming=False):
                if operand['kind'] != 'mem': return None
                terms = [regs.get(operand[key]) for key in ('base','index')]
                need(TOP not in terms, 'stack_alias', 'no ambiguous tracked memory address')
                if all(v is None for v in terms): return None
                need(type(terms[0]) is int and operand['index'] is None, 'stack_alias', 'one unscaled tracked stack base')
                value = terms[0]+operand['displacement']
                width = operand['width']//8
                if forming:
                    need(local > 0 and -depth <= value <= -depth+local, 'stack_alias', 'tracked local address formation')
                elif value >= 0 or value+width > 0:
                    need(_slot(frame['name'], value, width, operand['access']), 'stack_alias', 'exact read-only event argument slots')
                else:
                    need(local > 0 and -depth <= value and value+width <= -depth+local, 'stack_alias', 'tracked stack access inside live local allocation')
                counts['tracked_address_checks'] += 1
                return value
            def load(operand):
                if operand['kind'] != 'mem': return rvalue(operand)
                location = address(operand)
                if location is None: return None
                width = operand['width']//8
                tags = [memory.get(location+i) for i in range(width)]
                if not any(v is not None for v in tags): return None
                need(width == 8 and all(type(v) is tuple for v in tags), 'stack_alias', 'whole unambiguous pointer spill reload')
                value = tags[0][0]
                need(all(tag == (value,i) for i,tag in enumerate(tags)), 'stack_alias', 'contiguous pointer spill provenance')
                return value
            def store(operand, value):
                if operand['kind'] == 'reg':
                    full = regname(operand)
                    if full:
                        need(value is None or type(value) is int and operand['width'] == 64, 'stack_alias', 'full unambiguous tracked register write')
                        need(operand['width'] >= 32 or regs[full] is None, 'stack_alias', 'no partial tracked pointer clobber')
                        regs[full] = value
                    return
                location = address(operand)
                width = operand['width']//8
                if value is not None:
                    need(location is not None and width == 8 and type(value) is int, 'stack_alias', 'no tracked pointer escape')
                if location is None: return
                tags = [memory.get(location+i) for i in range(width)]
                if any(v is not None for v in tags):
                    need(width == 8 and all(type(v) is tuple for v in tags) and all(tag == (tags[0][0],i) for i,tag in enumerate(tags)), 'stack_alias', 'no partial pointer spill clobber')
                for i in range(width):
                    if value is None: memory.pop(location+i,None)
                    else: memory[location+i] = (value,i)
            if m == 'push':
                need(rvalue(args[0]) is None, 'stack_alias', 'no tracked pointer in save slot')
                depth += 8
                regs['rsp'] = -depth
                if args[0]['name'] == 'rax': local = 8
            elif m == 'pop':
                value = load({'kind':'mem','base':'rsp','index':None,'scale':1,'displacement':0,'width':64,'access':'read'}) if local == 8 else None
                store(args[0], value)
                for key in range(-depth,-depth+8): memory.pop(key,None)
                depth -= 8
                regs['rsp'] = -depth
                if local == 8: local = 0
            elif args and args[0].get('name') == 'rsp' and m in ('add','sub'):
                amount = args[1]['value']
                if m == 'sub': depth += amount; local = amount
                else:
                    for key in range(-depth,-depth+local): memory.pop(key,None)
                    depth -= amount
                    local = 0
                regs['rsp'] = -depth
            elif m == 'lea': store(args[0],address(args[1],True))
            elif m in ('mov','movabs'): store(args[0],load(args[1]))
            elif m in ('add','sub'):
                values = [load(o) for o in args]
                if any(v is not None for v in values):
                    need(type(values[0]) is int and values[1] is None and args[0]['kind'] == 'reg' and args[0]['width'] == 64 and args[1]['kind'] == 'imm', 'stack_alias', 'constant full-width tracked pointer adjustment')
                    value = args[1]['value']
                    if value >= 1 << 63: value -= 1 << 64
                    store(args[0],values[0]+(value if m == 'add' else -value))
                else: store(args[0],None)
            elif m in ('cmp','test'):
                for operand in args:
                    if operand['kind'] == 'mem': address(operand)
            elif m.startswith('j') or m in ('nop','ret'): pass
            elif m in ('stmxcsr','ldmxcsr'):
                need(load(args[0]) is None, 'stack_alias', 'MXCSR excludes pointer spill')
            else:
                zero = m in ('xor','xorps') and args[0] == args[1] and args[0]['width'] >= 32
                values = [load(o) for o in args]
                need(zero or all(v is None for v in values), 'stack_alias', 'no conditional partial or unsupported tracked pointer transformation')
                if args: store(args[0],None)
            if m == 'ret':
                need(regs['rax'] is None, 'stack_alias', 'no tracked pointer return escape')
                continue
            after = (depth,local,regs,memory)
            if m.startswith('j'):
                queue.append((args[0]['value'],after))
                if m == 'jmp': continue
            queue.append((pc+row['size'],after))
        counts['fixed_point_visits'] += visits
    return dict(counts)


def _admit(object_bytes, listing, profile, optimization, modules):
    need(profile in PROFILES and type(optimization) is int and optimization in (0,3), 'coff', 'closed canonical profile and optimization')
    coff = _coff(object_bytes)
    rows = _decode(coff,listing,modules)
    frames = _frames(coff,rows,profile,optimization,modules)
    try: literals = modules['c041_static_query_audit'].literals(object_bytes,rows,frames)
    except ValueError as error: raise AdmissionError('coff', 'literal relocation binding: '+str(error)) from error
    need(len(literals) == coff['text']['rc'], 'coff', 'all text relocations bind readonly literal loads')
    alias = _aliases(rows,frames,modules)
    report = {'status':'C086_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS','profile':profile,'optimization':optimization,'object_sha256':sha(object_bytes),'listing_sha256':sha(listing.encode()),'text_sha256':sha(coff['part'](coff['text']['raw'],coff['text']['size'])),'text_bytes':coff['text']['size'],'decoded_instruction_rows':len(rows),'instruction_families':dict(sorted(Counter(r['mnemonic'] for r in rows).items())),'functions':frames,'function_count':10,'literal_relocations':list(literals.values()),'tracked_stack_aliases':alias,'raw_instruction_binding':True,'structural_only':True,'interpreted_calls':0,'exercised_instruction_sites':0,'generated_DSP_executions':0,'machine_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False,'external_pointer_stack_disjointness_proved':False}
    return report, coff, rows


def audit(object_bytes, listing, profile, optimization):
    return _admit(object_bytes,listing,profile,optimization,_providers())[0]


def _synthetic_listing(rows):
    def operand(value):
        if value['kind'] == 'reg': return value['name']
        if value['kind'] in ('imm','target'): return hex(value['value'])
        names = {0:'',8:'byte ptr ',16:'word ptr ',32:'dword ptr ',64:'qword ptr ',128:'xmmword ptr '}
        terms = value['base'] or ''
        if value['index']:
            terms += (' + ' if terms else '')+str(value['scale'])+'*'+value['index']
        disp = value['displacement']
        if disp: terms += (' + ' if disp > 0 else ' - ')+hex(abs(disp))
        return names[value['width']]+'['+terms+']'
    return 'SYNTHETIC_CONTROL_LISTING\nDisassembly of section .text:\n'+''.join(f"{r['offset']:x}: {' '.join(bytes.fromhex(r['bytes']).hex(' ').split())}  {r['mnemonic']} "+', '.join(operand(o) for o in r['operands'])+'\n' for r in rows)


def _disp_field(row):
    raw = bytes.fromhex(row['bytes'])
    i = 1 if raw[0] in (0x66,0xf3) else 0
    if 0x40 <= raw[i] <= 0x4f: i += 1
    if raw[i] == 15: i += 1
    i += 1
    modrm = raw[i]
    i += 1
    if modrm & 7 == 4 and modrm >> 6 != 3: i += 1
    mode = modrm >> 6
    if mode not in (1,2): raise PrerequisiteError('control selector requires existing displacement')
    return i, 1 if mode == 1 else 4


def mutations(object_bytes, listing, profile, optimization):
    modules = _providers()
    report, coff, rows = _admit(object_bytes,listing,profile,optimization,modules)
    frame = next(f for f in report['functions'] if f['name'] == 'aud_process_events')
    body = [r for r in rows if frame['begin'] <= r['offset'] < frame['end']]
    cmov = [r for r in body if r['mnemonic'] in ('cmovb','cmovae')]
    arg = [r for r in body if r['mnemonic'] == 'mov' and len(r['operands']) == 2 and r['operands'][1]['kind'] == 'mem' and r['operands'][1]['base'] == 'rsp' and r['operands'][1]['displacement'] == frame['maximum_depth_bytes']+40]
    stores = [r for r in body if r['mnemonic'] in ('mov','movss') and r['operands'][0]['kind'] == 'mem' and r['operands'][0]['base'] == 'rsp' and r['operands'][0]['width'] == 32 and r['operands'][0]['displacement'] > 0]
    if len(cmov) != 1 or len(arg) != 1 or not stores: raise PrerequisiteError('unique frozen control anchors')
    results = []
    def add(label, patches, binding_only=False):
        changed = bytearray(object_bytes)
        for at, raw in patches: changed[at:at+len(raw)] = raw
        raw = bytes(changed)
        if label == 'unsupported-conditional-move': shown = listing
        elif binding_only:
            lines = listing.splitlines()
            for i,line in enumerate(lines):
                match = re.match(r'^(\s*[0-9a-f]+:\s+)([0-9a-f]{2})(.*)$',line)
                if match:
                    lines[i] = match[1]+('51' if match[2] != '51' else '50')+match[3]
                    break
            shown = 'SYNTHETIC_CONTROL_LISTING\n'+'\n'.join(lines)+'\n'
        else:
            code = raw[coff['text']['raw']:coff['text']['raw']+coff['text']['size']]
            decoder = _decoder_type(modules['c039_instruction_bindings'])(code)
            decoded = []
            while decoder.at < len(code): decoded.append(decoder.row())
            shown = _synthetic_listing(decoded)
        results.append({'label':label,**CONTROL_EXPECTATIONS[label],'object':raw,'listing_override':shown,'listing_origin':'SYNTHETIC_CONTROL_LISTING'})
    row = cmov[0]
    raw = bytes.fromhex(row['bytes'])
    second = raw.index(15)+1
    add('unsupported-conditional-move',[(coff['text']['raw']+row['offset']+second,b'\x4c')])
    add('listing-byte-lie',[],True)
    function_values = list(coff['functions'])
    symbol = coff['symbols'][coff['functions'][function_values[1]]]
    add('export-address-alias',[(symbol+8,struct.pack('<I',function_values[0]))])
    x = frame['unwind_file_offset']
    data = object_bytes
    count, i = data[x+2], 0
    alloc_patch = None
    while i < count:
        at = x+4+2*i
        op, info = data[at+1] & 15, data[at+1] >> 4
        if op == 1:
            alloc_patch = (at+2,struct.pack('<H',int.from_bytes(data[at+2:at+4],'little')+1))
            break
        if op == 2:
            alloc_patch = (at+1,bytes([((info+1)<<4)|2]))
            break
        i += 1
    if alloc_patch is None: raise PrerequisiteError('control unwind allocation anchor')
    add('unwind-allocation',[alloc_patch])
    row = arg[0]
    field, size = _disp_field(row)
    for label, offset in (('argument-five-crosses-windows',44),('argument-six-widened',48)):
        add(label,[(coff['text']['raw']+row['offset']+field,(frame['maximum_depth_bytes']+offset).to_bytes(size,'little',signed=True))])
    raw = bytes.fromhex(row['bytes'])
    op = 1 if 0x40 <= raw[0] <= 0x4f else 0
    if raw[op] != 0x8b: raise PrerequisiteError('control argument MOV read anchor')
    add('caller-argument-store',[(coff['text']['raw']+row['offset']+op,b'\x89')])
    row = stores[-1]
    field, size = _disp_field(row)
    displacement = frame['allocation_bytes']-2
    if not -(1 << (size*8-1)) <= displacement < 1 << (size*8-1): raise PrerequisiteError('same-extent local control displacement representation')
    add('local-write-crosses-allocation',[(coff['text']['raw']+row['offset']+field,displacement.to_bytes(size,'little',signed=True))])
    query = next(f for f in report['functions'] if f['name'] == 'aud_query')
    expected, changed = ('4989ca','4189e2') if optimization == 0 else ('89ca','89e2')
    selected = [r for r in rows if query['begin'] <= r['offset'] < query['end'] and r['bytes'] == expected]
    if len(selected) != 1: raise PrerequisiteError('exact compound partial-width entry-stack source anchor')
    anchor = selected[0]['offset']
    add('partial-entry-stack-source',[(coff['text']['raw']+anchor,bytes.fromhex(changed))])
    patterns = ((1,'4989ca','4889e0'),(4,'4c891424','8b140890')) if optimization == 0 else ((0,'b801000000','4989e29090'),(19,'89ca83e203','418b140a90'))
    patches = []
    for offset, expected, changed in patterns:
        at = coff['text']['raw']+query['begin']+offset
        old, new = bytes.fromhex(expected), bytes.fromhex(changed)
        if len(old) != len(new) or query['begin']+offset+len(old) > query['end'] or object_bytes[at:at+len(old)] != old: raise PrerequisiteError('exact compound indexed entry-stack source anchors')
        patches.append((at,new))
    add('indexed-entry-stack-source',patches)
    if {r['label'] for r in results} != set(CONTROL_EXPECTATIONS): raise PrerequisiteError('complete declared control selection')
    return results


def _save(path, value):
    raw = json.dumps(value,sort_keys=True,indent=2).encode()+b'\n'
    with path.open('xb') as stream: stream.write(raw)


def _primitive_control(output):
    raw = bytes.fromhex(PRIMITIVE_EXPECTATION['raw_hex'])
    stem = 'synthetic-local-pop-pointer'
    with (output/(stem+'.bin')).open('xb') as stream: stream.write(raw)
    modules = _providers()
    decoder = _decoder_type(modules['c039_instruction_bindings'])(raw)
    rows = []
    while decoder.at < len(raw): rows.append(decoder.row())
    listing = _synthetic_listing(rows).replace('SYNTHETIC_CONTROL_LISTING','SYNTHETIC_ALIAS_PRIMITIVE_LISTING',1)
    with (output/(stem+'.listing.txt')).open('x',encoding='utf-8',newline='\n') as stream: stream.write(listing)
    diagnostic = {**PRIMITIVE_EXPECTATION,'raw_sha256':sha(raw),'listing_sha256':sha(listing.encode()),'decoded_instruction_rows':len(rows),'synthetic_primitive':True,'COFF_admission':False,'frame_admission':False,'machine_semantic_admission':False,'generated_DSP_executions':0}
    try:
        _aliases(rows,[{'name':'synthetic_local_pop_pointer','begin':0,'end':len(raw)}],modules)
    except AdmissionError as error:
        diagnostic.update({'refused':True,'actual_stage':error.stage,'reason':error.reason})
        _save(output/(stem+'.json'),diagnostic)
        if error.stage != PRIMITIVE_EXPECTATION['stage'] or PRIMITIVE_EXPECTATION['reason_fragment'] not in error.reason: raise PrerequisiteError('synthetic POP primitive failed at unrelated causal gate') from error
    else:
        diagnostic.update({'refused':False})
        _save(output/(stem+'.json'),diagnostic)
        raise PrerequisiteError('synthetic POP primitive was admitted')
    return diagnostic


def main():
    parser = argparse.ArgumentParser(description='Closed six-object LLVM event structural admission; no execution semantics.')
    parser.add_argument('--inputs',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    freeze_path = P/'docs/development/C086/SOURCE_FREEZE_01.json'
    freeze = json.loads(freeze_path.read_bytes())
    required = {str(Path(__file__).resolve()):sha(Path(__file__).read_bytes()),**{str(W/(n+'.py')):v for n,v in PROVIDERS.items()}}
    if any(freeze['sources'].get(path) != digest for path,digest in required.items()): raise PrerequisiteError('frozen self and complete provider identity before imports')
    if freeze['sources'].get(str(args.inputs.resolve())) != sha(args.inputs.read_bytes()): raise PrerequisiteError('frozen input manifest')
    value = json.loads(args.inputs.read_bytes())
    if value.get('schema') != 'C086-inputs-v1': raise PrerequisiteError('input schema')
    rows = value.get('event_objects',[])
    if len(rows) != 6 or {(r['profile'],r['optimization']) for r in rows} != {(p,o) for p in PROFILES for o in (0,3)}: raise PrerequisiteError('exact six canonical event roles')
    if freeze.get('expected_negative_controls') != 6*len(CONTROL_EXPECTATIONS): raise PrerequisiteError('frozen negative count')
    if type(freeze.get('expected_primitive_controls')) is not int or freeze['expected_primitive_controls'] != 1: raise PrerequisiteError('frozen synthetic primitive count')
    args.output.mkdir(parents=True,exist_ok=False)
    positive, negative, primitive = [], [], []
    try:
        for row in rows:
            raw_roles = {}
            for key in ('object','listing','ir','details','compile_result','details_result','disassembly_result'):
                binding = row[key]
                raw = Path(binding['path']).read_bytes()
                if sha(raw) != binding['sha256']: raise PrerequisiteError('retained input role: '+key)
                raw_roles[key] = raw
            profile, optimization = row['profile'],row['optimization']
            stem = profile+'-O'+str(optimization)
            listing = raw_roles['listing'].decode('utf-8')
            report = audit(raw_roles['object'],listing,profile,optimization)
            _save(args.output/(stem+'-positive.json'),report)
            positive.append(report)
            for control in mutations(raw_roles['object'],listing,profile,optimization):
                name = stem+'-'+control['label']
                (args.output/(name+'.obj')).write_bytes(control['object'])
                (args.output/(name+'.listing.txt')).write_text(control['listing_override'],encoding='utf-8',newline='\n')
                diagnostic = {'profile':profile,'optimization':optimization,'label':control['label'],'expected_stage':control['stage'],'expected_reason_fragment':control['reason_fragment'],'listing_origin':'SYNTHETIC_CONTROL_LISTING','object_sha256':sha(control['object'])}
                try: audit(control['object'],control['listing_override'],profile,optimization)
                except AdmissionError as error:
                    diagnostic.update({'refused':True,'actual_stage':error.stage,'reason':error.reason})
                    _save(args.output/(name+'.json'),diagnostic)
                    if error.stage != control['stage'] or control['reason_fragment'] not in error.reason: raise PrerequisiteError('control failed at unrelated causal gate: '+name) from error
                else:
                    diagnostic.update({'refused':False})
                    _save(args.output/(name+'.json'),diagnostic)
                    raise PrerequisiteError('control was admitted: '+name)
                negative.append(diagnostic)
        primitive.append(_primitive_control(args.output))
        artifact_map = {str(path.relative_to(args.output).as_posix()):sha(path.read_bytes()) for path in sorted(args.output.rglob('*')) if path.is_file()}
        receipt = {'status':'C086_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS','positive_profiles':len(positive),'negative_controls':len(negative),'primitive_controls':len(primitive),'input_sha256':sha(args.inputs.read_bytes()),'source_freeze_sha256':sha(freeze_path.read_bytes()),'sources':required,'controls':CONTROL_EXPECTATIONS,'primitive_expectation':PRIMITIVE_EXPECTATION,'artifacts':artifact_map,'decoded_instruction_rows':sum(r['decoded_instruction_rows'] for r in positive),'function_ranges':sum(r['function_count'] for r in positive),'generated_DSP_executions':0,'machine_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False}
        _save(args.output/'RECEIPT_01.json',receipt)
    except BaseException as error:
        _save(args.output/'FAILED_01.json',{'exception':type(error).__name__,'reason':str(error),'completed_positives':len(positive),'completed_controls':len(negative),'completed_primitive_controls':len(primitive),'generated_DSP_executions':0})
        raise


if __name__ == '__main__':
    main()
