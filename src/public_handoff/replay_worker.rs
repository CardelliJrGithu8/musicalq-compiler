//! One in-flight transfer of a sealed tape between serialized host and worker.

use super::{
    boundary::migration::{
        migration_connection, MigrationAnchor, MigrationBoundary, MigrationControl,
    },
    catch_up::{
        prepare_catch_up, prepare_stereo_catch_up, CatchUpError, ParameterMapping, ReplayOwner,
        ReplayPlan, ReplaySeed,
    },
    committed_tape::{CommittedStereoTape, CommittedTape, OwnedTape},
    PreparedBuild, Ticket,
};
use musicalqlang::{
    host::{Instance, InstanceCheckpoint, Module},
    table_resource::sha256,
};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    marker::PhantomData,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug, Eq, PartialEq)]
pub enum ReplayError {
    AlreadySelected,
    GenerationExhausted,
    ForeignOwner,
    NoLongerSelected,
    OwnerMismatch(ReplayOwner),
    ContinuationPosition,
    ContinuationBudget,
    ImageIdentity,
    ImageIo(String),
    Load(String),
    Prepare(ReplayOwner, String),
    Checkpoint(ReplayOwner),
    Replay(CatchUpError),
}

#[derive(Clone, PartialEq, Eq)]
struct ImageBinding {
    path: PathBuf,
    digest: String,
    bytes: u64,
}

#[derive(Clone, Copy)]
enum OpenStage {
    PathResolved,
    ReadHeld,
    DigestVerified,
    Mapped,
}

/// An admitted ordinary NativeV1 image held for the lifetime of its module.
pub struct ReplayImage {
    module: Module,
    _hold: File,
    binding: ImageBinding,
}

impl ReplayImage {
    /// Open an exact admitted image off the callback path.
    ///
    /// # Safety
    ///
    /// The expected digest and size must identify trusted executable code
    /// admitted for this loader and its ABI. The caller must control the
    /// resolved path and DLL dependencies through all host and worker opens,
    /// including ensuring the loader cannot resolve an alternate image.
    pub unsafe fn open(path: &Path, digest: &str, bytes: u64) -> Result<Self, ReplayError> {
        unsafe { Self::open_observed(path, digest, bytes, |_| {}) }
    }

    unsafe fn open_observed(
        path: &Path,
        digest: &str,
        bytes: u64,
        mut observe: impl FnMut(OpenStage),
    ) -> Result<Self, ReplayError> {
        if !path.is_absolute() || bytes == 0 || bytes == u64::MAX {
            return Err(ReplayError::ImageIdentity);
        }
        let binding = ImageBinding {
            path: fs::canonicalize(path).map_err(image_io)?,
            digest: digest.to_owned(),
            bytes,
        };
        observe(OpenStage::PathResolved);
        binding.open_observed(observe)
    }

    /// Hold and open the admitted on-disk image of a published event build.
    ///
    /// # Safety
    ///
    /// The expected digest must admit the candidate as trusted executable
    /// code for this loader. The path and dependency requirements of
    /// [Self::open] apply for the complete host and worker lifetime.
    pub unsafe fn open_prepared(
        build: &PreparedBuild,
        admitted_digest: &str,
    ) -> Result<Self, ReplayError> {
        if !build.events() || build.image_sha256() != admitted_digest {
            return Err(ReplayError::ImageIdentity);
        }
        let path = build.directory().join("public-llvm.dll");
        unsafe { Self::open(&path, admitted_digest, build.image().len() as u64) }
    }

    pub fn module(&self) -> &Module {
        &self.module
    }
}

impl ImageBinding {
    fn open(self) -> Result<ReplayImage, ReplayError> {
        self.open_observed(|_| {})
    }

