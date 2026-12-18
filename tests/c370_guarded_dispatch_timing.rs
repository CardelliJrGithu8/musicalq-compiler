#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{host::{ExecutionMode, Instance, ParameterEvent}, module::BlockV1, plan::{DelayPolicy, Plan}};
use musicalqlang::table_resource::sha256;
use std::{ffi::{c_void, CStr}, fs, hint::black_box, io::Write, os::windows::ffi::OsStrExt,
          path::{Path, PathBuf}, time::Instant};

const POLY: &str = include_str!("fixtures/lanes/poly.aud");
const ROUNDS: usize = 12;
type Process = unsafe extern "C" fn(*mut u32, *const f32, *const BlockV1);

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn GetCurrentProcess() -> isize;
    fn GetCurrentThread() -> isize;
    fn GetProcessAffinityMask(process: isize, process_mask: *mut usize, system_mask: *mut usize) -> i32;
    fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
    fn GetCurrentProcessorNumber() -> u32;
    fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
}

struct Module(*mut c_void);
impl Module {
    fn load(path: &Path, plan: &Plan, digest: &str) -> Self {
        assert_eq!(sha256(&fs::read(path).unwrap()), digest);
        // The launcher keeps the exact C365/C366 image open read-only throughout the job.
        let verified = unsafe { Instance::load(path, plan, 48000.0) }.unwrap();
        drop(verified);
        let wide: Vec<_> = fs::canonicalize(path).unwrap().as_os_str().encode_wide().chain([0]).collect();
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        assert!(!module.is_null());
        Self(module)
    }

    fn export(&self, name: &CStr) -> Process {
        let address = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        assert!(!address.is_null());
        unsafe { std::mem::transmute::<*mut c_void, Process>(address) }
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0); }
    }
}

struct Affinity(usize);
impl Affinity {
    fn pin() -> (Self, u32) {
        let mut allowed = 0;
        let mut system = 0;
        unsafe {
            assert_ne!(GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system), 0);
            assert_ne!(allowed, 0);
            let current = GetCurrentProcessorNumber();
            let core = 1usize.checked_shl(current).filter(|mask| allowed & mask != 0)
                .unwrap_or_else(|| 1 << allowed.trailing_zeros());
            let before = SetThreadAffinityMask(GetCurrentThread(), core);
            assert_ne!(before, 0);
            let cpu = core.trailing_zeros();
            assert_eq!(GetCurrentProcessorNumber(), cpu);
            (Self(before), cpu)
        }
    }
}
impl Drop for Affinity {
    fn drop(&mut self) {
        unsafe { SetThreadAffinityMask(GetCurrentThread(), self.0); }
    }
}

fn thread_cycles() -> u64 {
    let mut count = 0;
    assert_ne!(unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut count) }, 0);
    count
}

struct Measurement {
    wall_ns: u128,
    cycles: u64,
    observable: Vec<u32>,
}

fn measure_table_host(
    instance: &mut Instance, input: &[f32], events: &[ParameterEvent],
    initial: &[u32], calls: usize, cpu: u32,
) -> Measurement {
    instance.reset();
    for (parameter, initial_word) in instance.parameters_mut().iter_mut().zip(initial) {
        *parameter = f32::from_bits(*initial_word);
    }
    let mut samples = vec![f32::NAN; input.len()];
    for _ in 0..8 {
        instance.process_events(input, &mut samples, events).unwrap();
    }
    assert_eq!(unsafe { GetCurrentProcessorNumber() }, cpu);
    let initial_cycles = thread_cycles();
    let t0 = Instant::now();
    for _ in 0..calls {
        instance.process_events(input, &mut samples, events).unwrap();
    }
    let wall_ns = t0.elapsed().as_nanos();
    let cycles = thread_cycles() - initial_cycles;
    assert_eq!(unsafe { GetCurrentProcessorNumber() }, cpu);
    assert!(wall_ns > 0 && cycles > 0);
    let mut observable = instance.state().to_vec();
    observable.extend(instance.parameters().iter().map(|value| value.to_bits()));
    observable.extend_from_slice(instance.rings());
    assert!(samples.iter().all(|value| value.is_finite()));
    observable.extend(samples.iter().map(|value| value.to_bits()));
    Measurement { wall_ns, cycles, observable }
}

