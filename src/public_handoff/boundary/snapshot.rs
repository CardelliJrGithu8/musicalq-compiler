//! A single preallocated capture credit for one admitted Instance owner.

use super::{with_state, RequestError, CLOSED, IDLE, SEQUENCE_STEP, STATE_MASK};
use musicalqlang::host::{Instance, Module};
use std::sync::{
    atomic::{AtomicU32, AtomicU64, Ordering},
    Arc,
};

const REQUESTED: u64 = 1;
const WRITING: u64 = 2;
const READY: u64 = 3;
const CANCELLED: u64 = 4;
const OWNER_MISMATCH: u64 = 5;

struct Snapshot {
    status: AtomicU64,
    frame: AtomicU64,
    words: Box<[AtomicU32]>,
}

pub struct SnapshotControl(Arc<Snapshot>);

pub struct SnapshotBoundary<'a> {
    buffer: Arc<Snapshot>,
    source: &'a Module,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapshotReceipt {
    Captured { frame: u64 },
    OwnerMismatch,
    Cancelled,
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnapshotLengthError {
    pub required: usize,
    pub provided: usize,
}

/// Allocate the transfer buffer from the admitted Module requirements.
/// Create and release the endpoints outside the callback.
pub fn snapshot_connection(source: &Module) -> (SnapshotControl, SnapshotBoundary<'_>) {
    let buffer = Snapshot::allocate(source.requirements().state_bytes as usize / 4);
    (
        SnapshotControl(buffer.clone()),
        SnapshotBoundary { buffer, source },
    )
}

impl Snapshot {
    fn allocate(word_count: usize) -> Arc<Self> {
        Arc::new(Self {
            status: AtomicU64::new(IDLE),
            frame: AtomicU64::new(0),
            words: (0..word_count).map(|_| AtomicU32::new(0)).collect(),
        })
    }

    fn publish(&self, status: u64, frame: u64, words: Option<&[u32]>) {
        if status & STATE_MASK != REQUESTED
            || self
                .status
                .compare_exchange(
                    status,
                    with_state(status, WRITING),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
        {
            return;
        }
        let resolution = match words {
            Some(words) if words.len() == self.words.len() => {
                for (slot, word) in self.words.iter().zip(words) {
                    slot.store(*word, Ordering::Relaxed);
                }
                self.frame.store(frame, Ordering::Relaxed);
                READY
            }
            _ => OWNER_MISMATCH,
        };
        // Only the callback endpoint can close or publish. The control side
        // cannot cancel, consume, or submit a new request during WRITING.
        self.status
            .store(with_state(status, resolution), Ordering::Release);
    }
}

impl SnapshotBoundary<'_> {
    /// Call after a successful callback. The caller supplies its committed
    /// frame. A request copies only the exact admitted owner's state.
    pub fn after_callback(&mut self, frame: u64, active: &Instance<'_>) {
        let status = self.buffer.status.load(Ordering::Acquire);
        if status & STATE_MASK == REQUESTED {
            let words = active.belongs_to(self.source).then(|| active.state_bits());
            self.buffer.publish(status, frame, words);
        }
    }
}

impl Drop for SnapshotBoundary<'_> {
    fn drop(&mut self) {
        self.buffer.status.fetch_or(CLOSED, Ordering::AcqRel);
    }
}

impl SnapshotControl {
    pub fn word_count(&self) -> usize {
        self.0.words.len()
    }

