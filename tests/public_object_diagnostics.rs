//! C019: offline object diagnostics, independent handwritten COFF controls.
//! No compiler, assembler, linker, loader, or production COFF writer is used.
use musicalqcompiler::public;
use std::{collections::BTreeMap, fs, path::PathBuf};

// Independent strict JSON reader for the report contract. The production writer
// is not reused, so malformed escaping and missing/incorrect field types fail.
#[derive(Debug, PartialEq)]
enum Json { Null, Bool(bool), Number(usize), String(String), Array(Vec<Json>), Object(BTreeMap<String, Json>) }
struct Reader<'a> { data: &'a [u8], at: usize }
impl Reader<'_> {
    fn whitespace(&mut self) { while self.data.get(self.at).is_some_and(u8::is_ascii_whitespace) { self.at += 1; } }
    fn take(&mut self, expected: u8) { self.whitespace(); assert_eq!(self.data.get(self.at), Some(&expected)); self.at += 1; }
    fn string(&mut self) -> String {
        self.take(b'"'); let mut out = String::new();
        loop {
            let byte = *self.data.get(self.at).expect("unterminated JSON string"); self.at += 1;
            match byte {
                b'"' => return out,
                b'\\' => { let escape = *self.data.get(self.at).unwrap(); self.at += 1;
                    out.push(match escape {
                        b'"' => '"', b'\\' => '\\', b'/' => '/', b'b' => '\u{0008}', b'f' => '\u{000c}',
                        b'n' => '\n', b'r' => '\r', b't' => '\t',
                        b'u' => { let digits = std::str::from_utf8(self.data.get(self.at..self.at + 4).unwrap()).unwrap();
                            self.at += 4; char::from_u32(u32::from_str_radix(digits, 16).unwrap()).unwrap() },
                        _ => panic!("invalid JSON escape"),
                    });
                }
                0..=31 => panic!("unescaped JSON control character"),
                32..=127 => out.push(byte as char),
                _ => { self.at -= 1;
                    let ch = std::str::from_utf8(&self.data[self.at..]).unwrap().chars().next().unwrap();
                    self.at += ch.len_utf8(); out.push(ch);
                }
            }
        }
    }
    fn value(&mut self) -> Json {
        self.whitespace();
        match *self.data.get(self.at).expect("missing JSON value") {
            b'n' => { assert_eq!(self.data.get(self.at..self.at + 4), Some(b"null".as_slice())); self.at += 4; Json::Null }
            b't' => { assert_eq!(self.data.get(self.at..self.at + 4), Some(b"true".as_slice())); self.at += 4; Json::Bool(true) }
            b'f' => { assert_eq!(self.data.get(self.at..self.at + 5), Some(b"false".as_slice())); self.at += 5; Json::Bool(false) }
            b'"' => Json::String(self.string()),
            b'[' => { self.take(b'['); let mut values = Vec::new(); self.whitespace();
                if self.data.get(self.at) != Some(&b']') { loop { values.push(self.value()); self.whitespace();
                    if self.data.get(self.at) == Some(&b']') { break; } self.take(b','); } }
                self.take(b']'); Json::Array(values)
            }
            b'{' => { self.take(b'{'); let mut values = BTreeMap::new(); self.whitespace();
                if self.data.get(self.at) != Some(&b'}') { loop { let key = self.string(); self.take(b':');
                    assert!(values.insert(key, self.value()).is_none(), "duplicate JSON key"); self.whitespace();
                    if self.data.get(self.at) == Some(&b'}') { break; } self.take(b','); } }
                self.take(b'}'); Json::Object(values)
            }
            b'0'..=b'9' => { let start = self.at; while self.data.get(self.at).is_some_and(u8::is_ascii_digit) { self.at += 1; }
                let text = std::str::from_utf8(&self.data[start..self.at]).unwrap();
                assert!(text.len() == 1 || !text.starts_with('0')); Json::Number(text.parse().unwrap())
            }
            _ => panic!("unsupported or invalid JSON value"),
        }
    }
}
impl Json {
    fn parse(text: &str) -> Self { let mut reader = Reader { data: text.as_bytes(), at: 0 }; let value = reader.value();
        reader.whitespace(); assert_eq!(reader.at, text.len(), "trailing JSON bytes"); value }
    fn field(&self, key: &str) -> &Self { match self { Json::Object(values) => values.get(key).unwrap_or_else(|| panic!("missing {key}")), _ => panic!("expected object") } }
    fn string(&self) -> &str { match self { Json::String(value) => value, _ => panic!("expected string, got {self:?}") } }
    fn number(&self) -> usize { match self { Json::Number(value) => *value, _ => panic!("expected number, got {self:?}") } }
    fn array(&self) -> &[Self] { match self { Json::Array(values) => values, _ => panic!("expected array, got {self:?}") } }
}
fn put16(data: &mut [u8], at: usize, value: u16) { data[at..at + 2].copy_from_slice(&value.to_le_bytes()); }
fn put32(data: &mut [u8], at: usize, value: u32) { data[at..at + 4].copy_from_slice(&value.to_le_bytes()); }

