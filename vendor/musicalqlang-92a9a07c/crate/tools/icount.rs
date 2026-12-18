#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() {
    eprintln!("icount counts instructions by single-stepping with the x86-64 trap flag and a Windows vectored exception handler; it does not run on this target");
    std::process::exit(2);
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn main() {
    if let Err(e) = windows::run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows {
    use musicalqlang::host::{Event, Module};
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};

    #[repr(C)]
    struct ExceptionPointers {
        record: *const u32,
        context: *mut u8,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn AddVectoredExceptionHandler(first: u32, handler: unsafe extern "system" fn(*mut ExceptionPointers) -> i32) -> *mut c_void;
        fn GetModuleHandleW(name: *const u16) -> *mut u8;
    }

    const SINGLE_STEP: u32 = 0x8000_0004;
    const CONTINUE_SEARCH: i32 = 0;
    const CONTINUE_EXECUTION: i32 = -1;
    const CONTEXT_EFLAGS: usize = 0x44;
    const CONTEXT_RIP: usize = 0xF8;
    const TRAP_FLAG: u32 = 0x100;

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static COUNT: AtomicU64 = AtomicU64::new(0);
    static LOW: AtomicU64 = AtomicU64::new(0);
    static HIGH: AtomicU64 = AtomicU64::new(0);

    unsafe extern "system" fn handler(pointers: *mut ExceptionPointers) -> i32 {
        let pointers = unsafe { &*pointers };
        if unsafe { *pointers.record } != SINGLE_STEP {
            return CONTINUE_SEARCH;
        }
        let rip = unsafe { *(pointers.context.add(CONTEXT_RIP) as *const u64) };
        let eflags = unsafe { pointers.context.add(CONTEXT_EFLAGS) as *mut u32 };
        if ACTIVE.load(SeqCst) {
            if rip >= LOW.load(SeqCst) && rip < HIGH.load(SeqCst) {
                COUNT.fetch_add(1, SeqCst);
            }
            unsafe { *eflags |= TRAP_FLAG };
        } else {
            unsafe { *eflags &= !TRAP_FLAG };
        }
        CONTINUE_EXECUTION
    }

    #[inline(never)]
    fn traced<F: FnOnce() -> i32>(f: F) -> (i32, u64) {
        COUNT.store(0, SeqCst);
        ACTIVE.store(true, SeqCst);
        unsafe { std::arch::asm!("pushfq", "or qword ptr [rsp], 0x100", "popfq") };
        let status = std::hint::black_box(f());
        ACTIVE.store(false, SeqCst);
        (status, COUNT.load(SeqCst))
    }

    fn image_range(path: &Path) -> Result<(u64, u64), String> {
        use std::os::windows::ffi::OsStrExt;
        let canonical = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let wide: Vec<u16> = canonical.as_os_str().encode_wide().chain(Some(0)).collect();
        let base = unsafe { GetModuleHandleW(wide.as_ptr()) };
        if base.is_null() {
            return Err(format!("{} is not loaded", path.display()));
        }
        let header = unsafe { *(base.add(0x3c) as *const u32) } as usize;
        let size = unsafe { *(base.add(header + 0x50) as *const u32) } as u64;
        Ok((base as u64, base as u64 + size))
    }

    enum Export {
        Process,
        Events(String),
    }

    struct Cell {
        export: Export,
        frames: usize,
    }

    fn parse_cell(text: &str) -> Result<Cell, String> {
        let parts: Vec<&str> = text.split(':').collect();
        let frames = |s: &str| -> Result<usize, String> {
            let n: usize = s.parse().map_err(|_| format!("invalid frame count in cell '{text}'"))?;
            if n == 0 || n > 4096 {
                return Err(format!("frames must be 1..=4096 in cell '{text}'"));
            }
            Ok(n)
        };
        match parts.as_slice() {
            ["process", n] => Ok(Cell { export: Export::Process, frames: frames(n)? }),
            ["events", n, pattern] => Ok(Cell { export: Export::Events(pattern.to_string()), frames: frames(n)? }),
            _ => Err(format!("cell '{text}' is not process:FRAMES or events:FRAMES:PATTERN")),
        }
    }

    fn events(pattern: &str, frames: usize) -> Result<Vec<Event>, String> {
        let event = |offset: usize| Event { offset: offset as u32, index: 0, value: 0.5 };
        if pattern == "empty" {
            return Ok(vec![]);
        }
        if pattern == "dense" {
            return Ok((0..frames).map(event).collect());
        }
        if let Some(at) = pattern.strip_prefix("one@") {
            let at: usize = at.parse().map_err(|_| format!("invalid offset in pattern '{pattern}'"))?;
            if at >= frames {
                return Err(format!("pattern '{pattern}' lies outside {frames} frames"));
            }
            return Ok(vec![event(at)]);
        }
        if let Some(step) = pattern.strip_prefix("every") {
            let step: usize = step.parse().map_err(|_| format!("invalid step in pattern '{pattern}'"))?;
            if step == 0 {
                return Err("every0 is not a pattern".into());
            }
            return Ok((0..frames).step_by(step).map(event).collect());
        }
        Err(format!("unknown pattern '{pattern}': empty, one@OFFSET, everyN or dense"))
    }

    pub fn run() -> Result<(), String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let usage = "usage: icount MODULE.dll [--rate HZ] CELL...\nCELL: process:FRAMES or events:FRAMES:PATTERN, PATTERN: empty, one@OFFSET, everyN or dense\nCounts the instructions executed inside the module image for one call of the export after one warm-up call, by single-stepping. Windows x64 only.";
        if args.is_empty() || args[0] == "--help" {
            println!("{usage}");
            return Ok(());
        }
        let path = Path::new(&args[0]);
        let mut rate = 48000.0f32;
        let mut cells = Vec::new();
        let mut i = 1;
        while i < args.len() {
            if args[i] == "--rate" {
                rate = args.get(i + 1).and_then(|v| v.parse().ok()).ok_or("--rate needs a sample rate")?;
                i += 2;
                continue;
            }
            cells.push(parse_cell(&args[i])?);
            i += 1;
        }
        if cells.is_empty() {
            return Err(format!("no cells given\n{usage}"));
        }
        unsafe { AddVectoredExceptionHandler(1, handler) };
        let module = unsafe { Module::load(path)? };
        let (low, high) = image_range(path)?;
        LOW.store(low, SeqCst);
        HIGH.store(high, SeqCst);
        let has_input = module.requirements().input_count == 1;
        let (ins, outs) = (module.requirements().input_count as usize, module.requirements().output_count as usize);
        let channels = ins > 1 || outs != 1;
        println!("export frames pattern events instructions");
        for cell in cells {
            let input: Vec<f32> = (0..cell.frames).map(|i| (i as f32 * 0.01).sin()).collect();
            let x = has_input.then_some(&input[..]);
            let mut instance = module.instance(rate, 4096)?;
            let mut y = vec![0f32; cell.frames];
            if channels {
                let inputs: Vec<&[f32]> = vec![&input[..]; ins];
                let mut buffers = vec![vec![0f32; cell.frames]; outs];
                let mut targets: Vec<&mut [f32]> = buffers.iter_mut().map(|v| &mut v[..]).collect();
                let (name, list, pattern) = match &cell.export {
                    Export::Process => ("aud_process_channels", Vec::new(), "-".to_string()),
                    Export::Events(pattern) => {
                        if module.event_requirements().is_none() {
                            return Err(format!("{} has no event extension", path.display()));
                        }
                        let list = events(pattern, cell.frames)?;
                        if !list.is_empty() && module.requirements().parameter_count == 0 {
                            return Err(format!("{} has no parameter for pattern '{pattern}'", path.display()));
                        }
                        ("aud_process_channels_events", list, pattern.to_string())
                    }
                };
                let events_call = matches!(cell.export, Export::Events(_));
                let call = |i: &mut musicalqlang::host::Instance, t: &mut [&mut [f32]]| {
                    if events_call {
                        i.process_channels_events(&inputs, t, &list)
                    } else {
                        i.process_channels(&inputs, t)
                    }
                };
                if call(&mut instance, &mut targets) != 0 {
                    return Err(format!("{name} failed on the warm-up call"));
                }
                let (status, count) = traced(|| call(&mut instance, &mut targets));
                if status != 0 {
                    return Err(format!("{name} returned {status}"));
                }
                println!("{name} {} {pattern} {} {count}", cell.frames, list.len());
                continue;
            }
            match &cell.export {
                Export::Process => {
                    if instance.process(x, &mut y) != 0 {
                        return Err("aud_process failed on the warm-up call".into());
                    }
                    let (status, count) = traced(|| instance.process(x, &mut y));
                    if status != 0 {
                        return Err(format!("aud_process returned {status}"));
                    }
                    println!("aud_process {} - 0 {count}", cell.frames);
                }
                Export::Events(pattern) => {
                    if module.event_requirements().is_none() {
                        return Err(format!("{} has no event extension", path.display()));
                    }
                    let list = events(pattern, cell.frames)?;
                    if !list.is_empty() && module.requirements().parameter_count == 0 {
                        return Err(format!("{} has no parameter for pattern '{pattern}'", path.display()));
                    }
                    if instance.process_events(x, &mut y, &list) != 0 {
                        return Err("aud_process_events failed on the warm-up call".into());
                    }
                    let (status, count) = traced(|| instance.process_events(x, &mut y, &list));
                    if status != 0 {
                        return Err(format!("aud_process_events returned {status}"));
                    }
                    println!("aud_process_events {} {pattern} {} {count}", cell.frames, list.len());
                }
            }
        }
        Ok(())
    }
}