    pub fn request(&mut self) -> Result<(), RequestError> {
        let status = self.0.status.load(Ordering::Acquire);
        if status & STATE_MASK != IDLE {
            return Err(if status & CLOSED != 0 {
                RequestError::Closed
            } else {
                RequestError::Busy
            });
        }
        let next = status
            .checked_add(SEQUENCE_STEP)
            .ok_or(RequestError::SequenceExhausted)?;
        self.0
            .status
            .compare_exchange(
                status,
                next | REQUESTED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .map(|_| ())
            .map_err(|actual| {
                if actual & CLOSED != 0 {
                    RequestError::Closed
                } else {
                    RequestError::Busy
                }
            })
    }

    /// Cancellation succeeds only before the callback claims the write.
    pub fn cancel(&mut self) -> bool {
        let status = self.0.status.load(Ordering::Acquire);
        status & STATE_MASK == REQUESTED
            && self
                .0
                .status
                .compare_exchange(
                    status,
                    with_state(status, CANCELLED),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
    }

    /// Only a captured receipt writes to the caller's output. Incorrect extent
    /// leaves the completed snapshot available for another read.
    pub fn take(
        &mut self,
        output: &mut [u32],
    ) -> Result<Option<SnapshotReceipt>, SnapshotLengthError> {
        let status = self.0.status.load(Ordering::Acquire);
        let closed = status & CLOSED;
        let phase = status & (STATE_MASK & !CLOSED);
        let receipt = match phase {
            READY => {
                if output.len() != self.word_count() {
                    return Err(SnapshotLengthError {
                        required: self.word_count(),
                        provided: output.len(),
                    });
                }
                SnapshotReceipt::Captured {
                    frame: self.0.frame.load(Ordering::Relaxed),
                }
            }
            OWNER_MISMATCH => SnapshotReceipt::OwnerMismatch,
            CANCELLED => SnapshotReceipt::Cancelled,
            REQUESTED if closed != 0 => SnapshotReceipt::Closed,
            _ => return Ok(None),
        };
        if self
            .0
            .status
            .compare_exchange(
                status,
                with_state(status, closed),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            return Ok(None);
        }
        // This is the only control endpoint. The callback cannot write
        // again until a new request, which requires this borrow to end.
        if phase == READY {
            for (word, slot) in output.iter_mut().zip(&self.0.words) {
                *word = slot.load(Ordering::Relaxed);
            }
        }
        Ok(Some(receipt))
    }
}

impl Drop for SnapshotControl {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_capture_observation_cannot_fill_the_reissued_credit() {
        let buffer = Snapshot::allocate(2);
        let mut control = SnapshotControl(buffer.clone());
        let mut output = [99; 2];
        control.request().unwrap();
        let obsolete = buffer.status.load(Ordering::Acquire);
        assert!(control.cancel());
        assert_eq!(
            control.take(&mut output),
            Ok(Some(SnapshotReceipt::Cancelled))
        );
        assert_eq!(output, [99; 2]);
        control.request().unwrap();
        buffer.publish(obsolete, 9, Some(&[1, 2]));
        assert_eq!(control.take(&mut output), Ok(None));
        let current = buffer.status.load(Ordering::Acquire);
        buffer.publish(current, 11, Some(&[3, 4]));
        assert_eq!(control.request(), Err(RequestError::Busy));
        assert_eq!(
            control.take(&mut [0]),
            Err(SnapshotLengthError {
                required: 2,
                provided: 1
            })
        );
        assert_eq!(
            control.take(&mut output),
            Ok(Some(SnapshotReceipt::Captured { frame: 11 }))
        );
        assert_eq!(output, [3, 4]);
        assert_eq!(control.take(&mut output), Ok(None));
    }

    #[test]
    fn closure_retains_unread_capture_and_resolves_unclaimed_request() {
        for filled in [false, true] {
            let buffer = Snapshot::allocate(1);
            let mut control = SnapshotControl(buffer.clone());
            let mut output = [99];
            control.request().unwrap();
            if filled {
                buffer.publish(buffer.status.load(Ordering::Acquire), 17, Some(&[3]));
            }
            buffer.status.fetch_or(CLOSED, Ordering::AcqRel);
            let expected = if filled {
                SnapshotReceipt::Captured { frame: 17 }
            } else {
                SnapshotReceipt::Closed
            };
            assert_eq!(control.take(&mut output), Ok(Some(expected)));
            assert_eq!(output, if filled { [3] } else { [99] });
            assert_eq!(control.request(), Err(RequestError::Closed));
            assert_eq!(control.take(&mut output), Ok(None));
        }
    }

    #[test]
    fn exhausted_sequence_does_not_reissue() {
        let buffer = Snapshot::allocate(1);
        let mut control = SnapshotControl(buffer.clone());
        let exhausted = u64::MAX & !STATE_MASK;
        buffer.status.store(exhausted, Ordering::Release);
        assert_eq!(control.request(), Err(RequestError::SequenceExhausted));
        assert_eq!(buffer.status.load(Ordering::Acquire), exhausted);
    }

    #[test]
    fn concurrent_capture_and_cancel_publish_only_complete_snapshots() {
        use std::{
            sync::Barrier,
            thread,
            time::{Duration, Instant},
        };

        let buffer = Snapshot::allocate(2);
        let mut control = SnapshotControl(buffer.clone());
        let barrier = Barrier::new(2);
        thread::scope(|scope| {
            scope.spawn(|| {
                for frame in 1..=4096u32 {
                    barrier.wait();
                    buffer.publish(
                        buffer.status.load(Ordering::Acquire),
                        frame.into(),
                        Some(&[frame, !frame]),
                    );
                    barrier.wait();
                }
            });
            for frame in 1..=4096u32 {
                control.request().unwrap();
                barrier.wait();
                let cancelled = control.cancel();
                let mut output = [0; 2];
                let start = Instant::now();
                let receipt = loop {
                    if let Some(receipt) = control.take(&mut output).unwrap() {
                        break receipt;
                    }
                    assert!(start.elapsed() < Duration::from_secs(2));
                    thread::yield_now();
                };
                if cancelled {
                    assert_eq!((receipt, output), (SnapshotReceipt::Cancelled, [0, 0]));
                } else {
                    assert_eq!(
                        (receipt, output),
                        (
                            SnapshotReceipt::Captured {
                                frame: frame.into()
                            },
                            [frame, !frame]
                        )
                    );
                }
                barrier.wait();
            }
        });
    }
}