fn admitted_table_host(
    image: &Path, expected_digest: &str, plan: &Plan,
) -> Instance {
    assert_eq!(sha256(&fs::read(image).unwrap()), expected_digest);
    assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
    unsafe { Instance::load(image, plan, 48000.0) }.unwrap()
}

#[test]
#[ignore = "requires exact C390 images and a bounded timing launch"]
fn c391_measure_allocated_and_scratch_table_callbacks() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let scratch_manifest = fs::read_to_string(PathBuf::from(
        std::env::var_os("MUSICALQ_C391_SCRATCH_MANIFEST").unwrap(),
    )).unwrap();
    let fixtures = include_str!("../docs/development/C390/fixtures.tsv");
    assert_eq!(scratch_manifest.lines().count(), 5);
    assert_eq!(fixtures.lines().count(), 5);
    let (_affinity, cpu) = Affinity::pin();
    let mut csv = std::io::BufWriter::new(fs::File::create_new(out.join("observations.csv")).unwrap());
    writeln!(csv, "profile,mode,frames,calls,round,cpu,comparison,order,a_ns,b_ns,a_cycles,b_cycles,witness").unwrap();
    let mut comparisons = 0;
    for (row, scratch_row) in fixtures.lines().zip(scratch_manifest.lines()) {
        let [label, source, allocated, allocated_digest, words]: [&str; 5] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let [scratch_label, scratch_path, scratch_digest]: [&str; 3] =
            scratch_row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        assert_eq!(label, scratch_label);
        let source = fs::read_to_string(workspace.join(source)).unwrap();
        let mut plan = musicalqcompiler::compile(&source, None).unwrap();
        if words == "65536" {
            plan.tables[0] = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
        }
        let mut allocated = admitted_table_host(&workspace.join(allocated), allocated_digest, &plan);
        let scratch_path = workspace.join(scratch_path);
        let mut scratch = admitted_table_host(&scratch_path, scratch_digest, &plan);
        let mut control = admitted_table_host(&scratch_path, scratch_digest, &plan);
        let phases = [-0.875, -0.25, -0.0, 0.125, 0.25, 0.375, 0.625, 0.875, 1.0];
        for (mode_name, mode) in [("tick", ExecutionMode::Tick), ("block", ExecutionMode::Block)] {
            allocated.set_execution_mode(mode);
            scratch.set_execution_mode(mode);
            control.set_execution_mode(mode);
            for frames in [64, 256, 4096] {
                let calls = 262_144 / frames;
                let input: Vec<_> = (0..frames).map(|frame| phases[frame % phases.len()]).collect();
                let events = [
                    ParameterEvent { offset: 0, parameter: 0, value: 0.375 },
                    ParameterEvent { offset: frames as u32 / 2, parameter: 0, value: 0.25 },
                    ParameterEvent { offset: frames as u32 - 1, parameter: 0, value: 0.75 },
                ];
                for round in 0..ROUNDS {
                    for index in 0..2 {
                        let which = (round + index) % 2;
                        let (comparison, a): (&str, &mut Instance) = if which == 0 {
                            ("allocated-scratch", &mut allocated)
                        } else { ("scratch-scratch", &mut control) };
                        let run = |instance| measure_table_host(instance, &input, &events,
                            &plan.parameter_initial, calls, cpu);
                        let (a, b, order) = if (round + which) % 2 == 0 {
                            (run(a), run(&mut scratch), "AB")
                        } else {
                            let b = run(&mut scratch);
                            (run(a), b, "BA")
                        };
                        assert_eq!(a.observable, b.observable, "{label} {mode_name} {frames}");
                        let witness = sha256(&a.observable.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<_>>());
                        writeln!(csv, "{label},{mode_name},{frames},{calls},{round},{cpu},{comparison},{order},{},{},{},{},{witness}",
                            a.wall_ns, b.wall_ns, a.cycles, b.cycles).unwrap();
                        comparisons += 1;
                    }
                }
            }
        }
    }
    csv.flush().unwrap();
    assert_eq!(comparisons, 720);
    println!("{comparisons} matched callback timing pairs");
}

