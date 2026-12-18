//! Static body qualification. The frame has no prolog, return, or public ABI.
use super::{coff_with_tables, emit_table_body_mode, require_stereo_table_plan, Encoding, TableEncoding};
use crate::{native_public, plan::{Instruction, Plan}, public, table_audit, Result};
use musicalqlang::table_resource::sha256;
use std::{env, fmt::Write as _, fs, path::PathBuf};

const SOURCE: &str = include_str!("../../docs/development/C227/stereo_frame.aud");
const MONO: &str = include_str!("../../docs/development/C209/public_tables.aud");

fn stereo_frame(plan: &Plan) -> Result<TableEncoding> {
    require_stereo_table_plan(plan)?;
    let mut encoding = Encoding {
        bytes: Vec::new(),
        assembly: ".intel_syntax noprefix\n.text\n.globl mq_stereo_frame_probe\nmq_stereo_frame_probe:\n".into(),
    };
    let relocations = emit_table_body_mode(plan, &mut encoding, "stereo_frame", true)?;
    encoding.assembly = encoding.assembly.lines().map(|line| {
        if line.contains("ptr [rcx + ") { line.replacen("  ", "  {disp32} ", 1) }
        else { line.to_owned() }
    }).collect::<Vec<_>>().join("\n") + "\n";
    writeln!(encoding.assembly, ".section .rdata,\"dr\"\n.p2align 2").unwrap();
    for (id, table) in plan.tables.iter().enumerate() {
        writeln!(encoding.assembly, ".globl mq_table_{id}\nmq_table_{id}:").unwrap();
        for word in table { writeln!(encoding.assembly, "  .long {word}").unwrap(); }
    }
    Ok(TableEncoding { encoding, relocations })
}

fn find_operand(text: &[u8], opcode: [u8; 4], offset: u32) -> usize {
    let word = offset.to_le_bytes();
    let mut positions = text.windows(8).enumerate()
        .filter_map(|(index, bytes)| (bytes[..4] == opcode && bytes[4..] == word).then_some(index + 4));
    let position = positions.next().expect("exact framed operand missing");
    assert!(positions.next().is_none());
    position
}

#[test]
fn stereo_frame_binds_both_channels_and_exact_wrapped_tables() {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let result = stereo_frame(&plan).unwrap();
    let TableEncoding { encoding, relocations } = result;
    let text = &encoding.bytes;
    let sites = table_audit::audit_stereo_table_frame(&plan, text, &relocations).unwrap();
    assert_eq!(sites.iter().map(|site| site.resource).collect::<Vec<_>>(), [0, 1]);

    let left = plan.mode_offset() + 4;
    let right = left + 4;
    assert_eq!(left as usize, plan.context_words() * 4);
    assert_eq!(plan.values.iter().filter_map(|value| match value.instruction {
        Instruction::InputChannel(channel) => Some(channel),
        _ => None,
    }).collect::<Vec<_>>(), [0, 1]);
    let left_in = find_operand(text, [0xf3, 0x0f, 0x10, 0x81], left);
    let right_in = find_operand(text, [0xf3, 0x0f, 0x10, 0x81], right);
    let left_out = find_operand(text, [0xf3, 0x0f, 0x11, 0x81], left);
    let right_out = find_operand(text, [0xf3, 0x0f, 0x11, 0x81], right);
    assert!(left_in < left_out && right_in < left_out && left_out < right_out);

    let mut swapped = text.clone();
    swapped[left_in..left_in + 4].copy_from_slice(&right.to_le_bytes());
    swapped[right_in..right_in + 4].copy_from_slice(&left.to_le_bytes());
    let mut changed_output = text.clone();
    changed_output[right_out..right_out + 4].copy_from_slice(&left.to_le_bytes());
    let mut displaced = relocations.clone();
    displaced[0].offset += 1;
    let mut wrong_table = relocations.clone();
    wrong_table[0].resource = 1;
    for (bytes, rows, message) in [
        (&swapped, &relocations, "instruction mismatch"),
        (&changed_output, &relocations, "instruction mismatch"),
        (text, &displaced, "stereo frame table relocation binding"),
        (text, &wrong_table, "stereo frame table relocation binding"),
    ] {
        let error = table_audit::audit_stereo_table_frame(&plan, bytes, rows).unwrap_err();
        assert!(error.contains(message), "{error}");
    }

    let mono = musicalqlang::compile(MONO, None).unwrap();
    let mono_plan = public::lower(&mono).unwrap();
    assert!(stereo_frame(&mono_plan).is_err());
    let mono_layout = public::Layout::new(&mono, &mono_plan).unwrap();
    let ordinary = native_public::encode_tables(&mono_plan, &mono_layout).unwrap();
    let events = native_public::encode_tables_with_events(&mono_plan, &mono_layout).unwrap();
    assert_eq!(sha256(&ordinary.object), "f5a82d503112a4e71e8e9f4ef701f76340fad84fce42b5f68bae7d624bc83c00");
    assert_eq!(sha256(&events.object), "f07bd27857e1577315f4eca99dfe8fe09fe5da0310681146f379dd7cc007aab9");
    let stereo_layout = public::Layout::new(&program, &plan).unwrap();
    assert!(native_public::encode_tables(&plan, &stereo_layout).is_err());
    assert!(native_public::encode_tables_with_events(&plan, &stereo_layout).is_err());

    if let Some(out) = env::var_os("C227_CONSTRUCTION_OUT").map(PathBuf::from) {
        assert!(out.is_absolute());
        fs::create_dir(&out).unwrap();
        let symbol = [("mq_stereo_frame_probe", 0)];
        let object = coff_with_tables(&plan, text, &symbol, &relocations).unwrap();
        fs::write(out.join("stereo-frame.obj"), object).unwrap();
        fs::write(out.join("stereo-frame.s"), encoding.assembly).unwrap();
        fs::write(out.join("swapped-inputs.bin"), swapped).unwrap();
        fs::write(out.join("aliased-output.bin"), changed_output).unwrap();
        fs::write(out.join("wrong-table.obj"), coff_with_tables(&plan, text, &symbol, &wrong_table).unwrap()).unwrap();
        fs::write(out.join("displaced-table.txt"), format!("{displaced:?}\n")).unwrap();
        fs::write(out.join("facts.txt"), format!("frame_io_offsets=[{left}, {right}]\n{sites:#?}\n")).unwrap();
    }
}
