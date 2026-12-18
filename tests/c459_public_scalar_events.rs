//! Isolated host for the exact C458 public Legacy event images.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::host::{Event, Module};

#[path = "support/c459_public_scalar_events.rs"]
mod public_scalar_events;

const SENTINEL: u32 = 0x7fc01234;

fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<Event> {
    events.iter().filter(|(offset, _, _)| (start..end).contains(&(*offset as usize)))
        .map(|&(offset, index, value)| Event { offset: offset - start as u32, index, value: f32::from_bits(value) })
        .collect()
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags)); }
}

struct CallerMode(u32);

impl CallerMode {
    fn install(value: u32) -> Self {
        let before = mxcsr();
        set_mxcsr(value);
        Self(before)
    }
}

impl Drop for CallerMode {
    fn drop(&mut self) {
        set_mxcsr(self.0);
    }
}