// Fixed layout, independently authored bytes: text 140..162, pdata 164..176,
// xdata 176..188, one text relocation 188..198, pdata relocations 198..228,
// four 18-byte symbols 228..300, then a standard COFF string table.
const TEXT: &[u8] = &[0x53, 0x48, 0x81, 0xec, 0x88, 0, 0, 0, 0xe8, 0, 0, 0, 0,
    0x48, 0x81, 0xc4, 0x88, 0, 0, 0, 0x5b, 0xc3];
const UNWIND: &[u8] = &[1, 8, 3, 0, 8, 1, 17, 0, 1, 0x30, 0, 0];
const CALL: &str = "Disassembly of section .text:\n0000000000000000 <aud_process>:\n       8: e8 00 00 00 00                 call 0xd <aud_process+0xd>\n";
const NO_CALL: &str = "Disassembly of section .text:\n0000000000000000 <aud_process>:\n      15: c3                             ret\n";
fn fixture(helper: &str) -> Vec<u8> {
    let mut data = vec![0u8; 300]; put16(&mut data, 0, 0x8664); put16(&mut data, 2, 3);
    put32(&mut data, 8, 228); put32(&mut data, 12, 4);
    for (index, (name, size, raw, reloc, count, flags)) in [
        (b".text\0\0\0", 22, 140, 188, 1, 0x6050_0020),
        (b".pdata\0\0", 12, 164, 198, 3, 0x4030_0040),
        (b".xdata\0\0", 12, 176, 0, 0, 0x4030_0040),
    ].into_iter().enumerate() {
        let at = 20 + index * 40; data[at..at + 8].copy_from_slice(name);
        put32(&mut data, at + 16, size); put32(&mut data, at + 20, raw); put32(&mut data, at + 24, reloc);
        put16(&mut data, at + 32, count); put32(&mut data, at + 36, flags);
    }
    data[140..162].copy_from_slice(TEXT); data[176..188].copy_from_slice(UNWIND);
    put32(&mut data, 188, 9); put32(&mut data, 192, 3); put16(&mut data, 196, 4);
    for (index, symbol) in [0, 1, 2].into_iter().enumerate() {
        let at = 198 + index * 10; put32(&mut data, at, index as u32 * 4); put32(&mut data, at + 4, symbol); put16(&mut data, at + 8, 3);
    }
    let mut strings = vec![0u8; 4];
    for (index, (name, value, section, kind, storage)) in [
        ("aud_process", 0, 1, 0x20, 2), ("aud_process$end", 22, 1, 0, 3),
        (".xdata$aud_process", 0, 3, 0, 3), (helper, 0, 0, 0, 2),
    ].into_iter().enumerate() {
        let at = 228 + index * 18; put32(&mut data, at + 4, strings.len() as u32);
        put32(&mut data, at + 8, value); put16(&mut data, at + 12, section); put16(&mut data, at + 14, kind); data[at + 16] = storage;
        strings.extend_from_slice(name.as_bytes()); strings.push(0);
    }
    let size = strings.len() as u32; put32(&mut strings, 0, size); data.extend_from_slice(&strings); data
}
fn report(data: &[u8], listing: &str, context: usize) -> Json { Json::parse(&public::object_diagnostics(data, listing, context)) }
fn frame(report: &Json) -> &Json { let frames = report.field("object_unwind_frames").array(); assert_eq!(frames.len(), 1); &frames[0] }
fn call(report: &Json) -> &Json { let calls = report.field("calls").array(); assert_eq!(calls.len(), 1); &calls[0] }
fn assert_complete(report: &Json, gate: &str, context: usize) {
    assert_eq!(report.field("schema").number(), 1); assert_eq!(report.field("status").string(), "complete");
    assert_eq!(report.field("diagnostic_error"), &Json::Null); assert_eq!(report.field("prelink_call_gate").string(), gate);
    assert_eq!(report.field("stack_bound_exclusive").number(), 4096); assert_eq!(report.field("context_bookkeeping_bytes").number(), context);
    assert_eq!(report.field("stack_source").string(), "coff-unwind");
    assert_eq!(report.field("machine_instructions_verified"), &Json::Bool(false));
    assert_eq!(report.field("linked_image_admission").string(), "not-checked");
}