    fn open_observed(self, mut observe: impl FnMut(OpenStage)) -> Result<ReplayImage, ReplayError> {
        // FILE_SHARE_READ permits the loader and independent workers to read,
        // while denying file writes and deletion until after the module drops.
        let mut hold = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&self.path)
            .map_err(image_io)?;
        let mut bytes = Vec::new();
        (&mut hold)
            .take(self.bytes + 1)
            .read_to_end(&mut bytes)
            .map_err(image_io)?;
        observe(OpenStage::ReadHeld);
        if bytes.len() as u64 != self.bytes || sha256(&bytes) != self.digest {
            return Err(ReplayError::ImageIdentity);
        }
        observe(OpenStage::DigestVerified);
        let module = unsafe { Module::load(&self.path) }.map_err(ReplayError::Load)?;
        observe(OpenStage::Mapped);
        Ok(ReplayImage {
            module,
            _hold: hold,
            binding: self,
        })
    }
}

#[cfg(test)]
#[path = "replay_worker_timing.rs"]
mod timing;

fn image_io(error: std::io::Error) -> ReplayError {
    ReplayError::ImageIo(error.to_string())
}

pub struct ReplayConfig<'a> {
    pub frame_budget: u64,
    pub sample_rate: f32,
    pub frame_capacity: u32,
    pub parameter_mapping: &'a [ParameterMapping],
}

pub struct ReplayHandoff<'source, 'target> {
    source: &'source ReplayImage,
    target: &'target ReplayImage,
    owner: Arc<()>,
    generation: u64,
    selected: Option<u64>,
}

/// Owned immutable input for a worker. The transferred tape, bindings and
/// state contain no live module or instance references.
pub struct ReplayRequest {
    ticket: Ticket,
    source: ImageBinding,
    target: ImageBinding,
    tape: ReplayTape,
    source_seed: Vec<u32>,
    target_seed: Vec<u32>,
    frontier_words: Vec<u32>,
    frame_budget: u64,
    sample_rate: f32,
    frame_capacity: u32,
    parameter_mapping: Vec<ParameterMapping>,
}

/// An exact image pair retained by one replay worker until it shuts down.
///
/// Create it on the owning worker thread. Each request prepares its own
/// instances and returns an owned receipt.
pub struct ReplayWorker {
    source: ReplayImage,
    target: ReplayImage,
}

impl ReplayWorker {
    /// Replay a request for the same held paths, sizes and digests.
    pub fn run(&self, request: ReplayRequest) -> Result<ReplayReceipt, ReplayError> {
        if self.source.binding != request.source {
            return Err(ReplayError::OwnerMismatch(ReplayOwner::Source));
        }
        if self.target.binding != request.target {
            return Err(ReplayError::OwnerMismatch(ReplayOwner::Target));
        }
        request.replay_on(&self.source, &self.target)
    }
}

enum ReplayTape {
    Mono(OwnedTape),
    Stereo(OwnedTape),
}

impl ReplayTape {
    fn data(&self) -> &OwnedTape {
        match self {
            Self::Mono(data) | Self::Stereo(data) => data,
        }
    }
}

#[derive(Debug)]
pub struct ReplayReceipt {
    ticket: Ticket,
    frame: u64,
    source_words: Vec<u32>,
    target_words: Vec<u32>,
    sample_rate: f32,
    frame_capacity: u32,
    parameter_mapping: Vec<ParameterMapping>,
    remaining_frames: u64,
}

/// A single pending activation on a serialized coordinator.
pub struct ReplayActivation<'control, 'source, 'target> {
    frame: u64,
    source: &'source Module,
    target: &'target Module,
    source_words: Vec<u32>,
    target_words: Vec<u32>,
    issued: bool,
    _coordinator: PhantomData<&'control mut ReplayHandoff<'source, 'target>>,
}

impl<'source, 'target> ReplayHandoff<'source, 'target> {
    pub fn new(source: &'source ReplayImage, target: &'target ReplayImage) -> Self {
        Self {
            source,
            target,
            owner: Arc::new(()),
            generation: 0,
            selected: None,
        }
    }

