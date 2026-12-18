//! Control-side handoff for public LLVM SSA builds prepared by a worker.
//!
//! Accepting a build here transfers owned bytes to the caller. A runtime still
//! has to admit the image and prepare its own instance before processing.

pub mod boundary;
pub mod catch_up;
pub mod committed_tape;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod process_job;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod process_worker;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod replay_worker;
pub mod worker_queue;

use crate::{artifact::Backend, module, public, Result};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug)]
pub struct Ticket {
    owner: Arc<()>,
    generation: u64,
}

#[cfg(all(windows, target_arch = "x86_64"))]
impl Ticket {
    fn same_request(&self, other: &Self) -> bool {
        self.generation == other.generation && Arc::ptr_eq(&self.owner, &other.owner)
    }
}

/// One owned request and one chance to complete it. Move this to the worker.
pub struct BuildRequest {
    ticket: Ticket,
    program: Program,
    directory: PathBuf,
    events: bool,
}

impl BuildRequest {
    pub fn ticket(&self) -> Ticket {
        self.ticket.clone()
    }

    /// Build into a new directory so a prior attempt cannot supply any payload.
    /// Call from a worker with sole write access to the selected output path.
    pub fn build(self) -> Result<Box<PreparedBuild>> {
        let Self {
            ticket,
            program,
            directory,
            events,
        } = self;
        let io_error = |error: std::io::Error| format!("{}: {error}", directory.display());
        fs::create_dir(&directory).map_err(io_error)?;
        let artifact = public::build_tables(
            &program,
            Backend::Llvm,
            &directory,
            3,
            events,
            public::LlvmOptions::default(),
        )?;
        let image = fs::read(&artifact.dll).map_err(io_error)?;
        let descriptor =
            fs::read(artifact.dll.with_extension("descriptor.bin")).map_err(io_error)?;
        if descriptor != module::descriptor(&artifact.plan)? {
            return Err("the completed public build descriptor differs from its Plan".into());
        }
        let image_sha256 = sha256(&image);
        Ok(Box::new(PreparedBuild {
            ticket,
            directory,
            events,
            image,
            descriptor,
            image_sha256,
        }))
    }
}

/// Owned, byte-bound completion of the fixed public LLVM profile.
pub struct PreparedBuild {
    ticket: Ticket,
    directory: PathBuf,
    events: bool,
    image: Vec<u8>,
    descriptor: Vec<u8>,
    image_sha256: String,
}

impl PreparedBuild {
    pub fn directory(&self) -> &Path {
        &self.directory
    }
    pub fn events(&self) -> bool {
        self.events
    }
    pub fn image(&self) -> &[u8] {
        &self.image
    }
    pub fn descriptor(&self) -> &[u8] {
        &self.descriptor
    }
    pub fn image_sha256(&self) -> &str {
        &self.image_sha256
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PublishRefusal {
    ForeignOwner,
    NoLongerSelected,
    ReadySlotFull,
}

/// Owned by one control thread. The already accepted result remains available
/// until consumed, including while a newer request is building.
#[derive(Default)]
pub struct Handoff {
    owner: Arc<()>,
    generation: u64,
    selected: Option<u64>,
    ready: Option<Box<PreparedBuild>>,
}

impl Handoff {
    /// Select a new LLVM O3 public SSA request, invalidating pending older work.
    pub fn select(
        &mut self,
        program: Program,
        directory: PathBuf,
        events: bool,
    ) -> Result<BuildRequest> {
        let ticket = self.next_ticket()?;
        self.select_ticket(&ticket);
        Ok(BuildRequest {
            ticket,
            program,
            directory,
            events,
        })
    }

    fn next_ticket(&self) -> Result<Ticket> {
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("public build generation exhausted")?;
        Ok(Ticket {
            owner: self.owner.clone(),
            generation,
        })
    }

    fn select_ticket(&mut self, ticket: &Ticket) {
        self.generation = ticket.generation;
        self.selected = Some(ticket.generation);
    }

    /// Cancel a still-pending request. Cancellation affects publication only.
    pub fn cancel(&mut self, ticket: &Ticket) -> bool {
        if !Arc::ptr_eq(&self.owner, &ticket.owner) || self.selected != Some(ticket.generation) {
            return false;
        }
        self.selected = None;
        true
    }

    /// On refusal, return ownership for retry or teardown on the control side.
    pub fn publish(
        &mut self,
        build: Box<PreparedBuild>,
    ) -> std::result::Result<(), (PublishRefusal, Box<PreparedBuild>)> {
        if !Arc::ptr_eq(&self.owner, &build.ticket.owner) {
            return Err((PublishRefusal::ForeignOwner, build));
        }
        if self.selected != Some(build.ticket.generation) {
            return Err((PublishRefusal::NoLongerSelected, build));
        }
        if self.ready.is_some() {
            return Err((PublishRefusal::ReadySlotFull, build));
        }
        self.selected = None;
        self.ready = Some(build);
        Ok(())
    }

    pub fn take_ready(&mut self) -> Option<Box<PreparedBuild>> {
        self.ready.take()
    }
}
