use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const INBOX_CAPACITY: usize = 2048;
const CALLBACK_FUNCTION: u32 = 0x0003_0000;
const MIDI_IO_STATUS: u32 = 0x20;
const MIM_DATA: u32 = 0x3c3;
const MIM_ERROR: u32 = 0x3c5;
const MIM_MOREDATA: u32 = 0x3cc;

#[repr(C)]
#[derive(Default)]
struct Caps {
    manufacturer: u16,
    product: u16,
    version: u32,
    name: [u16; 32],
    support: u32,
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn midiInGetNumDevs() -> u32;
    fn midiInGetDevCapsW(id: usize, caps: *mut Caps, bytes: u32) -> u32;
    fn midiInOpen(handle: *mut usize, id: u32, callback: usize, context: usize, flags: u32) -> u32;
    fn midiInStart(handle: usize) -> u32;
    fn midiInStop(handle: usize) -> u32;
    fn midiInClose(handle: usize) -> u32;
}

#[derive(Clone, Copy)]
pub(super) struct Packet {
    pub milliseconds: u32,
    pub word: u32,
}

struct Inbox {
    slots: [AtomicU64; INBOX_CAPACITY],
    writing: AtomicBool,
    loss: AtomicBool,
    driver_error: AtomicBool,
    head: AtomicU64,
    tail: AtomicU64,
}

impl Inbox {
    const fn new() -> Self {
        Self {
            slots: [const { AtomicU64::new(0) }; INBOX_CAPACITY],
            writing: AtomicBool::new(false),
            loss: AtomicBool::new(false),
            driver_error: AtomicBool::new(false),
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
        }
    }

    fn push(&self, milliseconds: u32, word: u32) {
        if self.writing.swap(true, Ordering::Acquire) {
            self.loss.store(true, Ordering::Release);
            return;
        }
        let head = self.head.load(Ordering::Relaxed);
        let used = head.wrapping_sub(self.tail.load(Ordering::Acquire));
        if used >= INBOX_CAPACITY as u64 {
            self.loss.store(true, Ordering::Release);
        } else {
            self.slots[head as usize % INBOX_CAPACITY].store(
                (u64::from(milliseconds) << 32) | u64::from(word),
                Ordering::Relaxed,
            );
            self.head.store(head.wrapping_add(1), Ordering::Release);
        }
        self.writing.store(false, Ordering::Release);
    }

    fn pop(&self) -> Option<Packet> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None;
        }
        let packed = self.slots[tail as usize % INBOX_CAPACITY].load(Ordering::Relaxed);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(Packet {
            milliseconds: (packed >> 32) as u32,
            word: packed as u32,
        })
    }

    fn health(&self) -> Result<(), &'static str> {
        if self.driver_error.load(Ordering::Acquire) {
            return Err("WinMM reported a malformed input message");
        }
        if self.loss.load(Ordering::Acquire) {
            return Err("WinMM input queue overflowed or callbacks overlapped");
        }
        Ok(())
    }
}

static INBOX: Inbox = Inbox::new();
static CLAIMED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn callback(
    _: usize,
    message: u32,
    _: usize,
    word: usize,
    timestamp: usize,
) {
    receive(&INBOX, message, word, timestamp);
}

fn receive(inbox: &Inbox, message: u32, word: usize, timestamp: usize) {
    match message {
        MIM_DATA | MIM_MOREDATA => inbox.push(timestamp as u32, (word as u32) & 0x00ff_ffff),
        MIM_ERROR => inbox.driver_error.store(true, Ordering::Release),
        _ => {}
    }
}

fn check(operation: &str, status: u32) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{operation} failed with MMRESULT {status}"))
    }
}

pub(super) fn devices() -> Result<Vec<(u32, String)>, String> {
    let count = unsafe { midiInGetNumDevs() };
    (0..count)
        .map(|id| {
            let mut caps = Caps::default();
            let status =
                unsafe { midiInGetDevCapsW(id as usize, &mut caps, size_of::<Caps>() as u32) };
            check("midiInGetDevCapsW", status)?;
            let name = caps.name.split(|&unit| unit == 0).next().unwrap();
            Ok((id, String::from_utf16_lossy(name)))
        })
        .collect()
}

