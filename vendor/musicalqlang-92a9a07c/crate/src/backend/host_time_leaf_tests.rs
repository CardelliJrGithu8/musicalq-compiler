use super::{module_identity, node_ir, run, HostTimeAdmission, HostTimeBackend, Lowering, LAYOUT, TARGET};
use crate::host::{Event, HostTimeModule, HostTimeProjectionError, HostTimeRow, HostTimeSegment, Module};
use crate::ir::{HostTimeField::*, HostTimeFields, Node, Op, Program, Rate, Type, Value, Write};
use crate::rate_profile::NativeRateProfile;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
fn j002_emit_linkable_typed_row_control() {
    let fields = [Tempo, TempoValid, Playing, PlayingValid, Beat, BeatPhase, BeatValid, Generation];
    let mut p = crate::compile("processor Hold { output y: sample; process { y = 0.0; } }", None).unwrap();
    p.host_time = HostTimeFields::from_bits(u8::MAX);
    let first = p.nodes.len();
    for field in fields {
        p.nodes.push(Node { op: Op::HostTime(field), ty: field.ty(), rate: Rate::Sample, span: Default::default(), owner: None });
    }
    p.verify().unwrap();

    let mut text = format!("target triple = \"{TARGET}\"\ntarget datalayout = \"{LAYOUT}\"\n");
    text.push_str("define dllexport void @j002_extract(ptr %rows, i64 %frame, ptr %out, float %scale) nounwind uwtable {\nentry:\n");
    for (k, field) in fields.into_iter().enumerate() {
        let index = first + k;
        node_ir(&mut text, &p, index, false);
        writeln!(text, "  %dst{k} = getelementptr i32, ptr %out, i64 {k}").unwrap();
        match field.ty() {
            Type::F32 => writeln!(text, "  %scaled{k} = fmul float %v{index}, %scale\n  store float %scaled{k}, ptr %dst{k}, align 4").unwrap(),
            Type::I32 => writeln!(text, "  store i32 %v{index}, ptr %dst{k}, align 4").unwrap(),
            Type::Bool => writeln!(text, "  %word{k} = zext i1 %v{index} to i32\n  store i32 %word{k}, ptr %dst{k}, align 4").unwrap(),
        }
    }
    text.push_str("  ret void\n}\n");
    assert_eq!(text.matches("load i32").count(), fields.len());
    assert_eq!(text.matches("bitcast i32").count(), 2);
    assert_eq!(text.matches("icmp ne i32").count(), 4);
    println!("J002_LLVM_BEGIN\n{text}J002_LLVM_END");
}

#[test]
fn j002_emit_linkable_preflight_control() {
    let mut text = format!("target triple = \"{TARGET}\"\ntarget datalayout = \"{LAYOUT}\"\n");
    text.push_str("define dllexport i32 @j002_preflight(ptr %rows, i32 %row_count, i32 %frames, ptr %span, i64 %span_bytes, ptr %effect) nounwind uwtable {\nentry:\n");
    text.push_str("  %count.equal = icmp eq i32 %row_count, %frames\n  %frames.bounded = icmp ule i32 %frames, 4096\n  %count.ok = and i1 %count.equal, %frames.bounded\n  br i1 %count.ok, label %count.ok.block, label %refused\ncount.ok.block:\n  %zero = icmp eq i32 %frames, 0\n  br i1 %zero, label %done, label %extent\nextent:\n  %span.start = ptrtoint ptr %span to i64\n  %span.end = add i64 %span.start, %span_bytes\n");
    super::host_time::extents(&mut text, &[("%span.start", "%span.end")], "scan", "refused");
    text.push_str("scan:\n");
    super::host_time::words(&mut text, "scan", "apply", "refused");
    text.push_str("apply:\n  store i32 42, ptr %effect, align 4\n  br label %done\ndone:\n  ret i32 0\nrefused:\n  ret i32 6\n}\n");
    println!("J002_PREFLIGHT_BEGIN\n{text}J002_PREFLIGHT_END");
}

