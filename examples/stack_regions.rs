// Claude's probe (CL04): the memory regions below a freshly spawned thread's stack pointer, as VirtualQuery reports them.
// Usage: cargo run --release --example stack_regions
#[repr(C)]
#[derive(Default, Debug)]
struct MemoryInfo { base: usize, allocation_base: usize, allocation_protect: u32, partition: u16, region: usize, state: u32, protect: u32, kind: u32 }

#[link(name = "kernel32")]
extern "system" {
    fn VirtualQuery(address: *const u8, info: *mut MemoryInfo, length: usize) -> usize;
    fn CreateThread(attributes: *const u8, stack: usize, start: extern "system" fn(*mut u8) -> u32, parameter: *mut u8, flags: u32, id: *mut u32) -> isize;
    fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
}

extern "system" fn raw(_: *mut u8) -> u32 { walk("CreateThread, 1 MiB reserved"); 0 }

fn query(address: usize) -> MemoryInfo {
    let mut info = MemoryInfo::default();
    unsafe { VirtualQuery(address as *const u8, &mut info, std::mem::size_of::<MemoryInfo>()); }
    info
}

fn walk(label: &str) {
    let marker = 0u8;
    let here = std::hint::black_box(&marker) as *const u8 as usize;
    println!("{label}: marker at {here:#x}");
    // Page by page downward: runs of committed, guard (PAGE_GUARD) and reserved pages.
    let mut page = here & !4095;
    let mut runs: Vec<(String, usize)> = Vec::new();
    for _ in 0..64 {
        let info = query(page);
        let kind = match (info.state, info.protect & 0x100 != 0) { (0x1000, false) => "committed", (0x1000, true) => "guard", (0x2000, _) => "reserved", _ => "other" };
        match runs.last_mut() { Some((k, n)) if k == kind => *n += 1, _ => runs.push((kind.into(), 1)) }
        if kind == "reserved" && runs.last().unwrap().1 > 2 { break; }
        page -= 4096;
    }
    println!("  from the marker's page down: {}", runs.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "));
    println!("  bytes committed below the marker: {}", here - ((here & !4095) - 4096 * (runs[0].1 - 1)));
}

fn main() {
    walk("main thread");
    std::thread::Builder::new().stack_size(1 << 20).spawn(|| walk("spawned, 1 MiB")).unwrap().join().unwrap();
    std::thread::Builder::new().stack_size(256 << 10).spawn(|| walk("spawned, 256 KiB")).unwrap().join().unwrap();
    unsafe {
        let handle = CreateThread(std::ptr::null(), 1 << 20, raw, std::ptr::null_mut(), 0x10000, std::ptr::null_mut());
        assert_ne!(handle, 0);
        WaitForSingleObject(handle, u32::MAX);
        CloseHandle(handle);
    }
}
