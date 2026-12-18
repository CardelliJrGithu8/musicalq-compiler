//! A control-side worker limit for public builds. Shutdown joins the owned
//! worker, so the queue and its teardown belong outside the callback path.

use super::{BuildRequest, Handoff, PreparedBuild, Ticket};
use crate::Result;
use musicalqlang::ir::Program;
use std::{
    path::PathBuf,
    thread::{self, JoinHandle},
};

#[derive(Debug, Eq, PartialEq)]
pub enum Completion {
    Ready,
    Superseded,
    Failed(String),
}

struct Worker {
    ticket: Ticket,
    thread: JoinHandle<Result<Box<PreparedBuild>>>,
}

/// Holds one running build and the latest queued request. An accepted result
/// stays available until taken. The next build waits while that slot is full.
#[derive(Default)]
pub struct BuildQueue {
    handoff: Handoff,
    queued: Option<BuildRequest>,
    worker: Option<Worker>,
}

impl BuildQueue {
    /// Replace the pending edit and make any earlier running result ineligible.
    pub fn submit(&mut self, program: Program, directory: PathBuf, events: bool) -> Result<Ticket> {
        let request = self.handoff.select(program, directory, events)?;
        let ticket = request.ticket();
        self.queued = Some(request);
        Ok(ticket)
    }

    /// Disarm publication. A running compiler finishes under the same worker
    /// credit even if its result is now obsolete.
    pub fn cancel(&mut self, ticket: &Ticket) -> bool {
        if !self.handoff.cancel(ticket) {
            return false;
        }
        self.queued = None;
        true
    }

    /// Start one queued build when both the worker and ready slot are free.
    pub fn start_next(&mut self) -> Result<bool> {
        if self.worker.is_some() || self.handoff.ready.is_some() {
            return Ok(false);
        }
        let Some(request) = self.queued.take() else {
            return Ok(false);
        };
        let ticket = request.ticket();
        match thread::Builder::new()
            .name("musicalq-build".into())
            .spawn(move || request.build())
        {
            Ok(thread) => {
                self.worker = Some(Worker { ticket, thread });
                Ok(true)
            }
            Err(error) => {
                self.handoff.cancel(&ticket);
                Err(format!("cannot start public build worker: {error}"))
            }
        }
    }

    /// Collect a completed worker. The queue keeps the credit until collection
    /// so a caller cannot start another worker while an outcome is outstanding.
    pub fn poll(&mut self) -> Option<Completion> {
        if !self.worker.as_ref()?.thread.is_finished() {
            return None;
        }
        let Worker { ticket, thread } = self.worker.take()?;
        let outcome = thread
            .join()
            .unwrap_or_else(|_| Err("public build worker panicked".into()));
        if self.handoff.selected != Some(ticket.generation) {
            return Some(Completion::Superseded);
        }
        Some(match outcome {
            Ok(artifact) => match self.handoff.publish(artifact) {
                Ok(()) => Completion::Ready,
                Err((refusal, _)) => {
                    self.handoff.cancel(&ticket);
                    Completion::Failed(format!("completed build handoff refused: {refusal:?}"))
                }
            },
            Err(error) => {
                self.handoff.cancel(&ticket);
                Completion::Failed(error)
            }
        })
    }

    pub fn take_ready(&mut self) -> Option<Box<PreparedBuild>> {
        self.handoff.take_ready()
    }
}

impl Drop for BuildQueue {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.thread.join();
        }
    }
}
