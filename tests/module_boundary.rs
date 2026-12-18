use musicalqcompiler::{artifact::{self, Backend}, compile, host::Instance,
    module::{self, BlockV1, HEADER_BYTES}, plan::{Instruction, Plan}};
use std::{ffi::c_void, fs, mem, path::{Path, PathBuf}, process::Command};

type Process = unsafe extern "C" fn(*mut u32, *const f32, *const BlockV1);
type Query = unsafe extern "C" fn() -> *const u8;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

struct Loaded(*mut c_void);

impl Loaded {
    unsafe fn open(path: &Path) -> Self {
        use std::os::windows::ffi::OsStrExt;
        let absolute = fs::canonicalize(path).unwrap();
        let wide: Vec<u16> = absolute.as_os_str().encode_wide().chain(Some(0)).collect();
        let module = LoadLibraryW(wide.as_ptr());
        assert!(!module.is_null(), "failed to load {}", absolute.display());
        Self(module)
    }

    unsafe fn symbol(&self, name: &'static [u8]) -> *mut c_void {
        assert_eq!(name.last(), Some(&0));
        let symbol = GetProcAddress(self.0, name.as_ptr().cast());
        assert!(!symbol.is_null(), "missing test symbol");
        symbol
    }
}

impl Drop for Loaded {
    fn drop(&mut self) { unsafe { FreeLibrary(self.0); } }
}

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C003"))
        .join("module-boundary").join(name)
}

