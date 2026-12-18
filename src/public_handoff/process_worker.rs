//! One Windows x64 compiler Job controlled outside the audio callback.

pub mod queue;

use super::{
    process_job::{JobStatus, ProcessJob},
    Handoff, PreparedBuild, Ticket,
};
use crate::{module, public, public_image, Result};
use musicalqlang::table_resource::sha256;
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    num::NonZeroU32,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const STOP_EXIT: u32 = 0xc265;

pub enum Outcome {
    Built(Box<PreparedBuild>),
    Cancelled,
    TimedOut,
    CompilerFailed(u32),
    ArtifactRefused(String),
}

pub struct Completion {
    pub ticket: Ticket,
    pub directory: PathBuf,
    pub job: JobStatus,
    pub outcome: Outcome,
}

#[derive(Clone, Copy)]
enum Stop {
    Cancelled,
    TimedOut,
}

struct StagedBuild {
    directory: PathBuf,
    source: Vec<u8>,
    descriptor: Vec<u8>,
    channels: bool,
    events: bool,
    _source_hold: File,
}

impl StagedBuild {
    fn new(source: &str, directory: PathBuf, events: bool) -> Result<Self> {
        if !directory.is_absolute() {
            return Err("absolute build directory required".into());
        }
        // A single-file build has no external source inputs to capture.
        let program = musicalqlang::compile(source, None).map_err(|e| e.to_string())?;
        let plan = public::lower_with_storage(&program, public::Storage::Ssa)?;
        let descriptor = module::descriptor(&plan)?;
        fs::create_dir(&directory).map_err(|e| format!("{}: {e}", directory.display()))?;
        let source_path = directory.join("source.aud");
        let mut writer = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&source_path)
            .map_err(|e| format!("{}: {e}", source_path.display()))?;
        writer
            .write_all(source.as_bytes())
            .map_err(|e| format!("{}: {e}", source_path.display()))?;
        drop(writer);
        let mut hold = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&source_path)
            .map_err(|e| format!("{}: {e}", source_path.display()))?;
        let mut saved = Vec::new();
        (&mut hold)
            .take(source.len() as u64 + 1)
            .read_to_end(&mut saved)
            .map_err(|e| format!("{}: {e}", source_path.display()))?;
        if saved != source.as_bytes() {
            return Err("staged build source differs from the request".into());
        }
        Ok(Self {
            directory,
            source: saved,
            descriptor,
            channels: plan.channels.is_some(),
            events,
            _source_hold: hold,
        })
    }

    fn arguments(&self) -> [OsString; 14] {
        [
            "build".into(),
            self.directory.join("source.aud").into_os_string(),
            "--abi".into(),
            "public".into(),
            "--backend".into(),
            "llvm".into(),
            "--public-storage".into(),
            "ssa".into(),
            "--llvm-opt".into(),
            "3".into(),
            "--public-events".into(),
            if self.events { "on" } else { "off" }.into(),
            "--out".into(),
            self.directory.clone().into_os_string(),
        ]
    }

    fn artifact(&self, ticket: Ticket) -> Result<Box<PreparedBuild>> {
        let read = |suffix: &str| {
            let path = self.directory.join(format!("public-llvm.{suffix}"));
            fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        if read("source.aud")? != self.source {
            return Err("completed public build source differs from its request".into());
        }
        let descriptor = read("descriptor.bin")?;
        if descriptor != self.descriptor {
            return Err("completed public build descriptor differs from its Plan".into());
        }
        let image = read("dll")?;
        match (self.channels, self.events) {
            (false, false) => public_image::verify(&image),
            (false, true) => public_image::verify_with_events(&image),
            (true, false) => public_image::verify_channels(&image),
            (true, true) => public_image::verify_channels_with_events(&image),
        }?;
        let image_sha256 = sha256(&image);
        Ok(Box::new(PreparedBuild {
            ticket,
            directory: self.directory.clone(),
            events: self.events,
            image,
            descriptor,
            image_sha256,
        }))
    }
}

struct ActiveBuild {
    job: ProcessJob,
    staged: StagedBuild,
    ticket: Ticket,
    started: Instant,
    limit: Duration,
    stop: Option<Stop>,
    termination_sent: bool,
}