    /// Publish a sealed tape using the host's exact source and target owners.
    /// Seeds describe the checkpoint frame, and the frontier describes the
    /// source at the end of the tape. Submit between callback dispatches.
    pub fn submit(
        &mut self,
        tape: CommittedTape<'_>,
        source_seed: &Instance<'_>,
        target_seed: &Instance<'_>,
        frontier: &Instance<'_>,
        config: ReplayConfig<'_>,
    ) -> Result<ReplayRequest, ReplayError> {
        self.submit_tape(
            tape.source(),
            ReplayTape::Mono(tape.into_owned()),
            source_seed,
            target_seed,
            frontier,
            config,
        )
    }

    /// Transfer a planar tape to the worker using two admitted stereo images.
    pub fn submit_stereo(
        &mut self,
        tape: CommittedStereoTape<'_>,
        source_seed: &Instance<'_>,
        target_seed: &Instance<'_>,
        frontier: &Instance<'_>,
        config: ReplayConfig<'_>,
    ) -> Result<ReplayRequest, ReplayError> {
        let target = self.target.module();
        let shape = target.requirements();
        if shape.input_count != 2
            || shape.output_count != 2
            || target.event_requirements().is_none()
        {
            return Err(ReplayError::Replay(CatchUpError::Contract));
        }
        self.submit_tape(
            tape.source(),
            ReplayTape::Stereo(tape.into_owned()),
            source_seed,
            target_seed,
            frontier,
            config,
        )
    }

    fn submit_tape(
        &mut self,
        tape_owner: &Module,
        tape: ReplayTape,
        source_seed: &Instance<'_>,
        target_seed: &Instance<'_>,
        frontier: &Instance<'_>,
        config: ReplayConfig<'_>,
    ) -> Result<ReplayRequest, ReplayError> {
        if self.selected.is_some() {
            return Err(ReplayError::AlreadySelected);
        }
        if !std::ptr::eq(tape_owner, self.source.module())
            || !source_seed.belongs_to(self.source.module())
            || !frontier.belongs_to(self.source.module())
        {
            return Err(ReplayError::OwnerMismatch(ReplayOwner::Source));
        }
        if !target_seed.belongs_to(self.target.module()) {
            return Err(ReplayError::OwnerMismatch(ReplayOwner::Target));
        }
        let ticket = self.select_next()?;
        Ok(ReplayRequest {
            ticket,
            source: self.source.binding.clone(),
            target: self.target.binding.clone(),
            tape,
            source_seed: source_seed.state_bits().to_vec(),
            target_seed: target_seed.state_bits().to_vec(),
            frontier_words: frontier.state_bits().to_vec(),
            frame_budget: config.frame_budget,
            sample_rate: config.sample_rate,
            frame_capacity: config.frame_capacity,
            parameter_mapping: config.parameter_mapping.to_vec(),
        })
    }

    /// Schedule another sealed range from the worker's verified frontier.
    /// A refusal returns the receipt with its current publication credit.
    /// The original frame budget applies across the entire chain.
    pub fn continue_from(
        &mut self,
        receipt: ReplayReceipt,
        tape: CommittedTape<'_>,
        frontier: &Instance<'_>,
    ) -> Result<ReplayRequest, (ReplayError, ReplayReceipt)> {
        self.continue_tape(
            receipt,
            tape.source(),
            ReplayTape::Mono(tape.into_owned()),
            frontier,
        )
    }

    /// Spend the remaining budget on the next committed planar range.
    pub fn continue_stereo_from(
        &mut self,
        receipt: ReplayReceipt,
        tape: CommittedStereoTape<'_>,
        frontier: &Instance<'_>,
    ) -> Result<ReplayRequest, (ReplayError, ReplayReceipt)> {
        self.continue_tape(
            receipt,
            tape.source(),
            ReplayTape::Stereo(tape.into_owned()),
            frontier,
        )
    }