fn backends() -> [(Backend, u8, &'static str); 4] {
    [(Backend::Native, 3, "native"), (Backend::NativeAllocated, 3, "allocated"),
        (Backend::Llvm, 0, "llvm0"), (Backend::Llvm, 3, "llvm3")]
}

fn text_section(coff: &[u8]) -> &[u8] {
    let sections = u16::from_le_bytes(coff[2..4].try_into().unwrap()) as usize;
    for i in 0..sections {
        let start = 20 + 40 * i;
        if &coff[start..start + 8] == b".text\0\0\0" {
            let size = u32::from_le_bytes(coff[start + 16..start + 20].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(coff[start + 20..start + 24].try_into().unwrap()) as usize;
            return &coff[offset..offset + size];
        }
    }
    panic!("missing COFF text section");
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

unsafe fn set_mxcsr(value: u32) {
    std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack));
}

struct RestoreMode(u32);

impl Drop for RestoreMode {
    fn drop(&mut self) { unsafe { set_mxcsr(self.0); } }
}

#[test]
fn block_v1_layout_matches_both_machine_backends() {
    assert_eq!(mem::size_of::<BlockV1>(), 24);
    assert_eq!(mem::align_of::<BlockV1>(), 8);
    assert_eq!(mem::offset_of!(BlockV1, input), 0);
    assert_eq!(mem::offset_of!(BlockV1, output), 8);
    assert_eq!(mem::offset_of!(BlockV1, frames), 16);
    assert_eq!(mem::offset_of!(BlockV1, sample_rate), 20);
}

#[test]
fn native_query_instruction_bytes_match_clang_assembler() {
    let descriptor = [0xe8u8, 0xff, 0x0f, 0xae, 0x31, 0x00, 0xff, 0xc3];
    let mut code = vec![0x90; 5];
    let offset = module::append_native_query(&mut code, &descriptor).unwrap() as usize;
    assert_eq!(offset, 16);
    assert_eq!(&code[..offset], &[0x90; 16]);
    assert_eq!(&code[offset + 8..], &descriptor);
    let directory = directory("query-encoding");
    fs::create_dir_all(&directory).unwrap();
    let assembly = ".intel_syntax noprefix\n.text\n.globl mq_query_v1\nmq_query_v1:\n  lea rax, [rip + .Ldescriptor]\n  ret\n.Ldescriptor:\n  .byte 0xe8, 0xff, 0x0f, 0xae, 0x31, 0, 0xff, 0xc3\n";
    fs::write(directory.join("reference.s"), assembly).unwrap();
    let output = Command::new(artifact::tool("clang"))
        .args(["--target=x86_64-pc-windows-msvc", "-c"])
        .arg(directory.join("reference.s")).arg("-o").arg(directory.join("reference.obj")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let object = fs::read(directory.join("reference.obj")).unwrap();
    assert_eq!(&code[offset..offset + 8], &text_section(&object)[..8]);
    fs::write(directory.join("native-query.bin"), &code[offset..offset + 8]).unwrap();
}

fn wrong_plans(base: &Plan) -> [Plan; 3] {
    let mut constant = base.clone();
    let literal = constant.values.iter_mut().find(|value| matches!(value.instruction, Instruction::Constant(bits) if bits == 1.0f32.to_bits())).unwrap();
    literal.instruction = Instruction::Constant(2.0f32.to_bits());
    let mut parameter = base.clone();
    parameter.parameter_initial[0] = 0.75f32.to_bits();
    let mut state = base.clone();
    state.state_initial[0] = 0.125f32.to_bits();
    [constant, parameter, state]
}

#[test]
fn genuine_modules_expose_exact_descriptors_and_reject_same_shape_wrong_plans() {
    let plan = compile("processor Identity { input x: f32; param p: f32 = 0.5; state s: f32 = 0.25; output y: f32; process { let a = x + 1.0; let b = a * p; y = b + s; s <- b; } }", None).unwrap();
    let expected = module::descriptor(&plan).unwrap();
    let wrong = wrong_plans(&plan);
    for other in &wrong {
        let descriptor = module::descriptor(other).unwrap();
        assert_eq!(&descriptor[..HEADER_BYTES], &expected[..HEADER_BYTES]);
        assert_ne!(&descriptor[HEADER_BYTES..], &expected[HEADER_BYTES..]);
    }
    let mut cosmetic = plan.clone();
    cosmetic.name = "Diagnostic name only".into();
    for value in &mut cosmetic.values {
        value.span.start += 1000;
        value.span.end += 1000;
    }
    assert_eq!(module::identity(&cosmetic).unwrap(), module::identity(&plan).unwrap());
    assert_eq!(module::descriptor(&cosmetic).unwrap(), expected);
    for (backend, opt, name) in backends() {
        let artifact = artifact::build(&plan, backend, &directory(&format!("identity-{name}")), opt).unwrap();
        let raw = unsafe { Loaded::open(&artifact.dll) };
        let query = unsafe { mem::transmute::<*mut c_void, Query>(raw.symbol(b"mq_query_v1\0")) };
        let descriptor = unsafe { query() };
        assert!(!descriptor.is_null());
        assert_eq!((descriptor as usize) % 8, 0);
        assert_eq!(unsafe { std::slice::from_raw_parts(descriptor, expected.len()) }, expected);
        assert_eq!(fs::read(artifact.dll.with_extension("descriptor.bin")).unwrap(), expected);
        assert!(unsafe { Instance::load(&artifact.dll, &plan, 48000.0) }.is_ok());
        assert!(unsafe { Instance::load(&artifact.dll, &cosmetic, 48000.0) }.is_ok());
        for other in &wrong {
            match unsafe { Instance::load(&artifact.dll, other, 48000.0) } {
                Err(error) => assert!(error.contains("semantic Plan identity mismatch"), "{error}"),
                Ok(_) => panic!("module accepted a different same-shape semantic Plan"),
            }
        }
    }
}

#[test]
fn raw_zero_frame_blocks_do_not_touch_null_storage_or_caller_mode() {
    let plan = compile("processor Empty { input x: f32; param p: f32 = 0.5; state s: f32 = 0.25; output y: f32; process { let next = x * p + s; y = next; s <- next; } }", None).unwrap();
    for (backend, opt, name) in backends() {
        let artifact = artifact::build(&plan, backend, &directory(&format!("zero-{name}")), opt).unwrap();
        let raw = unsafe { Loaded::open(&artifact.dll) };
        let process = unsafe { mem::transmute::<*mut c_void, Process>(raw.symbol(b"mq_process_v1\0")) };
        let block = BlockV1 { input: std::ptr::null(), output: std::ptr::null_mut(), frames: 0,
            sample_rate: f32::from_bits(0x7fc0_0001) };
        let restore = RestoreMode(mxcsr());
        for mode in [0x1f80u32, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5] {
            unsafe {
                set_mxcsr(mode);
                process(std::ptr::null_mut(), std::ptr::null(), &block);
            }
            let actual = mxcsr();
            unsafe { set_mxcsr(restore.0); }
            assert_eq!(actual, mode, "{name} changed mode for an empty block");
        }
    }
}