#[test]
fn independent_coff_frames_and_external_calls_have_distinct_evidence() {
    for (symbol, classification) in [("__chkstk", "stack_probe"), ("memset", "helper_call")] {
        let result = report(&fixture(symbol), CALL, 264); assert_complete(&result, "rejected", 264);
        let frame = frame(&result); assert_eq!(frame.field("function").string(), "aud_process");
        assert_eq!(frame.field("section").string(), ".text"); assert_eq!(frame.field("begin").number(), 0); assert_eq!(frame.field("end").number(), 22);
        assert_eq!(frame.field("allocation_bytes").number(), 136); assert_eq!(frame.field("push_bytes").number(), 8);
        assert_eq!(frame.field("total_bytes").number(), 144, "context estimate is not stack extent");
        let call = call(&result); assert_eq!(call.field("classification").string(), classification); assert_eq!(call.field("symbol").string(), symbol);
        assert_eq!(call.field("section").string(), ".text"); assert_eq!(call.field("offset").number(), 8);
        assert_eq!(call.field("relocation_type").number(), 4); assert_eq!(call.field("evidence").string(), "coff-e8-rel32-undefined-external");
    }
}

#[test]
fn probe_classification_requires_each_raw_coff_fact() {
    let near_name = report(&fixture("__chkstk_extra"), CALL, 0);
    assert_eq!(call(&near_name).field("classification").string(), "helper_call");
    for mutation in 0..6 {
        let mut data = fixture("__chkstk");
        match mutation {
            0 => data[148] = 0xe9, // Relocation follows JMP, while supplied listing still says CALL.
            1 => put16(&mut data, 196, 5), // REL32_1 is not the admitted REL32 proof.
            2 => put16(&mut data, 294, 1), // Defined text symbol.
            3 => data[298] = 3, // Static, not external.
            4 => put32(&mut data, 290, 1), // Section zero plus nonzero Value is a common symbol.
            5 => put32(&mut data, 149, 1), // A matching E8 relocation addend calls symbol+1, not the exact symbol.
            _ => unreachable!(),
        }
        let listing = if mutation == 5 {
            "Disassembly of section .text:\n0000000000000000 <aud_process>:\n       8: e8 01 00 00 00                 call 0xe <aud_process+0xe>\n"
        } else { CALL };
        let result = report(&data, listing, 0); assert_complete(&result, "rejected", 0);
        assert_eq!(call(&result).field("classification").string(), "unresolved_call", "mutation {mutation}");
        assert_eq!(call(&result).field("evidence").string(), "disassembly-only", "mutation {mutation}");
    }
}