pub(super) struct Input {
    handle: usize,
}

impl Input {
    pub(super) fn open(id: u32) -> Result<Self, String> {
        if id >= unsafe { midiInGetNumDevs() } {
            return Err(format!("MIDI input device {id} is unavailable"));
        }
        if CLAIMED.swap(true, Ordering::AcqRel) {
            return Err("one WinMM input is supported per playback process".into());
        }
        let mut handle = 0;
        let status = unsafe {
            midiInOpen(
                &mut handle,
                id,
                callback as *const () as usize,
                0,
                CALLBACK_FUNCTION | MIDI_IO_STATUS,
            )
        };
        check("midiInOpen", status)?;
        Ok(Self { handle })
    }

    pub(super) fn start(&self) -> Result<(), String> {
        check("midiInStart", unsafe { midiInStart(self.handle) })
    }

    pub(super) fn packet(&self) -> Option<Packet> {
        INBOX.pop()
    }

    pub(super) fn health(&self) -> Result<(), &'static str> {
        INBOX.health()
    }

    pub(super) fn finish(mut self) -> Result<u64, String> {
        let stop = unsafe { midiInStop(self.handle) };
        let close = unsafe { midiInClose(self.handle) };
        if close == 0 {
            self.handle = 0;
        }
        check("midiInStop", stop)?;
        check("midiInClose", close)?;
        INBOX.health()?;
        let mut pending = 0;
        while INBOX.pop().is_some() {
            pending += 1;
        }
        Ok(pending)
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                midiInStop(self.handle);
                midiInClose(self.handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winmm_short_message_queue_preserves_timestamps_and_surfaces_loss() {
        let inbox = Inbox::new();
        for millisecond in 0..INBOX_CAPACITY {
            receive(&inbox, MIM_MOREDATA, 0xff6765b4, millisecond);
        }
        assert!(inbox.health().is_ok());
        receive(&inbox, MIM_DATA, 0x112233, INBOX_CAPACITY);
        assert!(inbox.health().unwrap_err().contains("overflowed"));
        for millisecond in 0..INBOX_CAPACITY {
            let packet = inbox.pop().unwrap();
            assert_eq!(packet.milliseconds, millisecond as u32);
            assert_eq!(packet.word, 0x006765b4);
        }
        assert!(inbox.pop().is_none());

        let inbox = Inbox::new();
        inbox.writing.store(true, Ordering::Relaxed);
        receive(&inbox, MIM_DATA, 0x332211, 9);
        assert!(inbox.health().unwrap_err().contains("overlapped"));
        assert!(inbox.pop().is_none());
        receive(&inbox, MIM_ERROR, 0, 0);
        assert!(inbox.health().unwrap_err().contains("malformed"));
    }

    #[test]
    fn winmm_queue_reuses_slots_while_the_consumer_drains() {
        let inbox = Inbox::new();
        let count = (INBOX_CAPACITY * 4) as u32;
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for index in 0..count {
                    while u64::from(index) - inbox.tail.load(Ordering::Acquire)
                        >= INBOX_CAPACITY as u64
                    {
                        std::thread::yield_now();
                    }
                    receive(
                        &inbox,
                        MIM_DATA,
                        (index << 8 | 0xb0) as usize,
                        index as usize,
                    );
                }
            });
            for index in 0..count {
                let packet = loop {
                    if let Some(packet) = inbox.pop() {
                        break packet;
                    }
                    std::thread::yield_now();
                };
                assert_eq!(packet.milliseconds, index);
                assert_eq!(packet.word, index << 8 | 0xb0);
            }
        });
        assert!(inbox.pop().is_none());
        assert!(inbox.health().is_ok());
    }
}