fn refuse_unadmitted_families(area: &Path, valid: &str, program: &Program, admission: &HostTimeAdmission) {
    std::fs::create_dir(area).unwrap();
    let extra_ordinary = format!("{valid}\ndefine dllexport i32 @aud_process(ptr %state, ptr %input, ptr %output, i32 %frames) nounwind {{\n  ret i32 1\n}}\n");
    let without_query = valid.replacen("define dllexport i32 @aud_query_host_time_v1(", "define internal i32 @aud_query_host_time_v1(", 1);
    let substituted_process = valid.replacen("@aud_process_host_time_events_v1(", "@aud_process_channels_events(", 1);
    assert_ne!(without_query, valid);
    assert_ne!(substituted_process, valid);
    for (name, text) in [("mixed", extra_ordinary), ("missing-query", without_query), ("foreign-process", substituted_process)] {
        let ir = area.join(format!("{name}.ll"));
        let object = area.join(format!("{name}.obj"));
        let dll = area.join(format!("{name}.dll"));
        std::fs::write(&ir, text).unwrap();
        run(Command::new("clang").args(["--no-default-config", "-x", "ir", "--target=x86_64-pc-windows-msvc", "-O3", "-Wno-override-module", "-c"])
            .arg(&ir).arg("-o").arg(&object)).unwrap();
        run(Command::new("lld-link").args(["/dll", "/noentry", "/nodefaultlib", "/machine:x64", "/Brepro"])
            .arg(format!("/out:{}", dll.display())).arg(&object)).unwrap();
        let error = unsafe { HostTimeModule::load(&dll, program, admission) }.err().unwrap();
        assert_eq!(error, "host-time DLL export family is mixed, foreign or incomplete");
        let legacy = unsafe { Module::load(&dll) }.err().unwrap();
        assert_eq!(legacy, "host-time modules require the explicit admitted loader");
        println!("J002_FAMILY_REFUSED {name} {error}");
    }
}

