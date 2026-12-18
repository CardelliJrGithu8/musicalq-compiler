use super::{Control, Options};
use musicalqlang::{accounting, host::Instance, ir::MAX_CHANNELS};
use std::{
    sync::{
        atomic::{AtomicU32, AtomicUsize, Ordering},
        OnceLock,
    },
    thread,
    time::Duration,
};

pub(super) struct Buffer {
    samples: Box<[AtomicU32]>,
    frames: usize,
    ready: AtomicUsize,
    pub(super) failure: OnceLock<Failure>,
}

pub(super) struct Failure {
    pub(super) stage: &'static str,
    pub(super) reason: String,
}

impl Buffer {
    pub(super) fn new(first: usize, frames: usize) -> Result<Self, String> {
        let length = frames
            .checked_mul(2)
            .ok_or("DSP lookahead length overflow")?;
        let mut samples = Vec::new();
        samples
            .try_reserve_exact(length)
            .map_err(|error| error.to_string())?;
        samples.resize_with(length, || AtomicU32::new(0));
        Ok(Self {
            samples: samples.into_boxed_slice(),
            frames,
            ready: AtomicUsize::new(first),
            failure: OnceLock::new(),
        })
    }

    pub(super) fn ready(&self) -> usize {
        self.ready.load(Ordering::Acquire)
    }

    pub(super) fn copy(&self, first: usize, end: usize, packet: &mut [f32]) -> Result<(), String> {
        if self.ready() < end {
            return Err(self.failure.get().map_or_else(
                || format!("DSP worker missed its output deadline at frame {first}"),
                |failure| failure.reason.clone(),
            ));
        }
        for (frame, pair) in (first..end).zip(packet.chunks_exact_mut(2)) {
            let index = 2 * (frame % self.frames);
            pair[0] = f32::from_bits(self.samples[index].load(Ordering::Relaxed));
            pair[1] = f32::from_bits(self.samples[index + 1].load(Ordering::Relaxed));
        }
        Ok(())
    }

    pub(super) fn produce(
        &self,
        control: &Control,
        options: &Options,
        instance: &mut Instance<'_>,
        input: Option<&[f32]>,
        replacement: bool,
    ) -> Result<(), String> {
        let (inputs, _) = instance.channels();
        let mut in_planes = Vec::new();
        for _ in 0..inputs {
            in_planes.push(super::zeros(options.block)?);
        }
        let mut left = super::zeros(options.block)?;
        let mut right = super::zeros(options.block)?;
        let mut at = self.ready();
        let retirement = if replacement {
            &control.missed
        } else {
            &control.retire_initial
        };
        while !control.stop.load(Ordering::Acquire) && !retirement.load(Ordering::Acquire) {
            let committed = control.frontier.load(Ordering::Acquire);
            let start = if replacement {
                committed.max(control.cut)
            } else {
                committed
            };
            let available = options.frames.min(start.saturating_add(self.frames));
            if at >= available {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            let end = available.min(at + options.block - at % options.block);
            let count = end - at;
            if let Some(input) = input {
                for (channel, plane) in in_planes.iter_mut().enumerate() {
                    for (frame, sample) in (at..end).zip(&mut plane[..count]) {
                        *sample = input[frame * inputs + channel];
                    }
                }
            }
            let mut views = [&[][..]; MAX_CHANNELS];
            for (view, plane) in views.iter_mut().zip(&in_planes) {
                *view = &plane[..count];
            }
            accounting::begin();
            let status = instance.process_channels(
                &views[..inputs],
                &mut [&mut left[..count], &mut right[..count]],
            );
            let (allocations, frees) = accounting::end();
            if status != 0 || allocations != 0 || frees != 0 {
                return Err(format!("native DSP at frame {at} returned {status} with {allocations} allocations and {frees} frees"));
            }
            for (frame, (&left, &right)) in (at..end).zip(left.iter().zip(&right)) {
                if !left.is_finite() || !right.is_finite() {
                    return Err(format!(
                        "native DSP produced a nonfinite sample at frame {frame}"
                    ));
                }
                let index = 2 * (frame % self.frames);
                self.samples[index].store(left.to_bits(), Ordering::Relaxed);
                self.samples[index + 1].store(right.to_bits(), Ordering::Relaxed);
            }
            at = end;
            self.ready.store(at, Ordering::Release);
        }
        Ok(())
    }
}