#[test]
fn indirect_and_unresolved_calls_preserve_the_existing_textual_gate() {
    let mut data = fixture("unused"); put16(&mut data, 52, 0); data[148..153].fill(0x90);
    let call_free = report(&data, NO_CALL, 0); assert_complete(&call_free, "passed", 0);
    assert_eq!(call_free.field("disassembly_call_count").number(), 0); assert!(call_free.field("calls").array().is_empty());
    for listing in [
        "Disassembly of section .text:\n 8: ff d0 call rax\n",
        "Disassembly of section .text:\n 8: e8 00 00 00 00 call 0xd\n",
        "a malformed row call without offset\n",
        "Disassembly of section .text:\n 8: ff d0 callq rax\n",
    ] {
        let result = report(&data, listing, 0); assert_complete(&result, "rejected", 0);
        assert_eq!(result.field("disassembly_call_count").number(), 1);
        assert_eq!(call(&result).field("classification").string(), "unresolved_call");
        assert_eq!(call(&result).field("symbol"), &Json::Null); assert_eq!(call(&result).field("relocation_type"), &Json::Null);
    }
    for (raw, listing) in [
        (vec![0xff, 0xd0], "Disassembly of section .text:\n 8: ff d0 call rax\n"),
        (vec![0x41, 0xff, 0xd0], "Disassembly of section .text:\n 8: 41 ff d0 call r8\n"),
    ] {
        let mut indirect = data.clone(); indirect[148..153].fill(0x90); indirect[148..148 + raw.len()].copy_from_slice(&raw);
        let result = report(&indirect, listing, 0); assert_complete(&result, "rejected", 0);
        assert_eq!(call(&result).field("classification").string(), "indirect_call");
        assert_eq!(call(&result).field("symbol"), &Json::Null); assert_eq!(call(&result).field("relocation_type"), &Json::Null);
    }
}

#[test]
fn malformed_object_diagnostics_are_unavailable_without_changing_call_gate() {
    let good = fixture("__chkstk"); let mut cases = vec![Vec::new(), good[..19].to_vec(), good[..good.len() - 1].to_vec()];
    for mutation in 0..12 {
        let mut data = good.clone(); match mutation {
            0 => put16(&mut data, 0, 0x14c), 1 => put16(&mut data, 2, 97),
            2 => put32(&mut data, 8, u32::MAX), 3 => put32(&mut data, 12, u32::MAX),
            4 => put32(&mut data, 300, u32::MAX), 5 => put32(&mut data, 286, u32::MAX),
            6 => put32(&mut data, 188, 22), 7 => put32(&mut data, 192, 99),
            8 => data[299] = 1, // Auxiliary symbol extends beyond declared symbol table.
            9 => put32(&mut data, 84, 0), // Missing relocation for pdata unwind word.
            10 => data[178] = 255, // Unwind slots extend beyond backed xdata.
            11 => data[281] = 1, // External-helper relocation now points to an auxiliary entry.
            _ => unreachable!(),
        } cases.push(data);
    }
    for (index, data) in cases.iter().enumerate() {
        for (listing, gate, count) in [(CALL, "rejected", 1), (NO_CALL, "passed", 0)] {
            let result = report(data, listing, 17); assert_eq!(result.field("status").string(), "unavailable", "case {index}");
            assert!(!result.field("diagnostic_error").string().is_empty()); assert_eq!(result.field("prelink_call_gate").string(), gate);
            assert_eq!(result.field("disassembly_call_count").number(), count);
        }
    }
}