    fn continue_tape(
        &mut self,
        receipt: ReplayReceipt,
        tape_owner: &Module,
        tape: ReplayTape,
        frontier: &Instance<'_>,
    ) -> Result<ReplayRequest, (ReplayError, ReplayReceipt)> {
        if let Err(error) = self.check_ticket(&receipt.ticket) {
            return Err((error, receipt));
        }
        if !std::ptr::eq(tape_owner, self.source.module())
            || !frontier.belongs_to(self.source.module())
        {
            return Err((ReplayError::OwnerMismatch(ReplayOwner::Source), receipt));
        }
        let data = tape.data();
        if data.checkpoint_frame() != receipt.frame || data.frontier_frame() <= receipt.frame {
            return Err((ReplayError::ContinuationPosition, receipt));
        }
        if data.frontier_frame() - receipt.frame > receipt.remaining_frames {
            return Err((ReplayError::ContinuationBudget, receipt));
        }
        let ticket = match self.select_next() {
            Ok(ticket) => ticket,
            Err(error) => return Err((error, receipt)),
        };
        Ok(ReplayRequest {
            ticket,
            source: self.source.binding.clone(),
            target: self.target.binding.clone(),
            tape,
            source_seed: receipt.source_words,
            target_seed: receipt.target_words,
            frontier_words: frontier.state_bits().to_vec(),
            frame_budget: receipt.remaining_frames,
            sample_rate: receipt.sample_rate,
            frame_capacity: receipt.frame_capacity,
            parameter_mapping: receipt.parameter_mapping,
        })
    }

    /// Revoke publication. An executing worker can finish and return its data.
    pub fn cancel(&mut self, ticket: &Ticket) -> bool {
        if self.check_ticket(ticket).is_err() {
            return false;
        }
        self.selected = None;
        true
    }

    /// Import the worker's exact target words on the host owner thread.
    /// Release the pending activation before using this coordinator again.
    ///
    /// ```compile_fail,E0499
    /// use musicalqcompiler::public_handoff::replay_worker::{ReplayHandoff, ReplayReceipt};
    /// fn accept_while_pending(handoff: &mut ReplayHandoff<'_, '_>, a: ReplayReceipt, b: ReplayReceipt) {
    ///     let (_, mut pending) = handoff.accept(a).unwrap();
    ///     let _ = handoff.accept(b);
    ///     pending.connection();
    /// }
    /// ```
    pub fn accept<'control>(
        &'control mut self,
        receipt: ReplayReceipt,
    ) -> Result<
        (
            Instance<'target>,
            ReplayActivation<'control, 'source, 'target>,
        ),
        (ReplayError, ReplayReceipt),
    > {
        if let Err(error) = self.check_ticket(&receipt.ticket) {
            return Err((error, receipt));
        }
        let target = self.target.module();
        let result = seeded(
            target,
            receipt.sample_rate,
            receipt.frame_capacity,
            &receipt.target_words,
            ReplayOwner::Target,
        );
        let (mut instance, checkpoint) = match result {
            Ok(pair) => pair,
            Err(error) => return Err((error, receipt)),
        };
        if instance.restore_checkpoint(&checkpoint).is_err() {
            return Err((ReplayError::Checkpoint(ReplayOwner::Target), receipt));
        }
        self.selected = None;
        Ok((
            instance,
            ReplayActivation {
                frame: receipt.frame,
                source: self.source.module(),
                target,
                source_words: receipt.source_words,
                target_words: receipt.target_words,
                issued: false,
                _coordinator: PhantomData,
            },
        ))
    }

    fn check_ticket(&self, ticket: &Ticket) -> Result<(), ReplayError> {
        if !Arc::ptr_eq(&self.owner, &ticket.owner) {
            return Err(ReplayError::ForeignOwner);
        }
        if self.selected != Some(ticket.generation) {
            return Err(ReplayError::NoLongerSelected);
        }
        Ok(())
    }

    fn select_next(&mut self) -> Result<Ticket, ReplayError> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(ReplayError::GenerationExhausted)?;
        self.selected = Some(self.generation);
        Ok(Ticket {
            owner: self.owner.clone(),
            generation: self.generation,
        })
    }
}

impl ReplayRequest {
    pub fn ticket(&self) -> Ticket {
        self.ticket.clone()
    }

    /// Bind the exact images again on the worker and run the bounded replay.
    pub fn run(self) -> Result<ReplayReceipt, ReplayError> {
        let worker = self.open_worker()?;
        self.replay_on(&worker.source, &worker.target)
    }

