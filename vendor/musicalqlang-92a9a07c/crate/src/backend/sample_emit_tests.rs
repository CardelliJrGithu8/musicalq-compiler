use super::{lower_sample_bank, Backend, Llvm};
use crate::ir::{Node, Op, Program, Rate, SampleAddress, SampleBankShape, Type};
use std::fs;

fn add(program: &mut Program, op: Op, ty: Type, rate: Rate, owner: Option<String>) -> usize {
    let index = program.nodes.len();
    program.nodes.push(Node { op, ty, rate, span: Default::default(), owner });
    index
}

fn sampler(stereo: bool) -> (Program, String) {
    let additional_output = if stereo { "output right: sample;" } else { "" };
    let additional_assignment = if stereo { "right = dry;" } else { "" };
    let source = format!("processor Main {{ input dry: sample; param gain: f32 = 1.0; state pos: i32 = -2; output left: sample; {additional_output} process {{ left = dry; {additional_assignment} pos <- pos + 1; }} }}");
    let mut program = crate::compile(&source, None).unwrap();
    let ordinary = Llvm.lower(&program).unwrap();
    assert!(lower_sample_bank(&program, true).is_err());
    program.sample_bank = SampleBankShape::new(2, 3);
    let owner = program.states[0].owner.clone();
    let index = add(&mut program, Op::State(0), Type::I32, Rate::Sample, Some(owner));
    let left = add(&mut program, Op::SampleRead { lane: 0, index, address: SampleAddress::Clamp }, Type::F32, Rate::Sample, None);
    program.outputs[0].node = left;
    if stereo {
        let right = add(&mut program, Op::SampleRead { lane: 1, index, address: SampleAddress::Wrap }, Type::F32, Rate::Sample, None);
        let owner = program.params[0].owner.clone();
        let gain = add(&mut program, Op::Parameter(0), Type::F32, Rate::Parameter, Some(owner));
        let scaled = add(&mut program, Op::Binary("*".into(), right, gain), Type::F32, Rate::Sample, None);
        program.outputs[1].node = scaled;
    }
    program.eliminate_dead().unwrap();
    (program, ordinary)
}

