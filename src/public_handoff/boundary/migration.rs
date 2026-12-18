//! One guarded activation of two already prepared and admitted instances.

use super::{connection, BoundarySelector, Control, Receipt, RequestError, Resolution, Slot};
use musicalqlang::host::{Instance, Module};
use std::sync::atomic::Ordering;

/// State words and exact loaded owners established by the off-callback
/// migration and admission path. The host owns both instances and advances
/// the frame for each committed callback.
pub struct MigrationAnchor<'a> {
    pub frame: u64,
    pub source: &'a Module,
    pub source_words: &'a [u32],
    pub target: &'a Module,
    pub target_words: &'a [u32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MigrationReceipt {
    Activated,
    AnchorMismatch,
    Cancelled,
    Closed,
}

pub struct MigrationControl(Control);

pub struct MigrationBoundary<'a> {
    selector: BoundarySelector,
    anchor: MigrationAnchor<'a>,
}

pub fn migration_connection(
    anchor: MigrationAnchor<'_>,
) -> (MigrationControl, MigrationBoundary<'_>) {
    let (control, selector) = connection(Slot::First);
    (
        MigrationControl(control),
        MigrationBoundary { selector, anchor },
    )
}

impl MigrationControl {
    pub fn request(&mut self) -> Result<(), RequestError> {
        self.0.request(Slot::Second)
    }

    pub fn cancel(&mut self) -> bool {
        self.0.cancel()
    }

    pub fn take_receipt(&mut self) -> Option<MigrationReceipt> {
        Some(match self.0.take_resolution()? {
            Resolution::Ordinary(Receipt::Selected(_)) => MigrationReceipt::Activated,
            Resolution::Ordinary(Receipt::Cancelled(_)) => MigrationReceipt::Cancelled,
            Resolution::Ordinary(Receipt::Closed(_)) => MigrationReceipt::Closed,
            Resolution::AnchorMismatch => MigrationReceipt::AnchorMismatch,
        })
    }
}

impl MigrationBoundary<'_> {
    /// Check the committed frame and complete state before selecting a slot.
    /// Borrows the prepared instances for the check. Selection performs no
    /// state import, allocation, loading or retirement.
    pub fn begin_callback(
        &mut self,
        frame: u64,
        source: &Instance<'_>,
        target: &Instance<'_>,
    ) -> Slot {
        let status = self.selector.status.load(Ordering::Acquire);
        let anchor = &self.anchor;
        self.selector.select_observed_if(status, |active| {
            active == Slot::First
                && frame == anchor.frame
                && source.belongs_to(anchor.source)
                && target.belongs_to(anchor.target)
                && source.state_bits() == anchor.source_words
                && target.state_bits() == anchor.target_words
        })
    }

    /// Consume the guard between callback dispatches once the destination is
    /// active. Closing the guard releases its borrows and preserves any
    /// unread terminal receipt. The host keeps the destination and can now
    /// retire the source on its owning thread.
    pub fn finish_activation(self) -> Result<(), Self> {
        if self.selector.active == Slot::Second {
            Ok(())
        } else {
            Err(self)
        }
    }
}