#[test]
fn unwind_forms_report_allocation_and_pushes_without_new_admission_policy() {
    let mut data = fixture("unused"); put16(&mut data, 52, 0); data[148..153].fill(0x90);
    // UWOP_ALLOC_SMALL (128) + PUSH_NONVOL RBX (8), padded even slots.
    data[176..188].copy_from_slice(&[1, 8, 2, 0, 8, 0xf2, 1, 0x30, 0, 0, 0, 0]);
    let small = report(&data, NO_CALL, 4096); assert_complete(&small, "passed", 4096);
    assert_eq!(frame(&small).field("allocation_bytes").number(), 128); assert_eq!(frame(&small).field("push_bytes").number(), 8);
    assert_eq!(frame(&small).field("total_bytes").number(), 136);
    // UWOP_ALLOC_LARGE OpInfo=1 stores an unscaled u32 allocation: 4096.
    data[176..188].copy_from_slice(&[1, 8, 4, 0, 8, 0x11, 0, 0x10, 0, 0, 1, 0x30]);
    let large = report(&data, NO_CALL, 8); assert_complete(&large, "passed", 8);
    assert_eq!(frame(&large).field("allocation_bytes").number(), 4096); assert_eq!(frame(&large).field("push_bytes").number(), 8);
    assert_eq!(frame(&large).field("total_bytes").number(), 4104, "diagnostic does not replace the linked-image bound gate");
}

#[test]
fn report_json_escapes_symbol_names_and_control_characters() {
    let symbol = "odd\"\\\n\r\t\u{0001}é"; let result = report(&fixture(symbol), CALL, usize::MAX);
    assert_complete(&result, "rejected", usize::MAX); assert_eq!(call(&result).field("symbol").string(), symbol);
    assert_eq!(call(&result).field("classification").string(), "helper_call");
}

#[test]
fn retained_rejected_objects_distinguish_stack_probes_from_lifecycle_memset() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let output = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| root.join("artifacts/development-C019")).join("public-object-diagnostics");
    fs::create_dir_all(&output).unwrap();
    for (name, relative, process_name, classification, allocation, pushes, total, context) in [
        ("probe-ordinary", "artifacts/development-C016/attempt-01/regression/public-literals/poly/interned-O0-ordinary", "aud_process", "stack_probe", 4840, 64, 4904, 344),
        ("probe-events", "artifacts/development-C016/attempt-01/regression/public-literals/poly/interned-O0-events", "aud_process_events", "stack_probe", 4936, 64, 5000, 376),
        ("lifecycle-memset", "artifacts/development-C015/attempt-02/regression/public-ssa/poly/ssa-O3-ordinary", "aud_process", "helper_call", 2152, 64, 2216, 344),
    ] {
        let directory = root.join(relative); let bytes = fs::read(directory.join("public-llvm.obj")).unwrap();
        let listing = fs::read_to_string(directory.join("public-llvm.disassembly.txt")).unwrap();
        assert!(!directory.join("public-llvm.dll").exists(), "rejected historical control stays unlinked");
        let text = public::object_diagnostics(&bytes, &listing, context); let result = Json::parse(&text); assert_complete(&result, "rejected", context);
        let calls = result.field("calls").array(); assert!(!calls.is_empty());
        assert!(calls.iter().all(|call| call.field("classification").string() == classification));
        let process = result.field("object_unwind_frames").array().iter().find(|frame| frame.field("function").string() == process_name).unwrap();
        assert_eq!(process.field("allocation_bytes").number(), allocation); assert_eq!(process.field("push_bytes").number(), pushes);
        assert_eq!(process.field("total_bytes").number(), total);
        if name == "probe-events" {
            let ordinary = result.field("object_unwind_frames").array().iter().find(|frame| frame.field("function").string() == "aud_process").unwrap();
            assert_eq!(ordinary.field("allocation_bytes").number(), 4840); assert_eq!(ordinary.field("push_bytes").number(), 64);
            assert_eq!(ordinary.field("total_bytes").number(), 4904);
        }
        fs::write(output.join(format!("{name}.object-diagnostics.json")), text).unwrap();
    }
}