    /// Open and hold this request's exact images for reuse by its worker.
    pub fn open_worker(&self) -> Result<ReplayWorker, ReplayError> {
        Ok(ReplayWorker {
            source: self.source.clone().open()?,
            target: self.target.clone().open()?,
        })
    }

    fn replay_on(
        self,
        source: &ReplayImage,
        target: &ReplayImage,
    ) -> Result<ReplayReceipt, ReplayError> {
        let (_, source_seed) = seeded(
            source.module(),
            self.sample_rate,
            self.frame_capacity,
            &self.source_seed,
            ReplayOwner::Source,
        )?;
        let (_, target_seed) = seeded(
            target.module(),
            self.sample_rate,
            self.frame_capacity,
            &self.target_seed,
            ReplayOwner::Target,
        )?;
        let source_seed = ReplaySeed {
            module: source.module(),
            checkpoint: &source_seed,
        };
        let target_seed = ReplaySeed {
            module: target.module(),
            checkpoint: &target_seed,
        };
        let candidate = match &self.tape {
            ReplayTape::Mono(data) => {
                let blocks: Vec<_> = data.blocks().collect();
                prepare_catch_up(source_seed, target_seed, &self.plan(&blocks))
            }
            ReplayTape::Stereo(data) => {
                let blocks: Vec<_> = data.stereo_blocks().collect();
                prepare_stereo_catch_up(source_seed, target_seed, &self.plan(&blocks))
            }
        }
        .map_err(ReplayError::Replay)?;
        let frame = self.tape.data().frontier_frame();
        // Catch-up verified the ordered endpoints and this request's budget.
        let replayed = frame - self.tape.data().checkpoint_frame();
        Ok(ReplayReceipt {
            ticket: self.ticket,
            frame,
            source_words: self.frontier_words,
            target_words: candidate.state_bits().to_vec(),
            sample_rate: self.sample_rate,
            frame_capacity: self.frame_capacity,
            parameter_mapping: self.parameter_mapping,
            remaining_frames: self.frame_budget - replayed,
        })
    }

    fn plan<'a, B>(&'a self, blocks: &'a [B]) -> ReplayPlan<'a, B> {
        ReplayPlan {
            checkpoint_frame: self.tape.data().checkpoint_frame(),
            frontier_frame: self.tape.data().frontier_frame(),
            frame_budget: self.frame_budget,
            sample_rate: self.sample_rate,
            frame_capacity: self.frame_capacity,
            blocks,
            parameter_mapping: &self.parameter_mapping,
            frontier_source_words: &self.frontier_words,
        }
    }
}

impl ReplayReceipt {
    pub fn frontier_frame(&self) -> u64 {
        self.frame
    }

    pub fn remaining_frames(&self) -> u64 {
        self.remaining_frames
    }
}

impl ReplayActivation<'_, '_, '_> {
    /// Issue the guarded boundary once for this accepted worker result.
    pub fn connection(&mut self) -> Option<(MigrationControl, MigrationBoundary<'_>)> {
        if self.issued {
            return None;
        }
        self.issued = true;
        Some(migration_connection(MigrationAnchor {
            frame: self.frame,
            source: self.source,
            source_words: &self.source_words,
            target: self.target,
            target_words: &self.target_words,
        }))
    }
}

fn seeded<'image>(
    module: &'image Module,
    rate: f32,
    frames: u32,
    words: &[u32],
    owner: ReplayOwner,
) -> Result<(Instance<'image>, InstanceCheckpoint<'image>), ReplayError> {
    if words.get(1..3) != Some(&[frames, rate.to_bits()]) {
        return Err(ReplayError::Checkpoint(owner));
    }
    let instance = module
        .instance(rate, frames)
        .map_err(|detail| ReplayError::Prepare(owner, detail))?;
    // Words are captured from a locally owned instance of this exact image
    // (either at submission or after worker replay).
    let checkpoint = unsafe { instance.import_checkpoint_words(words) }
        .map_err(|_| ReplayError::Checkpoint(owner))?;
    Ok((instance, checkpoint))
}