#[test]
#[ignore = "requires exact C508 images and a bounded timing launch"]
fn c509_measure_mixed_table_and_ring_callbacks() {
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let manifest = PathBuf::from(std::env::var_os("C509_MANIFEST").unwrap());
    let witness = manifest.parent().unwrap();
    let manifest = fs::read_to_string(&manifest).unwrap();
    let [scratch, allocated]: [&str; 2] = manifest.lines().collect::<Vec<_>>().try_into().unwrap();
    let program = musicalqlang::compile(include_str!("../docs/development/C505/pressure.aud"), None).unwrap();
    let plan = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap();
    let load = |row: &str| {
        let (path, digest) = row.split_once('\t').unwrap();
        admitted_table_host(Path::new(path), digest, &plan)
    };
    let (_affinity, cpu) = Affinity::pin();
    let [mut scratch, mut allocated, mut scratch_control, mut allocated_control] =
        [load(scratch), load(allocated), load(scratch), load(allocated)];
    let mut csv = std::io::BufWriter::new(fs::File::create_new(out.join("observations.csv")).unwrap());
    writeln!(csv, "mode,frames,calls,round,cpu,comparison,order,a_ns,b_ns,a_cycles,b_cycles,witness").unwrap();
    let mut comparisons = 0;
    for (name, mode) in [("tick", ExecutionMode::Tick), ("block", ExecutionMode::Block)] {
        for instance in [&mut scratch, &mut allocated, &mut scratch_control, &mut allocated_control] {
            instance.set_execution_mode(mode);
        }
        for frames in [64, 256, 4096] {
            let calls = 65_536 / frames;
            let phases = [-0.875, -0.25, -0.0, 0.125, 0.25, 0.375, 0.625, 2.5, 16.5];
            let input: Vec<_> = (0..frames).map(|index| phases[index % phases.len()]).collect();
            let events = [ParameterEvent { offset: 0, parameter: 0, value: 0.375 },
                          ParameterEvent { offset: frames as u32 / 2, parameter: 0, value: -0.25 },
                          ParameterEvent { offset: frames as u32 - 1, parameter: 0, value: 0.75 }];
            let words = fs::read(witness.join(format!("witness-{frames}.bin"))).unwrap();
            assert_eq!(words.len(), (frames + 24) * 4);
            let expected: Vec<_> = words.chunks_exact(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
            let digest = sha256(&words);
            for round in 0..ROUNDS {
                for index in 0..3 {
                    let which = (round + index) % 3;
                    let (comparison, first, second) = match which {
                        0 => ("allocated-scratch", &mut allocated, &mut scratch),
                        1 => ("scratch-scratch", &mut scratch_control, &mut scratch),
                        _ => ("allocated-allocated", &mut allocated_control, &mut allocated),
                    };
                    let run = |instance| measure_table_host(instance, &input, &events, &plan.parameter_initial, calls, cpu);
                    let (a, b, order) = if (round + which) % 2 == 0 {
                        (run(first), run(second), "AB")
                    } else {
                        let b = run(second);
                        (run(first), b, "BA")
                    };
                    assert_eq!(a.observable, expected, "{name} {frames} {comparison} {round}: first");
                    assert_eq!(b.observable, expected, "{name} {frames} {comparison} {round}: second");
                    writeln!(csv, "{name},{frames},{calls},{round},{cpu},{comparison},{order},{},{},{},{},{digest}",
                             a.wall_ns, b.wall_ns, a.cycles, b.cycles).unwrap();
                    comparisons += 1;
                }
            }
        }
    }
    csv.flush().unwrap();
    assert_eq!(comparisons, 216);
    println!("{comparisons} matched mixed table and ring timing pairs");
}

fn measure(process: Process, plan: &Plan, params: &[f32], frames: usize, calls: usize, cpu: u32) -> Measurement {
    let mut context = vec![0u32; plan.context_words()];
    context[..plan.state_initial.len()].copy_from_slice(&plan.state_initial);
    let mut samples = vec![0.0f32; frames];
    let block = BlockV1 { input: std::ptr::null(), output: samples.as_mut_ptr(), frames: frames as u32, sample_rate: 48000.0 };
    for _ in 0..8 {
        unsafe { process(context.as_mut_ptr(), params.as_ptr(), &block) }
    }
    assert_eq!(unsafe { GetCurrentProcessorNumber() }, cpu);
    let initial_cycles = thread_cycles();
    let t0 = Instant::now();
    for _ in 0..calls {
        unsafe { black_box(process)(context.as_mut_ptr(), params.as_ptr(), &block) }
    }
    let wall_ns = t0.elapsed().as_nanos();
    let cycles = thread_cycles() - initial_cycles;
    assert_eq!(unsafe { GetCurrentProcessorNumber() }, cpu);
    assert!(wall_ns > 0 && cycles > 0);
    let mut observable = context[..plan.state_initial.len()].to_vec();
    observable.extend(samples.iter().map(|value| value.to_bits()));
    Measurement { wall_ns, cycles, observable }
}

#[test]
#[ignore = "requires exact admitted C370 artifacts and a bounded measurement launch"]
fn c370_measure_guarded_avx2_dispatch() {
    assert!(std::is_x86_feature_detected!("avx2"));
    let root = PathBuf::from(std::env::var_os("MUSICALQ_C370_IMAGES").unwrap());
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let plan = Plan::lower_with_delays(&musicalqlang::compile(POLY, None).unwrap(), DelayPolicy::Ring).unwrap();
    assert!(!plan.has_input && plan.channels.is_none() && plan.delays.is_empty());
    let guard = Module::load(&root.join("guarded-3/llvm-lanes.dll"), &plan,
        "38e7f0fdc2e49a9488ac3accb75eca47a45a37c1b49134c16d783f6a984c2305");
    let base = Module::load(&root.join("baseline-3/llvm-lanes.dll"), &plan,
        "b346d8827017e2fa6eae8d18dbb494686f38bf27729afad8256d5f0d38eae9de");
    let dispatched = guard.export(c"mq_process_v1");
    let narrow = base.export(c"mq_process_v1");
    assert_eq!(dispatched as usize, guard.0 as usize + 60096);
    // C365 binds RVA 56320 to the private wide body and verifies the same Win64 arguments
    // at its tail transfer. This process independently passed OS-aware AVX2 detection above.
    let direct: Process = unsafe { std::mem::transmute(guard.0.cast::<u8>().add(56320)) };
    let (_affinity, cpu) = Affinity::pin();
    // Confirm the pinned core and current OS state before the private entry is called.
    unsafe {
        use std::arch::x86_64::{__cpuid, __cpuid_count, _xgetbv};
        assert!(__cpuid(0).eax >= 7);
        assert_eq!(__cpuid(1).ecx & 0x1800_0000, 0x1800_0000);
        assert_ne!(__cpuid_count(7, 0).ebx & 32, 0);
        assert_eq!(_xgetbv(0) & 6, 6);
    }
    let mut csv = std::io::BufWriter::new(fs::File::create_new(out.join("observations.csv")).unwrap());
    writeln!(csv, "activity,frames,calls,round,cpu,comparison,order,a_ns,b_ns,a_cycles,b_cycles,witness").unwrap();
    for active in [false, true] {
        let name = if active { "active" } else { "resting" };
        let mut params: Vec<_> = plan.parameter_initial.iter().copied().map(f32::from_bits).collect();
        if active {
            for voice in 0..8 {
                params[4 * voice] = 1.0;
                params[4 * voice + 2] = 220.0 + voice as f32 * 13.0;
                params[4 * voice + 3] = 0.5;
            }
        }
        for frames in [1, 16, 64, 256, 1024] {
            let calls = (131072 / frames).clamp(128, 8192);
            for round in 0..ROUNDS {
                let pairs = [("guard-direct", dispatched, direct), ("guard-sse2", dispatched, narrow),
                             ("direct-direct", direct, direct)];
                for index in 0..pairs.len() {
                    let (comparison, a, b) = pairs[(index + round) % pairs.len()];
                    let (a, b, order) = if (round + index) % 2 == 0 {
                        (measure(a, &plan, &params, frames, calls, cpu),
                         measure(b, &plan, &params, frames, calls, cpu), "AB")
                    } else {
                        let b = measure(b, &plan, &params, frames, calls, cpu);
                        let a = measure(a, &plan, &params, frames, calls, cpu);
                        (a, b, "BA")
                    };
                    assert_eq!(a.observable, b.observable, "{name} {frames} {comparison} round {round}");
                    let bytes: Vec<_> = a.observable.iter().flat_map(|word| word.to_le_bytes()).collect();
                    writeln!(csv, "{name},{frames},{calls},{round},{cpu},{comparison},{order},{},{},{},{},{}",
                        a.wall_ns, b.wall_ns, a.cycles, b.cycles, sha256(&bytes)).unwrap();
                }
            }
        }
    }
    csv.flush().unwrap();
    println!("host_avx2=true\ncpu={cpu}\npaired_observations=360");
}