#[test]
fn j011_generated_family_is_exclusive_and_schedules_typed_reads() {
    let destination = std::env::var_os("MQ_J011_EMISSION").map(std::path::PathBuf::from);
    for stereo in [false, true] {
        let (program, ordinary) = sampler(stereo);
        let shape = if stereo { "stereo" } else { "mono" };
        if let Some(directory) = &destination {
            fs::write(directory.join(format!("ordinary-{shape}.ll")), ordinary).unwrap();
        }
        for hoisted in [false, true] {
            let llvm = lower_sample_bank(&program, hoisted).unwrap();
            assert!(llvm.contains("@aud_query_sample_bank_v1(") && llvm.contains("@aud_process_sample_bank_events_v1("));
            assert!(llvm.contains("%sb.scan") && llvm.contains("%badbank") && llvm.contains("load i32, ptr %sb."));
            assert_eq!(llvm.contains(".wrap.0.remainder"), stereo);
            assert!(!llvm.contains("srem i32"));
            for old in ["@aud_process(", "@aud_process_channels(", "@aud_process_events(", "@aud_process_channels_events("] {
                assert!(!llvm.contains(old));
            }
            if let Some(directory) = &destination {
                let name = format!("sample-{shape}-{}.ll", if hoisted { "hoisted" } else { "per-frame" });
                fs::write(directory.join(name), llvm).unwrap();
            }
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn j011_audited_sample_loader_pins_code_and_ordered_lease() {
    use super::SampleBankBackend;
    use crate::host::{sample_bank::{SampleBankModule, SampleBankRestoreError}, Event, Module};
    use crate::sample_bank::PreparedSampleBank;
    use std::path::PathBuf;

    let root = std::env::var_os("MQ_J011_ADMISSION").map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("mq-j011-audited-{}", std::process::id())));
    fs::create_dir(&root).unwrap();
    let data = vec![0x80000000, 0x3f800000, 0x40000000, 0x40800000, 0x40a00000, 0x40c00000];
    let mut previous_dll: Option<PathBuf> = None;
    for stereo in [false, true] {
        let (program, _) = sampler(stereo);
        for hoisted in [false, true] {
            for opt in [0, 3] {
                let directory = root.join(format!("{stereo}-{hoisted}-{opt}"));
                let backend = SampleBankBackend { hoisted };
                let build = backend.build_admitted(&program, &directory, "sample", opt).unwrap();
                assert!(!build.artifacts.event_extension);
                assert!(backend.build_admitted(&program, &directory, "sample", opt).is_err());
                let dll = build.artifacts.library.as_ref().unwrap();
                assert_eq!(unsafe { Module::load(dll) }.err().unwrap(), "sample bank modules require the explicit admitted loader");
                let selected = unsafe { SampleBankModule::load(dll, &program, &build.admission) }.unwrap();
                assert_eq!(selected.shape_words(), [1, 32, 2, 1, 4, 1, 3, 0]);
                assert_eq!(selected.requirements().output_count, if stereo { 2 } else { 1 });
                let mut wrong_program = program.clone();
                wrong_program.sample_bank = SampleBankShape::new(3, 3);
                assert_eq!(unsafe { SampleBankModule::load(dll, &wrong_program, &build.admission) }.err().unwrap(),
                           "sample bank Program differs from exact artifact admission");
                if let Some(other) = &previous_dll {
                    assert_eq!(unsafe { SampleBankModule::load(other, &program, &build.admission) }.err().unwrap(),
                               "sample bank DLL bytes differ from exact artifact admission");
                }
                previous_dll = Some(dll.clone());

                let bank = PreparedSampleBank::prepare(44100.0, 3, 2, data.clone()).unwrap();
                let same = PreparedSampleBank::prepare(44100.0, 3, 2, data.clone()).unwrap();
                let changed = PreparedSampleBank::prepare(48000.0, 3, 2, data.clone()).unwrap();
                assert_ne!(bank.channel(0).unwrap().as_ptr(), same.channel(0).unwrap().as_ptr());
                assert!(selected.instance(48000.0, 9, bank.bind(&[0]).unwrap()).is_err());
                let separately_loaded = unsafe { SampleBankModule::load(dll, &program, &build.admission) }.unwrap();
                let mut active = selected.instance(48000.0, 9, bank.bind(&[0, 1]).unwrap()).unwrap();
                let mut reordered = selected.instance(48000.0, 9, bank.bind(&[1, 0]).unwrap()).unwrap();
                let mut changed_rate = selected.instance(48000.0, 9, changed.bind(&[0, 1]).unwrap()).unwrap();
                let mut equivalent = selected.instance(48000.0, 9, same.bind(&[0, 1]).unwrap()).unwrap();
                let mut different_owner = separately_loaded.instance(48000.0, 9, same.bind(&[0, 1]).unwrap()).unwrap();
                drop(bank);
                assert_eq!(active.binding_digest(), equivalent.binding_digest());

                let mut left = [0.0f32; 2];
                let mut right = [0.0f32; 2];
                let mut outs: [&mut [f32]; 2] = [&mut left, &mut right];
                let events = [Event { offset: 0, index: 0, value: 0.125 }, Event { offset: 0, index: 0, value: 0.5 }];
                let output_lanes = selected.requirements().output_count as usize;
                assert_eq!(active.process_channels(&[&[0.0; 2]], &mut outs[..output_lanes], &events), 0);
                assert_eq!(left.map(f32::to_bits), [0x80000000; 2]);
                if stereo { assert_eq!(right, [2.5, 3.0]); }
                let checkpoint = active.checkpoint();
                let persistent = active.checkpoint_bytes().unwrap();
                let session = active.resource_session_bytes().unwrap();
                assert!(separately_loaded.restore_checkpoint_bytes(&persistent, same.bind(&[1, 0]).unwrap()).is_err());
                assert!(separately_loaded.restore_checkpoint_bytes(&persistent, changed.bind(&[0, 1]).unwrap()).is_err());
                let mut reopened = separately_loaded.restore_checkpoint_bytes(&persistent, same.bind(&[0, 1]).unwrap()).unwrap();
                let mut resumed = separately_loaded.restore_resource_session(&session, &same).unwrap();
                assert_eq!(reopened.state_bits(), active.state_bits());
                assert_eq!(resumed.state_bits(), active.state_bits());
                if stereo && hoisted && opt == 3 {
                    let saved = directory.join("persisted-resource.bin");
                    fs::write(&saved, &persistent).unwrap();
                    assert_eq!(fs::read(saved).unwrap(), persistent);
                    let recipe = same.bind(&[0, 1]).unwrap().recipe_bytes().unwrap();
                    fs::write(directory.join("persisted-resource.audlease"), &recipe).unwrap();
                    fs::write(directory.join("persisted-resource.audsession"), &session).unwrap();
                    let child = std::process::Command::new(std::env::current_exe().unwrap())
                        .args(["--exact", "backend::sample_emit_tests::j011_resumes_sample_in_fresh_process", "--nocapture", "--test-threads=1"])
                        .env("MQ_J011_CHILD_SAMPLE", &directory)
                        .env("MQ_J011_CHILD_SAMPLE_IMAGE", crate::table_resource::sha256(&build.admission.image))
                        .output().unwrap();
                    fs::write(directory.join("child.stdout"), &child.stdout).unwrap();
                    fs::write(directory.join("child.stderr"), &child.stderr).unwrap();
                    assert!(child.status.success() && String::from_utf8_lossy(&child.stdout).contains("J011_SAMPLE_RECIPE_DISK_RESUME exact_words=6"));
                    assert!(String::from_utf8_lossy(&child.stdout).contains("J011_RESOURCE_SESSION_DISK_RESUME exact_words=6"));
                }
                for rejected in [&mut reordered, &mut changed_rate] {
                    let before = rejected.state_bits().to_vec();
                    assert_eq!(rejected.restore_checkpoint(&checkpoint), Err(SampleBankRestoreError::LeaseMismatch));
                    assert_eq!(rejected.state_bits(), &before);
                }
                let before = different_owner.state_bits().to_vec();
                assert_eq!(different_owner.restore_checkpoint(&checkpoint), Err(SampleBankRestoreError::ModuleMismatch));
                assert_eq!(different_owner.state_bits(), &before);

                equivalent.restore_checkpoint(&checkpoint).unwrap();
                assert_eq!(active.state_bits(), equivalent.state_bits());
                for instance in [&mut active, &mut equivalent, &mut reopened, &mut resumed] {
                    let mut left = [0.0f32; 3];
                    let mut right = [0.0f32; 3];
                    let mut outs: [&mut [f32]; 2] = [&mut left, &mut right];
                    assert_eq!(instance.process_channels(&[&[0.0; 3]], &mut outs[..output_lanes], &[]), 0);
                    assert_eq!(left.map(f32::to_bits), [0x80000000, 0x3f800000, 0x40000000]);
                    if stereo { assert_eq!(right, [2.0, 2.5, 3.0]); }
                }
                let before = active.state_bits().to_vec();
                let (mut l, mut r) = ([], []);
                let mut outs: [&mut [f32]; 2] = [&mut l, &mut r];
                assert_eq!(active.process_channels(&[&[]], &mut outs[..output_lanes], &[]), 0);
                assert_eq!(active.state_bits(), &before);
                println!("J011_AUDITED stereo={stereo} hoisted={hoisted} opt={opt} exact_pcm_words={} lease_refusals=2 owner_refusal=1", 11 * output_lanes);
                println!("J011_RESOURCE_SESSION family=sample-bank stereo={stereo} hoisted={hoisted} opt={opt} resumed_words={}", 3 * output_lanes);
            }
        }
    }
    let (program, _) = sampler(false);
    check_linked_refusals(&root, &program);
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn j011_resumes_sample_in_fresh_process() {
    use crate::backend::{SampleBankAdmission, SampleBankBackend};
    use crate::host::sample_bank::SampleBankModule;
    use crate::sample_bank::PreparedSampleBank;
    let Some(path) = std::env::var_os("MQ_J011_CHILD_SAMPLE") else { return; };
    let directory = std::path::PathBuf::from(path);
    let (program, _) = sampler(true);
    let backend = SampleBankBackend { hoisted: true };
    let image_path = directory.join("sample.dll");
    let image = fs::read(&image_path).unwrap();
    assert_eq!(crate::table_resource::sha256(&image), std::env::var("MQ_J011_CHILD_SAMPLE_IMAGE").unwrap());
    let admission = SampleBankAdmission { backend, ir: fs::read_to_string(directory.join("sample.ll")).unwrap(), image };
    let module = unsafe { SampleBankModule::load(&image_path, &program, &admission) }.unwrap();
    let bank = PreparedSampleBank::prepare(44100.0, 3, 2, vec![0x80000000, 0x3f800000, 0x40000000, 0x40800000, 0x40a00000, 0x40c00000]).unwrap();
    let record = fs::read(directory.join("persisted-resource.bin")).unwrap();
    let recipe = fs::read(directory.join("persisted-resource.audlease")).unwrap();
    let session = fs::read(directory.join("persisted-resource.audsession")).unwrap();
    let mut instance = module.restore_checkpoint_with_recipe(&record, &bank, &recipe).unwrap();
    let mut resumed = module.restore_resource_session(&session, &bank).unwrap();
    assert_eq!(instance.state_bits(), resumed.state_bits());
    for active in [&mut instance, &mut resumed] {
        let mut left = [0.0f32; 3];
        let mut right = [0.0f32; 3];
        assert_eq!(active.process_channels(&[&[0.0; 3]], &mut [&mut left, &mut right], &[]), 0);
        assert_eq!(left.map(f32::to_bits), [0x80000000, 0x3f800000, 0x40000000]);
        assert_eq!(right, [2.0, 2.5, 3.0]);
    }
    println!("J011_SAMPLE_RECIPE_DISK_RESUME exact_words=6 pid={}", std::process::id());
    println!("J011_RESOURCE_SESSION_DISK_RESUME exact_words=6 pid={}", std::process::id());
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn j011_prepared_sample_and_scratch_share_one_admitted_process() {
    use super::SampleBankBackend;
    use crate::host::{sample_bank::SampleBankModule, Event};
    use crate::ir::{ScratchSlot, ScratchWrite, Value};
    use crate::sample_bank::PreparedSampleBank;
    use std::path::PathBuf;

    let root = std::env::var_os("MQ_J011_COMBINED").map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("mq-j011-combined-{}", std::process::id())));
    fs::create_dir(&root).unwrap();
    for stereo in [false, true] {
        let (mut p, _) = sampler(stereo);
        p.scratch.push(ScratchSlot { name: "Main.memory".into(), owner: "Main".into(), capacity: 1, span: Default::default() });
        let index = add(&mut p, Op::Constant(Value::I32(0)), Type::I32, Rate::Constant, None);
        let old = add(&mut p, Op::ScratchRead { slot: 0, index }, Type::F32, Rate::Sample, Some("Main".into()));
        let write = p.outputs[0].node;
        p.outputs[0].node = old;
        p.scratch_writes.push(ScratchWrite { slot: 0, index, value: write, when: None, span: Default::default(), owner: "Main".into() });
        p.eliminate_dead().unwrap();
        assert_eq!(p.state_bytes(), 32);
        let offset = p.scratch_word(0);
        let bank = PreparedSampleBank::prepare(44100.0, 3, 2, vec![0x80000000, 0x3f800000, 0x40000000, 0x40800000, 0x40a00000, 0x40c00000]).unwrap();
        let lanes = if stereo { 2 } else { 1 };
        for hoisted in [false, true] {
            for opt in [0, 3] {
                let directory = root.join(format!("combined-{stereo}-{hoisted}-{opt}"));
                let compiled = SampleBankBackend { hoisted }.build_admitted(&p, &directory, "combined", opt).unwrap();
                let dll = compiled.artifacts.library.as_ref().unwrap();
                let module = unsafe { SampleBankModule::load(dll, &p, &compiled.admission) }.unwrap();
                let fresh = unsafe { SampleBankModule::load(dll, &p, &compiled.admission) }.unwrap();
                let mut wrong_layout = p.clone();
                wrong_layout.scratch[0].capacity = 2;
                assert_eq!(unsafe { SampleBankModule::load(dll, &wrong_layout, &compiled.admission) }.err().unwrap(),
                           "sample bank Program differs from exact artifact admission");
                let mut active = module.instance(48000.0, 9, bank.bind(&[0, 1]).unwrap()).unwrap();
                let mut left = [0.0; 3];
                let mut right = [0.0; 3];
                let mut outputs: [&mut [f32]; 2] = [&mut left, &mut right];
                let gain = [Event { offset: 0, index: 0, value: 0.125 }, Event { offset: 0, index: 0, value: 0.5 }];
                assert_eq!(active.process_channels(&[&[0.0; 3]], &mut outputs[..lanes], &gain), 0);
                assert_eq!(left.map(f32::to_bits), [0, 0x80000000, 0x80000000]);
                if stereo { assert_eq!(right, [2.5, 3.0, 2.0]); }
                assert_eq!(active.state_bits()[offset], 0x80000000);
                let persisted = active.checkpoint_bytes().unwrap();
                assert!(persisted.starts_with(b"musicalq-native-resource-checkpoint 1\nfamily sample-bank+scratch\n"));
                assert!(fresh.restore_checkpoint_bytes(&persisted, bank.bind(&[1, 0]).unwrap()).is_err());
                let recipe = bank.bind(&[0, 1]).unwrap().recipe_bytes().unwrap();
                let swapped = bank.bind(&[1, 0]).unwrap().recipe_bytes().unwrap();
                let wrong_shape = bank.bind(&[0]).unwrap().recipe_bytes().unwrap();
                assert_eq!(fresh.restore_checkpoint_with_recipe(&persisted, &bank, &wrong_shape).err().unwrap(),
                    "sample lease recipe refused (Shape)");
                assert_eq!(fresh.restore_checkpoint_with_recipe(&persisted, &bank, &swapped).err().unwrap(),
                    "resource checkpoint image, lowering, layout or lease differs");
                let mut restored = fresh.restore_checkpoint_with_recipe(&persisted, &bank, &recipe).unwrap();
                let session = active.resource_session_bytes().unwrap();
                let mut resumed = fresh.restore_resource_session(&session, &bank).unwrap();
                assert_eq!(restored.state_bits(), active.state_bits());
                assert_eq!(resumed.state_bits(), active.state_bits());
                for instance in [&mut active, &mut restored, &mut resumed] {
                    let mut left = [0.0; 3];
                    let mut right = [0.0; 3];
                    let mut outputs: [&mut [f32]; 2] = [&mut left, &mut right];
                    assert_eq!(instance.process_channels(&[&[0.0; 3]], &mut outputs[..lanes], &[]), 0);
                    assert_eq!(left.map(f32::to_bits), [0x80000000, 0x3f800000, 0x40000000]);
                    if stereo { assert_eq!(right, [2.5, 3.0, 2.0]); }
                }
                assert_eq!(active.state_bits(), restored.state_bits());
                assert_eq!(active.state_bits(), resumed.state_bits());
                assert_eq!(active.state_bits()[offset], 0x40000000);
                fs::write(directory.join("combined.checkpoint.bin"), persisted).unwrap();
                fs::write(directory.join("combined.audlease"), recipe).unwrap();
                fs::write(directory.join("combined.audsession"), session).unwrap();
                println!("J011_COMBINED stereo={stereo} hoisted={hoisted} opt={opt} exact_words={} shape_and_lease_refused=2", 9 * lanes);
                println!("J011_RECIPE stereo={stereo} hoisted={hoisted} opt={opt} resumed_words={} refused_recipes=2", 3 * lanes);
                println!("J011_RESOURCE_SESSION family=sample-bank+scratch stereo={stereo} hoisted={hoisted} opt={opt} resumed_words={}", 3 * lanes);
            }
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn check_linked_refusals(root: &std::path::Path, program: &Program) {
    use super::{run, SampleBankAdmission, SampleBankBackend};
    use crate::host::{sample_bank::SampleBankModule, Module};
    use std::process::Command;

    let control = root.join("controls");
    fs::create_dir(&control).unwrap();
    let backend = SampleBankBackend { hoisted: false };
    let valid = backend.lower(program).unwrap();
    let changes = [
        ("mixed", format!("{valid}\ndefine dllexport i32 @aud_process(ptr %s, ptr %i, ptr %o, i32 %n) nounwind {{\n  ret i32 1\n}}\n")),
        ("missing-query", valid.replacen("define dllexport i32 @aud_query_sample_bank_v1(", "define internal i32 @aud_query_sample_bank_v1(", 1)),
        ("foreign-process", valid.replacen("@aud_process_sample_bank_events_v1(", "@aud_process_host_time_events_v1(", 1)),
        ("wrong-stride", valid.replacen("store i32 4, ptr %sb.q4", "store i32 8, ptr %sb.q4", 1)),
    ];
    for (name, text) in changes {
        assert_ne!(text, valid);
        let ir = control.join(format!("{name}.ll"));
        let obj = ir.with_extension("obj");
        let dll = ir.with_extension("dll");
        fs::write(&ir, text).unwrap();
        run(Command::new("clang").args(["--no-default-config", "-x", "ir", "--target=x86_64-pc-windows-msvc", "-O3",
            "-Wno-override-module", "-c"]).arg(&ir).arg("-o").arg(&obj)).unwrap();
        run(Command::new("lld-link").args(["/dll", "/noentry", "/nodefaultlib", "/machine:x64", "/Brepro"])
            .arg(format!("/out:{}", dll.display())).arg(&obj)).unwrap();
        let admission = SampleBankAdmission { backend, ir: valid.clone(), image: fs::read(&dll).unwrap() };
        let correct_error = if name == "wrong-stride" { "sample shape query differs from exact Program admission" }
            else { "sample bank DLL export family is mixed, foreign or incomplete" };
        assert_eq!(unsafe { SampleBankModule::load(&dll, program, &admission) }.err().unwrap(), correct_error);
        let ordinary_error = if name == "foreign-process" { "native DLL mixes host-time and sample-bank exports" }
            else { "sample bank modules require the explicit admitted loader" };
        assert_eq!(unsafe { Module::load(&dll) }.err().unwrap(), ordinary_error);
        println!("J011_LINKED_REFUSED {name}: {correct_error}");
    }
}
