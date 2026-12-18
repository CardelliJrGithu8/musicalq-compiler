use super::{lower_scratch, Backend, Llvm};
use crate::ir::{Node, Op, Program, Rate, ScratchSlot, ScratchWrite, Type, Value};
use std::fs;

fn add(p: &mut Program, op: Op, ty: Type, rate: Rate, owner: Option<String>) -> usize {
    let index = p.nodes.len();
    p.nodes.push(Node { op, ty, rate, span: Default::default(), owner });
    index
}

#[test]
fn j011_selected_scratch_emits_exact_state_and_guarded_tick_commits() {
    let destination = std::env::var_os("MQ_J011_SCRATCH_EMIT").map(std::path::PathBuf::from);
    #[cfg(all(windows, target_arch = "x86_64"))]
    let audit = std::env::var_os("MQ_J011_SCRATCH_PLAIN").map(std::path::PathBuf::from);
    for stereo in [false, true] {
        let right = if stereo { "output right: sample;" } else { "" };
        let produce_right = if stereo { "right = dry;" } else { "" };
        let source = format!("processor Main {{ input dry: sample; param write_gate: f32 = 1.0; state cursor: i32 = -2; output left: sample; {right} process {{ left = dry; {produce_right} cursor <- cursor + 1; }} }}");
        let mut p = crate::compile(&source, None).unwrap();
        let ordinary = Llvm.lower(&p).unwrap();
        assert!(lower_scratch(&p, true).is_err());
        for (name, capacity) in [("first", 5), ("second", 3)] {
            p.scratch.push(ScratchSlot { name: format!("Main.{name}"), owner: "Main".into(), capacity, span: Default::default() });
        }
        let owner = p.states[0].owner.clone();
        let index = add(&mut p, Op::State(0), Type::I32, Rate::Sample, Some(owner.clone()));
        let a = add(&mut p, Op::ScratchRead { slot: 0, index }, Type::F32, Rate::Sample, Some(owner.clone()));
        let b = add(&mut p, Op::ScratchRead { slot: 1, index }, Type::F32, Rate::Sample, Some(owner.clone()));
        let new_word = add(&mut p, Op::Input(0), Type::F32, Rate::Sample, None);
        let gate = add(&mut p, Op::Parameter(0), Type::F32, Rate::Parameter, Some(owner.clone()));
        let zero = add(&mut p, Op::Constant(Value::F32(0.0)), Type::F32, Rate::Constant, None);
        let when = add(&mut p, Op::Binary(">".into(), gate, zero), Type::Bool, Rate::Parameter, None);
        p.outputs[0].node = a;
        if stereo { p.outputs[1].node = b; }
        for (slot, value, when) in [(0, new_word, Some(when)), (1, a, None)] {
            p.scratch_writes.push(ScratchWrite { slot, index, value, when, span: Default::default(), owner: owner.clone() });
        }
        p.eliminate_dead().unwrap();
        assert_eq!(p.state_bytes(), 60);
        assert!(Llvm.lower(&p).is_err());
        let shape = if stereo { "stereo" } else { "mono" };
        if let Some(directory) = &destination {
            fs::write(directory.join(format!("ordinary-{shape}.ll")), ordinary).unwrap();
        }
        for hoisted in [false, true] {
            let llvm = lower_scratch(&p, hoisted).unwrap();
            assert!(llvm.contains("%guardextent") && llvm.contains("%prepareextent"));
            assert!(llvm.contains("%sreset.index") && llvm.contains("%swrite.done"));
            assert!(llvm.contains("label %swrite.0.write, label %swrite.0.next"));
            assert_eq!(llvm.matches("store volatile i32 0, ptr %sreset.word").count(), 2);
            if let Some(directory) = &destination {
                let name = format!("scratch-{shape}-{}.ll", if hoisted { "hoisted" } else { "per-frame" });
                fs::write(directory.join(name), llvm).unwrap();
            }
            #[cfg(all(windows, target_arch = "x86_64"))]
            if let Some(parent) = &audit {
                for opt in [0, 3] {
                    let lowering = if hoisted { "hoisted" } else { "per-frame" };
                    let directory = parent.join(format!("scratch-{shape}-{lowering}-O{opt}"));
                    let built = super::ScratchBackend { hoisted }.build(&p, &directory, "scratch", opt, true).unwrap();
                    assert!(built.event_extension && built.library.is_some());
                }
            }
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn voice_scratch_program() -> Program {
    let source = "processor V { input x: sample; input hold: bool; output y: sample; rest when hold; process { y = x; } }\nprocessor Main { input dry: sample; param first: f32 = 1.0; param second: f32 = 1.0; param allow: f32 = 1.0; voices v: V[2]; output y: sample; process { y = v(x:[dry,dry], hold:[first == 0.0, second == 0.0]); } }";
    let mut program = crate::compile(source, Some("Main")).unwrap();
    let owners: Vec<_> = program.voices[0].voices.iter().map(|voice| voice.owner.clone()).collect();
    assert_eq!(owners.len(), 2);
    let source_word = add(&mut program, Op::Input(0), Type::F32, Rate::Sample, None);
    let index = add(&mut program, Op::Constant(Value::I32(0)), Type::I32, Rate::Constant, None);
    let zero = add(&mut program, Op::Constant(Value::F32(0.0)), Type::F32, Rate::Constant, None);
    let param_owner = program.params[2].owner.clone();
    let allow = add(&mut program, Op::Parameter(2), Type::F32, Rate::Parameter, Some(param_owner));
    let write_enabled = add(&mut program, Op::Binary(">".into(), allow, zero), Type::Bool, Rate::Parameter, None);
    for (slot, owner) in owners.into_iter().enumerate() {
        program.scratch.push(ScratchSlot { name: format!("{owner}.hold"), owner: owner.clone(), capacity: 1, span: Default::default() });
        program.scratch_writes.push(ScratchWrite { slot, index, value: source_word,
            when: (slot == 0).then_some(write_enabled), span: Default::default(), owner });
    }
    program.eliminate_dead().unwrap();
    program
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn j011_audited_scratch_rest_commit_and_checkpoint() {
    use super::ScratchBackend;
    use crate::host::{scratch::ScratchModule, CheckpointError, Event};
    use std::path::PathBuf;

    let program = voice_scratch_program();
    let offsets = [program.scratch_word(0), program.scratch_word(1)];
    let root = std::env::var_os("MQ_J011_SCRATCH_AUDIT").map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("mq-j011-scratch-audit-{}", std::process::id())));
    fs::create_dir(&root).unwrap();
    let event = |index, value| Event { offset: 0, index, value };
    let slots = |instance: &crate::host::Instance<'_>| offsets.map(|offset| instance.state_bits()[offset]);
    for hoisted in [false, true] {
        for opt in [0, 3] {
            let directory = root.join(format!("voice-{hoisted}-{opt}"));
            let built = ScratchBackend { hoisted }.build_admitted(&program, &directory, "scratch", opt).unwrap();
            let path = built.artifacts.library.as_ref().unwrap();
            let module = unsafe { ScratchModule::load(path, &program, &built.admission) }.unwrap();
            let foreign = unsafe { ScratchModule::load(path, &program, &built.admission) }.unwrap();
            assert_eq!(module.requirements().state_bytes as usize, program.state_bytes());
            let mut active = module.instance(48000.0, 4).unwrap();
            let mut reader = module.instance(48000.0, 4).unwrap();
            let mut unrelated = foreign.instance(48000.0, 4).unwrap();
            let mut output = [0.0];
            assert_eq!(active.process_events(Some(&[0.25]), &mut output, &[]), 0);
            assert_eq!(slots(&active), [0.25f32.to_bits(); 2]);
            assert_eq!(active.process_events(Some(&[-0.0]), &mut output, &[event(0, 0.0)]), 0);
            assert_eq!(slots(&active), [0.25f32.to_bits(), 0x80000000]);
            let checkpoint = active.checkpoint();
            let persistent = module.checkpoint_bytes(&active).unwrap();
            let mut bad = persistent.clone();
            *bad.last_mut().unwrap() ^= 1;
            assert!(foreign.restore_checkpoint_bytes(&bad).is_err());
            assert!(foreign.checkpoint_bytes(&active).is_err());
            let mut recovered = foreign.restore_checkpoint_bytes(&persistent).unwrap();
            assert_eq!(recovered.state_bits(), active.state_bits());
            if hoisted && opt == 3 {
                let saved = directory.join("persisted-resource.bin");
                fs::write(&saved, &persistent).unwrap();
                assert_eq!(fs::read(saved).unwrap(), persistent);
                let child = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "backend::scratch_emit_tests::j011_resumes_scratch_in_fresh_process", "--nocapture", "--test-threads=1"])
                    .env("MQ_J011_CHILD_SCRATCH", &directory)
                    .env("MQ_J011_CHILD_SCRATCH_IMAGE", crate::table_resource::sha256(&built.admission.image))
                    .output().unwrap();
                fs::write(directory.join("child.stdout"), &child.stdout).unwrap();
                fs::write(directory.join("child.stderr"), &child.stderr).unwrap();
                assert!(child.status.success() && String::from_utf8_lossy(&child.stdout).contains("J011_SCRATCH_DISK_RESUME exact_words=2"));
            }
            let retained = unrelated.state_bits().to_vec();
            assert_eq!(unrelated.restore_checkpoint(&checkpoint), Err(CheckpointError::ModuleMismatch));
            assert_eq!(unrelated.state_bits(), &retained);
            reader.restore_checkpoint(&checkpoint).unwrap();
            for instance in [&mut active, &mut reader, &mut recovered] {
                assert_eq!(instance.process_events(Some(&[0.75]), &mut output, &[event(0, 1.0), event(1, 0.0), event(2, 0.0)]), 0);
                assert_eq!(slots(instance), [0.25f32.to_bits(), 0x80000000]);
                assert_eq!(instance.process_events(Some(&[0.5]), &mut output, &[event(2, 1.0)]), 0);
                assert_eq!(slots(instance), [0.5f32.to_bits(), 0x80000000]);
            }
            assert_eq!(active.state_bits(), reader.state_bits());
            assert_eq!(reader.reset(), 0);
            assert_eq!(slots(&reader), [0; 2]);
            assert_eq!(slots(&active), [0.5f32.to_bits(), 0x80000000]);
            println!("J011_SCRATCH_VOICES hoisted={hoisted} opt={opt} independent_rest_and_checkpoint=true");
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn j011_resumes_scratch_in_fresh_process() {
    use crate::backend::{ScratchAdmission, ScratchBackend};
    use crate::host::{scratch::ScratchModule, Event};
    let Some(path) = std::env::var_os("MQ_J011_CHILD_SCRATCH") else { return; };
    let directory = std::path::PathBuf::from(path);
    let program = voice_scratch_program();
    let offsets = [program.scratch_word(0), program.scratch_word(1)];
    let image_path = directory.join("scratch.dll");
    let image = fs::read(&image_path).unwrap();
    assert_eq!(crate::table_resource::sha256(&image), std::env::var("MQ_J011_CHILD_SCRATCH_IMAGE").unwrap());
    let admission = ScratchAdmission { backend: ScratchBackend { hoisted: true },
        ir: fs::read_to_string(directory.join("scratch.ll")).unwrap(), image };
    let module = unsafe { ScratchModule::load(&image_path, &program, &admission) }.unwrap();
    let record = fs::read(directory.join("persisted-resource.bin")).unwrap();
    let mut instance = module.restore_checkpoint_bytes(&record).unwrap();
    assert_eq!(offsets.map(|index| instance.state_bits()[index]), [0.25f32.to_bits(), 0x80000000]);
    let event = |index, value| Event { offset: 0, index, value };
    let mut output = [0.0];
    assert_eq!(instance.process_events(Some(&[0.75]), &mut output, &[event(0, 1.0), event(1, 0.0), event(2, 0.0)]), 0);
    assert_eq!(instance.process_events(Some(&[0.5]), &mut output, &[event(2, 1.0)]), 0);
    assert_eq!(offsets.map(|index| instance.state_bits()[index]), [0.5f32.to_bits(), 0x80000000]);
    println!("J011_SCRATCH_DISK_RESUME exact_words=2 pid={}", std::process::id());
}