impl ActiveBuild {
    fn cancel(&mut self) -> bool {
        if self.stop.is_some() {
            return false;
        }
        self.stop = Some(Stop::Cancelled);
        true
    }

    fn observe(&mut self) -> io::Result<Option<JobStatus>> {
        let job = self.job.status()?;
        if self.stop.is_none() && self.started.elapsed() >= self.limit {
            self.stop = Some(Stop::TimedOut);
        }
        if job.active_processes == 0 && job.root_exit_code.is_some() {
            return Ok(Some(job));
        }
        if job.active_processes != 0 && self.stop.is_some() && !self.termination_sent {
            self.job.terminate(STOP_EXIT)?;
            self.termination_sent = true;
        }
        Ok(None)
    }

    fn complete(self, job: JobStatus) -> Completion {
        let outcome = match (self.stop, job.root_exit_code.unwrap()) {
            (Some(Stop::Cancelled), _) => Outcome::Cancelled,
            (Some(Stop::TimedOut), _) => Outcome::TimedOut,
            (None, 0) => match self.staged.artifact(self.ticket.clone()) {
                Ok(build) => Outcome::Built(build),
                Err(error) => Outcome::ArtifactRefused(error),
            },
            (None, code) => Outcome::CompilerFailed(code),
        };
        Completion {
            ticket: self.ticket,
            directory: self.staged.directory,
            job,
            outcome,
        }
    }
}

/// Explicitly opt in with a trusted absolute compiler and inherited toolchain
/// environment. The caller owns the output parent and grants the worker and
/// compiler exclusive write access to the fresh attempt namespace.
pub struct ProcessWorker {
    compiler: PathBuf,
    process_limit: NonZeroU32,
    active: Option<ActiveBuild>,
}

impl ProcessWorker {
    pub fn new(compiler: PathBuf, process_limit: NonZeroU32) -> Self {
        Self {
            compiler,
            process_limit,
            active: None,
        }
    }

    /// Stage a standalone source with the default processor. The elapsed limit
    /// covers launch through observation of a drained Job. Source preparation
    /// and artifact intake are control-side operations outside that interval.
    pub fn start(
        &mut self,
        handoff: &mut Handoff,
        source: &str,
        directory: PathBuf,
        events: bool,
        limit: Duration,
    ) -> Result<Ticket> {
        let ticket = handoff.next_ticket()?;
        self.launch(ticket.clone(), source, directory, events, limit)?;
        handoff.select_ticket(&ticket);
        Ok(ticket)
    }

    fn launch(
        &mut self,
        ticket: Ticket,
        source: &str,
        directory: PathBuf,
        events: bool,
        limit: Duration,
    ) -> Result<()> {
        if self.active.is_some() {
            return Err("public compiler Job still occupies the build slot".into());
        }
        if !self.compiler.is_absolute() || limit.is_zero() {
            return Err(
                "an absolute compiler path and a positive elapsed limit are required".into(),
            );
        }
        let staged = StagedBuild::new(source, directory, events)?;
        let arguments = staged.arguments();
        let started = Instant::now();
        let job = ProcessJob::spawn(&self.compiler, &arguments, self.process_limit)
            .map_err(|e| format!("cannot start public compiler Job: {e}"))?;
        self.active = Some(ActiveBuild {
            job,
            staged,
            ticket,
            started,
            limit,
            stop: None,
            termination_sent: false,
        });
        Ok(())
    }

    /// Latch cancellation for this ticket. Poll to request termination and to
    /// release the slot after drainage. An already latched stop takes priority.
    pub fn cancel(&mut self, ticket: &Ticket) -> bool {
        let Some(active) = &mut self.active else {
            return false;
        };
        active.ticket.same_request(ticket) && active.cancel()
    }

    /// Both root exit and zero active Job members must be observed before the
    /// limit. After that instant the outcome is timeout even if the root exited
    /// successfully between polls. A Job API error keeps the same occupied slot.
    /// Only a built completion carries bytes for the caller to publish.
    pub fn poll(&mut self) -> io::Result<Option<Completion>> {
        let Some(active) = &mut self.active else {
            return Ok(None);
        };
        let Some(job) = active.observe()? else {
            return Ok(None);
        };
        Ok(self.active.take().map(|active| active.complete(job)))
    }
}

#[cfg(test)]
mod tests;
