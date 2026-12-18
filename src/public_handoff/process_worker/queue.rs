//! Latest-edit policy for the opt-in Windows process worker.

use super::{Outcome, ProcessWorker};
use crate::{
    public_handoff::{process_job::JobStatus, Handoff, PreparedBuild, PublishRefusal, Ticket},
    Result,
};
use std::{io, num::NonZeroU32, path::PathBuf, time::Duration};

#[derive(Debug, Eq, PartialEq)]
pub enum QueueOutcome {
    Ready,
    Cancelled,
    TimedOut,
    CompilerFailed(u32),
    ArtifactRefused(String),
    HandoffRefused(PublishRefusal),
}

#[derive(Debug)]
pub struct QueueCompletion {
    pub ticket: Ticket,
    pub directory: PathBuf,
    pub job: JobStatus,
    pub outcome: QueueOutcome,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shutdown {
    Open,
    Draining,
    Drained,
}

struct Edit {
    ticket: Ticket,
    source: String,
    directory: PathBuf,
    events: bool,
    limit: Duration,
}

/// One live Job, one latest unstarted edit and one accepted output. Use from
/// the control side, including polling, intake and teardown.
pub struct ProcessQueue {
    worker: ProcessWorker,
    handoff: Handoff,
    pending: Option<Edit>,
    shutting_down: bool,
}

impl ProcessQueue {
    pub fn new(compiler: PathBuf, process_limit: NonZeroU32) -> Self {
        Self {
            worker: ProcessWorker::new(compiler, process_limit),
            handoff: Handoff::default(),
            pending: None,
            shutting_down: false,
        }
    }

    /// Retain only the latest unstarted request. A previously started build
    /// keeps the worker credit while its Job is being cancelled.
    pub fn submit(
        &mut self,
        source: String,
        directory: PathBuf,
        events: bool,
        limit: Duration,
    ) -> Result<Ticket> {
        if self.shutting_down {
            return Err("public process queue is shut down".into());
        }
        let ticket = self.handoff.next_ticket()?;
        self.handoff.select_ticket(&ticket);
        self.pending = Some(Edit {
            ticket: ticket.clone(),
            source,
            directory,
            events,
            limit,
        });
        if let Some(active) = &mut self.worker.active {
            active.cancel();
        }
        Ok(ticket)
    }

    /// Remove an unstarted edit or latch cancellation of an exact active ticket.
    pub fn cancel(&mut self, ticket: &Ticket) -> bool {
        let pending = self
            .pending
            .as_ref()
            .is_some_and(|edit| edit.ticket.same_request(ticket));
        if pending {
            self.pending = None;
        } else if !self.worker.cancel(ticket) {
            return false;
        }
        self.handoff.cancel(ticket);
        true
    }

    /// Start the selected edit when there is no undrained Job or accepted
    /// output. On a start error consume that edit and preserve its directory.
    pub fn start_next(&mut self) -> Result<bool> {
        if self.shutting_down || self.worker.active.is_some() || self.handoff.ready.is_some() {
            return Ok(false);
        }
        let Some(edit) = self.pending.take() else {
            return Ok(false);
        };
        if let Err(error) = self.worker.launch(
            edit.ticket.clone(),
            &edit.source,
            edit.directory,
            edit.events,
            edit.limit,
        ) {
            self.handoff.cancel(&edit.ticket);
            return Err(error);
        }
        Ok(true)
    }

    /// Drive cancellation and deadlines, and collect a drained build. Job API
    /// failures retain the same worker credit so the caller can poll again.
    pub fn poll(&mut self) -> io::Result<Option<QueueCompletion>> {
        let Some(completion) = self.worker.poll()? else {
            return Ok(None);
        };
        let outcome = match completion.outcome {
            Outcome::Built(build) => match self.handoff.publish(build) {
                Ok(()) => QueueOutcome::Ready,
                Err((why, _)) => QueueOutcome::HandoffRefused(why),
            },
            Outcome::Cancelled => QueueOutcome::Cancelled,
            Outcome::TimedOut => QueueOutcome::TimedOut,
            Outcome::CompilerFailed(code) => QueueOutcome::CompilerFailed(code),
            Outcome::ArtifactRefused(why) => QueueOutcome::ArtifactRefused(why),
        };
        if outcome != QueueOutcome::Ready {
            self.handoff.cancel(&completion.ticket);
        }
        Ok(Some(QueueCompletion {
            ticket: completion.ticket,
            directory: completion.directory,
            job: completion.job,
            outcome,
        }))
    }

    pub fn take_ready(&mut self) -> Option<Box<PreparedBuild>> {
        self.handoff.take_ready()
    }

    /// Close the queue to further work. A caller must keep polling a draining
    /// Job. Any output accepted earlier remains available to take_ready.
    pub fn shutdown(&mut self) -> Shutdown {
        self.shutting_down = true;
        self.pending = None;
        self.handoff.selected = None;
        if let Some(active) = &mut self.worker.active {
            active.cancel();
        }
        self.shutdown_status()
    }

    pub fn shutdown_status(&self) -> Shutdown {
        if !self.shutting_down {
            Shutdown::Open
        } else if self.worker.active.is_some() {
            Shutdown::Draining
        } else {
            Shutdown::Drained
        }
    }
}
