use musicalqcompiler::{compile, lanes, llvm_lanes, public};

const TONE_B: &str = include_str!("../docs/development/C163/phase_to_sine_quad.aud");
const PACKED: lanes::Options = lanes::Options { pack_outputs: true, ..lanes::Options::ALL };

#[test]
fn tone_b_outputs_form_one_typed_vector_without_a_mix() {
    let plan = compile(TONE_B, Some("EarthquakeToneBQuadWitness")).unwrap();
    let (ordinary_ir, ordinary) = llvm_lanes::emit_public_body(&plan, lanes::Options::ALL).unwrap();
    let (packed_ir, packed) = llvm_lanes::emit_public_body(&plan, PACKED).unwrap();
    let output = &plan.channels.as_ref().unwrap().outputs;
    assert_eq!(ordinary.vectors, 0);
    assert_eq!(packed.vectors, 1);
    assert!(packed.states.is_empty() && packed.skips.is_empty());
    assert_eq!(packed.classes.len(), 38);
    assert_eq!(&packed.classes.last().unwrap().members, output);
    assert!(output.iter().all(|v| packed.extracts.contains(v)));
    assert_eq!(packed.classes.iter().filter(|class| class.ty == musicalqcompiler::plan::ScalarType::Bool).count(), 3);
    let vector_mul = "call <4 x float> @llvm.experimental.constrained.fmul.v4f32";
    assert!(packed_ir.contains(vector_mul));
    assert!(!ordinary_ir.contains(vector_mul));
    assert!(packed.dump().contains("packed outputs: four channels, 38 classes"));
}

#[test]
fn an_explicit_pack_refuses_unequal_cones_and_state() {
    let different = TONE_B.replace("tone_b_sine(phase_3);", "tone_b_sine(phase_3) * 0.5;");
    let different = compile(&different, Some("EarthquakeToneBQuadWitness")).unwrap();
    assert!(lanes::plan(&different, PACKED).unwrap_err().contains("cannot pack four output lanes"));
    assert!(lanes::plan(&different, lanes::Options::ALL).is_ok());

    let stateful = TONE_B.replace("    input phase_0: sample;", "    state previous: f32 = 0.0;\n    input phase_0: sample;")
        .replace("        sine_0 =", "        previous <- phase_0;\n        sine_0 =");
    let stateful = compile(&stateful, Some("EarthquakeToneBQuadWitness")).unwrap();
    assert!(lanes::plan(&stateful, PACKED).unwrap_err().contains("require stateless"));
}

#[test]
fn packing_does_not_enable_internal_or_public_event_emission() {
    let entry = Some("EarthquakeToneBQuadWitness");
    let plan = compile(TONE_B, entry).unwrap();
    assert!(llvm_lanes::emit(&plan, PACKED).unwrap_err().contains("require a public SSA build"));
    let program = musicalqlang::compile(TONE_B, entry).unwrap();
    let requested_directory = std::path::Path::new("no-c163-output-for-refused-events");
    let refusal = llvm_lanes::build_public(&program, PACKED, requested_directory, 3, true, public::LlvmOptions::default());
    assert!(refusal.err().unwrap().contains("require the six-export public ABI"));
}