#[test]
fn j002_emit_context_only_dsp_controls() {
    fn add(p: &mut Program, op: Op, ty: Type, rate: Rate) -> usize {
        let owner = match op {
            Op::State(index) => Some(p.states[index].owner.clone()),
            Op::Parameter(index) => Some(p.params[index].owner.clone()),
            _ => None,
        };
        let index = p.nodes.len();
        p.nodes.push(Node { op, ty, rate, span: Default::default(), owner });
        index
    }

    let output = std::env::var_os("MQ_J002_AUDITED_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("mq-j002-audited-{}", std::process::id())));
    assert!(!output.exists());
    let mut prior: Option<PathBuf> = None;
    for stereo in [false, true] {
        let extra_output = if stereo { "output right: sample;" } else { "" };
        let extra_value = if stereo { "right = 0.25;" } else { "" };
        let src = format!("processor Main {{ input dry: sample; param level: f32 = 1.0; state previous: f32 = 0.0; output left: sample; {extra_output} process {{ left = dry; previous <- level; {extra_value} }} }}");
        let mut p = crate::compile(&src, None).unwrap();
        p.host_time = HostTimeFields::from_bits(if stereo { 0xa5 } else { 1 });
        let dry = add(&mut p, Op::Input(0), Type::F32, Rate::Sample);
        let tempo = add(&mut p, Op::HostTime(Tempo), Type::F32, Rate::Sample);
        let level = add(&mut p, Op::Parameter(0), Type::F32, Rate::Parameter);
        let scaled = add(&mut p, Op::Binary("*".into(), tempo, level), Type::F32, Rate::Sample);
        let left = add(&mut p, Op::Binary("+".into(), scaled, dry), Type::F32, Rate::Sample);
        p.outputs[0].node = left;
        p.writes = vec![Write { slot: 0, value: left, span: Default::default(), owner: p.states[0].owner.clone() }];
        if stereo {
            let generation = add(&mut p, Op::HostTime(Generation), Type::I32, Rate::Sample);
            let expected = add(&mut p, Op::Constant(Value::I32(0x0100_0001)), Type::I32, Rate::Constant);
            let matches = add(&mut p, Op::Binary("==".into(), generation, expected), Type::Bool, Rate::Sample);
            let playing = add(&mut p, Op::HostTime(Playing), Type::Bool, Rate::Sample);
            let choose_old = add(&mut p, Op::Binary("&&".into(), matches, playing), Type::Bool, Rate::Sample);
            let previous = add(&mut p, Op::State(0), Type::F32, Rate::Sample);
            let phase = add(&mut p, Op::HostTime(BeatPhase), Type::F32, Rate::Sample);
            let right = add(&mut p, Op::Select(choose_old, previous, phase), Type::F32, Rate::Sample);
            p.outputs[1].node = right;
        }
        p.verify().unwrap();
        p.eliminate_dead().unwrap();
        let shape = if stereo { "stereo" } else { "mono" };
        for hoist in [false, true] {
            let mode = if hoist { "hoisted" } else { "per-frame" };
            let lowering = Lowering { hoist, events: true, skip: false, schedule: false };
            let text = lowering.lower_selected_family(&p, NativeRateProfile::NativeV1, super::NativeFamily::HostTime).unwrap();
            assert!(text.contains("@aud_query_host_time_v1(") && text.contains("@aud_process_host_time_events_v1("));
            for legacy in ["@aud_process(", "@aud_process_events(", "@aud_process_channels(", "@aud_process_channels_events("] {
                assert!(!text.contains(legacy));
            }
            println!("J002_DSP_BEGIN {shape} {mode} {}\n{text}J002_DSP_END", module_identity(&p).unwrap());
            let backend = HostTimeBackend { hoisted: hoist };
            for opt in [0, 3] {
                let target = output.join(format!("{shape}-{mode}-o{opt}"));
                let result = backend.build_admitted(&p, &target, "context", opt)
                    .unwrap_or_else(|error| panic!("{shape}/{mode}/O{opt}: {error}"));
                assert!(!result.artifacts.event_extension);
                let dll = result.artifacts.library.as_ref().unwrap();
                let legacy_refusal = unsafe { Module::load(dll) }.err().unwrap();
                assert_eq!(legacy_refusal, "host-time modules require the explicit admitted loader");
                let module = unsafe { HostTimeModule::load(dll, &p, &result.admission) }.unwrap();
                assert_eq!(module.context_requirements().field_mask, u32::from(p.host_time.bits()));
                assert_eq!(module.requirements().output_count as usize, p.outputs.len());
                if !stereo && !hoist && opt == 0 {
                    refuse_unadmitted_families(&output.join("family-controls"), &result.admission.ir, &p, &result.admission);
                }
                let mut wrong_program = p.clone();
                wrong_program.host_time = HostTimeFields::from_bits(p.host_time.bits() | 2);
                let rejected = unsafe { HostTimeModule::load(dll, &wrong_program, &result.admission) }.err().unwrap();
                assert_eq!(rejected, "host-time Program differs from exact artifact admission");
                if let Some(other) = prior.as_ref() {
                    let rejected = unsafe { HostTimeModule::load(other, &p, &result.admission) }.err().unwrap();
                    assert_eq!(rejected, "host-time DLL bytes differ from exact artifact admission");
                }
                prior = Some(dll.to_path_buf());

                let mut processing = module.instance(48000.0, 1).unwrap();
                let row = HostTimeRow { flags: 9, tempo_bits: 120.0f32.to_bits(), beat: 0,
                    phase_bits: 0.25f32.to_bits(), generation: 1 };
                let event = Event { offset: 0, index: 0, value: 0.5 };
                let mut left = [-99.0];
                let mut right = [-99.0];
                let mut native = [&mut left[..], &mut right[..]];
                let outs = &mut native[..p.outputs.len()];
                assert_eq!(processing.process_channels(&[&[1.0]], outs, &[event], &[row]), 0);
                assert_eq!(outs[0][0].to_bits(), 61.0f32.to_bits());
                if stereo { assert_eq!(outs[1][0].to_bits(), 0.25f32.to_bits()); }
                let held = processing.state_bits().to_vec();
                let poisoned = HostTimeRow { phase_bits: 0x8000_0000, ..row };
                assert_eq!(processing.process_channels(&[&[2.0]], outs, &[Event { value: 0.25, ..event }], &[poisoned]), 6);
                assert_eq!(processing.state_bits(), &held);
                assert_eq!(outs[0][0].to_bits(), 61.0f32.to_bits());

                let mut projected = module.instance(48000.0, 2).unwrap();
                let timeline = HostTimeSegment { anchor_frame: -32, anchor_beat: Some(-0.25), bpm: Some(120.0),
                    playing: Some(true), generation: 0x0100_0001 };
                let mut rows = [HostTimeRow::default(); 2];
                projected.project_rows(timeline, -32, &mut rows).unwrap();
                let expected = HostTimeRow { flags: 15, tempo_bits: 0x42f0_0000, beat: -1,
                    phase_bits: 0x3f40_0000, generation: 0x0100_0001 };
                assert_eq!(rows, [expected, HostTimeRow { phase_bits: 0x3f40_02bb, ..expected }]);
                let mut split = [HostTimeRow::default(); 1];
                projected.project_rows(timeline, -31, &mut split).unwrap();
                assert_eq!(split[0], rows[1]);
                let mut too_many = [expected; 3];
                assert_eq!(projected.project_rows(timeline, -32, &mut too_many), Err(HostTimeProjectionError::FrameCapacity));
                assert_eq!(too_many, [expected; 3]);
                let mut left_pair = [-99.0; 2];
                let mut right_pair = [-99.0; 2];
                let mut pair = [&mut left_pair[..], &mut right_pair[..]];
                assert_eq!(projected.process_channels(&[&[1.0, 2.0]], &mut pair[..p.outputs.len()], &[event], &rows), 0);
                assert_eq!(left_pair.map(f32::to_bits), [61.0f32.to_bits(), 62.0f32.to_bits()]);
                if stereo { assert_eq!(right_pair.map(f32::to_bits), [0, 61.0f32.to_bits()]); }
                println!("J002_AUDITED {shape} {mode} {opt} {}", target.display());
            }
        }
    }
}
