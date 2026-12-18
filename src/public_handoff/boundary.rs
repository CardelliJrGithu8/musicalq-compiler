//! One outstanding slot request between a control thread and a callback owner.
//!
//! Both slots must already be prepared and owned by the processing side. This
//! connection carries only slot identifiers. Hold the endpoints across calls
//! and release them outside the callback.

use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

pub mod migration;
pub mod snapshot;

const IDLE: u64 = 0;
const REQUEST_FIRST: u64 = 1;
const REQUEST_SECOND: u64 = 2;
const SELECTED_FIRST: u64 = 3;
const SELECTED_SECOND: u64 = 4;
const CANCELLED_FIRST: u64 = 5;
const CANCELLED_SECOND: u64 = 6;
const ANCHOR_MISMATCH: u64 = 7;
const CLOSED: u64 = 0x80;
// Keep a request's sequence in the same compare-and-exchange as its state.
// Cancellation, receipt consumption and same-slot reissue must never recreate
// the word a callback observed before those operations.
const STATE_MASK: u64 = 0xff;
const SEQUENCE_STEP: u64 = STATE_MASK + 1;

fn with_state(word: u64, state: u64) -> u64 {
    (word & !STATE_MASK) | state
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Slot {
    First,
    Second,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestError {
    Busy,
    Closed,
    SequenceExhausted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Receipt {
    Selected(Slot),
    Cancelled(Slot),
    Closed(Slot),
}

enum Resolution {
    Ordinary(Receipt),
    AnchorMismatch,
}

pub struct Control {
    status: Arc<AtomicU64>,
}

pub struct BoundarySelector {
    status: Arc<AtomicU64>,
    active: Slot,
}

pub fn connection(initial: Slot) -> (Control, BoundarySelector) {
    let status = Arc::new(AtomicU64::new(IDLE));
    let control = Control {
        status: status.clone(),
    };
    let selector = BoundarySelector {
        status,
        active: initial,
    };
    (control, selector)
}

impl Control {
    /// The preceding request must be resolved and its receipt taken first.
    pub fn request(&mut self, slot: Slot) -> Result<(), RequestError> {
        let status = self.status.load(Ordering::Acquire);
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
        let request = match slot {
            Slot::First => REQUEST_FIRST,
            Slot::Second => REQUEST_SECOND,
        };
        self.status
            .compare_exchange(status, next | request, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|status| {
                if status & CLOSED != 0 {
                    RequestError::Closed
                } else {
                    RequestError::Busy
                }
            })
    }

    /// A cancellation that loses to selection leaves the selected receipt intact.
    pub fn cancel(&mut self) -> bool {
        let status = self.status.load(Ordering::Acquire);
        let cancelled = match status & STATE_MASK {
            REQUEST_FIRST => CANCELLED_FIRST,
            REQUEST_SECOND => CANCELLED_SECOND,
            _ => return false,
        };
        self.status
            .compare_exchange(
                status,
                with_state(status, cancelled),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    /// Read a terminal receipt once. A concurrent shutdown may require another poll.
    pub fn take_receipt(&mut self) -> Option<Receipt> {
        match self.take_resolution()? {
            Resolution::Ordinary(receipt) => Some(receipt),
            Resolution::AnchorMismatch => None,
        }
    }

    fn take_resolution(&mut self) -> Option<Resolution> {
        let status = self.status.load(Ordering::Acquire);
        let closed = status & CLOSED;
        let receipt = match status & (STATE_MASK & !CLOSED) {
            SELECTED_FIRST => Receipt::Selected(Slot::First),
            SELECTED_SECOND => Receipt::Selected(Slot::Second),
            CANCELLED_FIRST => Receipt::Cancelled(Slot::First),
            CANCELLED_SECOND => Receipt::Cancelled(Slot::Second),
            REQUEST_FIRST if closed != 0 => Receipt::Closed(Slot::First),
            REQUEST_SECOND if closed != 0 => Receipt::Closed(Slot::Second),
            ANCHOR_MISMATCH => return self.consume_resolution(status, Resolution::AnchorMismatch),
            _ => return None,
        };
        self.consume_resolution(status, Resolution::Ordinary(receipt))
    }

    fn consume_resolution(&self, status: u64, receipt: Resolution) -> Option<Resolution> {
        self.status
            .compare_exchange(
                status,
                with_state(status, status & CLOSED),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .ok()
            .map(|_| receipt)
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl BoundarySelector {
    /// Call once before dispatching each callback, after the previous call returns.
    /// Selection itself does no I/O, allocation, reclamation or state transfer.
    pub fn begin_callback(&mut self) -> Slot {
        let status = self.status.load(Ordering::Acquire);
        self.select_observed(status)
    }

    fn select_observed(&mut self, status: u64) -> Slot {
        self.select_observed_if(status, |_| true)
    }

    fn select_observed_if(&mut self, status: u64, accepts: impl FnOnce(Slot) -> bool) -> Slot {
        let (target, receipt) = match status & STATE_MASK {
            REQUEST_FIRST => (Slot::First, SELECTED_FIRST),
            REQUEST_SECOND => (Slot::Second, SELECTED_SECOND),
            _ => return self.active,
        };
        let accepted = accepts(self.active);
        let resolution = if accepted { receipt } else { ANCHOR_MISMATCH };
        if self
            .status
            .compare_exchange(
                status,
                with_state(status, resolution),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
            && accepted
        {
            self.active = target;
        }
        self.active
    }
}

impl Drop for BoundarySelector {
    fn drop(&mut self) {
        self.status.fetch_or(CLOSED, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_resubmitted_after_the_boundary_waits_for_the_next_callback() {
        let (mut control, mut selector) = connection(Slot::First);
        control.request(Slot::Second).unwrap();
        let sampled = selector.status.load(Ordering::Acquire);
        assert!(control.cancel());
        assert_eq!(
            control.take_receipt(),
            Some(Receipt::Cancelled(Slot::Second))
        );
        control.request(Slot::Second).unwrap();
        assert_eq!(selector.select_observed(sampled), Slot::First);
        assert_eq!(control.take_receipt(), None);
        assert_eq!(selector.begin_callback(), Slot::Second);
        assert_eq!(
            control.take_receipt(),
            Some(Receipt::Selected(Slot::Second))
        );
    }

    #[test]
    fn final_sequence_resolves_and_future_requests_refuse_without_wrapping() {
        let (mut control, mut selector) = connection(Slot::First);
        let last_idle = u64::MAX & !STATE_MASK;
        control
            .status
            .store(last_idle - SEQUENCE_STEP, Ordering::Release);
        control.request(Slot::Second).unwrap();
        assert_eq!(selector.begin_callback(), Slot::Second);
        assert_eq!(
            control.take_receipt(),
            Some(Receipt::Selected(Slot::Second))
        );
        assert_eq!(
            control.request(Slot::First),
            Err(RequestError::SequenceExhausted)
        );
        assert_eq!(control.status.load(Ordering::Acquire), last_idle);
        assert_eq!(selector.begin_callback(), Slot::Second);
        assert_eq!(control.take_receipt(), None);
    }

    #[test]
    fn stale_guard_cannot_resolve_a_reissued_request() {
        let (mut control, mut selector) = connection(Slot::First);
        control.request(Slot::Second).unwrap();
        let observed = selector.status.load(Ordering::Acquire);
        assert!(control.cancel());
        assert_eq!(
            control.take_receipt(),
            Some(Receipt::Cancelled(Slot::Second))
        );
        control.request(Slot::Second).unwrap();
        assert_eq!(
            selector.select_observed_if(observed, |_| false),
            Slot::First
        );
        assert!(control.take_resolution().is_none());
        let observed = selector.status.load(Ordering::Acquire);
        assert_eq!(
            selector.select_observed_if(observed, |_| false),
            Slot::First
        );
        drop(selector);
        assert!(matches!(
            control.take_resolution(),
            Some(Resolution::AnchorMismatch)
        ));
        assert!(control.take_resolution().is_none());
        assert_eq!(control.request(Slot::Second), Err(RequestError::Closed));
    }
}
