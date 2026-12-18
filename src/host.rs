use crate::{module::{self, BlockV1, MAX_EVENTS, MAX_FRAMES}, plan::Plan, Result};
use std::{ffi::{c_void, CString}, path::Path};

type Tick = unsafe extern "C" fn(*mut u32, *const f32, f32, f32) -> f32;
type Process = unsafe extern "C" fn(*mut u32, *const f32, *const BlockV1);
type Query = unsafe extern "C" fn() -> *const u8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessError {
    InvalidBuffers,
    InvalidEvents,
}

impl std::fmt::Display for ProcessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidBuffers => "invalid process buffer lengths or prepared frame bound",
            Self::InvalidEvents => "invalid parameter events: capacity, index, offset or ordering",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionMode { Block, Tick }

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ParameterEvent {
    pub offset: u32,
    pub parameter: u32,
    pub value: f32,
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn GetLastError() -> u32;
}

struct LoadedModule(*mut c_void);
impl Drop for LoadedModule {
    fn drop(&mut self) { unsafe { FreeLibrary(self.0); } }
}

pub struct Instance {
    _module: LoadedModule,
    tick: Option<Tick>,
    process: Process,
    context: Vec<u32>,
    parameters: Vec<f32>,
    sample_rate: f32,
    state_words: usize,
    initial: Vec<u32>,
    parameter_initial: Vec<u32>,
    has_input: bool,
    max_frames: usize,
    execution_mode: ExecutionMode,
    /// First context word of ring delay storage; equal to the context length when the Plan has no ring.
    ring_start: usize,
    /// Input and output channel counts of a multichannel module (CL10); `None` for a one-channel module.
    channels: Option<(usize, usize)>,
}

fn valid_preparation(sample_rate: f32, max_frames: usize) -> bool {
    sample_rate.is_finite() && (8000.0..=192000.0).contains(&sample_rate)
        && (1..=MAX_FRAMES).contains(&max_frames)
}

impl Instance {
    pub unsafe fn load(path: &Path, plan: &Plan, sample_rate: f32) -> Result<Self> {
        Self::load_prepared(path, plan, sample_rate, MAX_FRAMES)
    }

    pub unsafe fn load_prepared(path: &Path, plan: &Plan, sample_rate: f32, max_frames: usize) -> Result<Self> {
        crate::completion::require_none(plan)?;
        plan.verify()?;
        if !valid_preparation(sample_rate, max_frames) { return Err("invalid sample rate or prepared frame capacity".into()); }
        let expected = module::descriptor(plan)?;
        let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let pointer = LoadLibraryW(wide.as_ptr());
        if pointer.is_null() { return Err(format!("DLL load failed: Windows error {}", GetLastError())); }
        let module = LoadedModule(pointer);
        let symbol = |name: &str| -> Result<*mut c_void> {
            let name = CString::new(name).unwrap();
            let result = GetProcAddress(module.0, name.as_ptr());
            if result.is_null() { Err(format!("DLL is missing {}", name.to_string_lossy())) } else { Ok(result) }
        };
        let query = std::mem::transmute::<*mut c_void, Query>(symbol("mq_query_v1")?);
        let descriptor = query();
        if descriptor.is_null() || (descriptor as usize) % 4 != 0 { return Err("invalid module descriptor pointer".into()); }
        let header = std::slice::from_raw_parts(descriptor, module::HEADER_BYTES);
        if header != &expected[..module::HEADER_BYTES] { return Err("incompatible module ABI, layout, policy or capacity".into()); }
        let actual = std::slice::from_raw_parts(descriptor, expected.len());
        if actual != expected { return Err("module semantic Plan identity mismatch".into()); }
        // CL10: a multichannel module exports one kernel, `mq_process_channels_v1`, with the block's two pointers
        // naming arrays of channel pointers; it has no tick and no one-channel block.
        let channels = plan.channels.as_ref().map(|channels| (channels.inputs as usize, channels.outputs.len()));
        let (tick, process) = if channels.is_some() {
            (None, std::mem::transmute::<*mut c_void, Process>(symbol("mq_process_channels_v1")?))
        } else {
            (Some(std::mem::transmute::<*mut c_void, Tick>(symbol("mq_tick_v1")?)),
                std::mem::transmute::<*mut c_void, Process>(symbol("mq_process_v1")?))
        };
        let mut context = vec![0u32; plan.context_words()];
        context[..plan.state_initial.len()].copy_from_slice(&plan.state_initial);
        Ok(Self {
            _module: module, tick, process, context,
            parameters: plan.parameter_initial.iter().map(|v| f32::from_bits(*v)).collect(),
            sample_rate, state_words: plan.state_initial.len(), initial: plan.state_initial.clone(),
            parameter_initial: plan.parameter_initial.clone(), has_input: plan.has_input,
            max_frames, execution_mode: ExecutionMode::Block, ring_start: plan.ring_start_word(), channels,
        })
    }

    pub fn process(&mut self, input: &[f32], output: &mut [f32]) -> std::result::Result<(), ProcessError> {
        self.process_events(input, output, &[])
    }

    pub fn process_events(&mut self, input: &[f32], output: &mut [f32], events: &[ParameterEvent]) -> std::result::Result<(), ProcessError> {
        self.validate(input.len(), output.len(), events)?;
        let input = if self.has_input { input.as_ptr() } else { std::ptr::null() };
        unsafe { self.process_validated(input, output.as_mut_ptr(), output.len(), events); }
        Ok(())
    }

    pub fn process_in_place(&mut self, samples: &mut [f32], events: &[ParameterEvent]) -> std::result::Result<(), ProcessError> {
        self.validate(samples.len(), samples.len(), events)?;
        unsafe { self.process_validated(samples.as_ptr(), samples.as_mut_ptr(), samples.len(), events); }
        Ok(())
    }

    /// Channel counts of a multichannel module, inputs then outputs; `None` for a one-channel module.
    pub fn channels(&self) -> Option<(usize, usize)> { self.channels }

    /// Process one block of a multichannel module (CL10): one slice per input channel and one per output channel,
    /// in the Program's channel order, all of one length within the prepared capacity.
    pub fn process_channels(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]]) -> std::result::Result<(), ProcessError> {
        self.process_channels_events(inputs, outputs, &[])
    }

    pub fn process_channels_events(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], events: &[ParameterEvent]) -> std::result::Result<(), ProcessError> {
        let Some((input_count, output_count)) = self.channels else { return Err(ProcessError::InvalidBuffers) };
        if inputs.len() != input_count || outputs.len() != output_count { return Err(ProcessError::InvalidBuffers); }
        let frames = outputs[0].len();
        if outputs.iter().any(|channel| channel.len() != frames) || inputs.iter().any(|channel| channel.len() != frames) {
            return Err(ProcessError::InvalidBuffers);
        }
        self.validate_channel_request(frames, events)?;
        let mut input_base = [std::ptr::null::<f32>(); crate::plan::MAX_CHANNELS];
        let mut output_base = [std::ptr::null_mut::<f32>(); crate::plan::MAX_CHANNELS];
        for (slot, channel) in input_base.iter_mut().zip(inputs) { *slot = channel.as_ptr(); }
        for (slot, channel) in output_base.iter_mut().zip(outputs.iter_mut()) { *slot = channel.as_mut_ptr(); }
        unsafe { self.process_channels_validated(&input_base[..input_count], &output_base[..output_count], frames, events); }
        Ok(())
    }

    /// In place: buffer `k` is input channel `k` and output channel `k`, so there must be as many buffers as the
    /// larger of the two counts. The kernel reads every input of a frame before it stores any output of it.
    pub fn process_channels_in_place(&mut self, buffers: &mut [&mut [f32]], events: &[ParameterEvent]) -> std::result::Result<(), ProcessError> {
        let Some((input_count, output_count)) = self.channels else { return Err(ProcessError::InvalidBuffers) };
        if buffers.len() != input_count.max(output_count) { return Err(ProcessError::InvalidBuffers); }
        let frames = buffers[0].len();
        if buffers.iter().any(|channel| channel.len() != frames) { return Err(ProcessError::InvalidBuffers); }
        self.validate_channel_request(frames, events)?;
        let mut base = [std::ptr::null_mut::<f32>(); crate::plan::MAX_CHANNELS];
        for (slot, channel) in base.iter_mut().zip(buffers.iter_mut()) { *slot = channel.as_mut_ptr(); }
        let mut input_base = [std::ptr::null::<f32>(); crate::plan::MAX_CHANNELS];
        for (slot, pointer) in input_base.iter_mut().zip(&base) { *slot = pointer.cast_const(); }
        unsafe { self.process_channels_validated(&input_base[..input_count], &base[..output_count], frames, events); }
        Ok(())
    }

    fn validate_channel_request(&self, frames: usize, events: &[ParameterEvent]) -> std::result::Result<(), ProcessError> {
        if frames > self.max_frames { return Err(ProcessError::InvalidBuffers); }
        if events.len() > MAX_EVENTS { return Err(ProcessError::InvalidEvents); }
        let mut previous = 0;
        for (i, event) in events.iter().enumerate() {
            if event.offset as usize >= frames || event.parameter as usize >= self.parameters.len()
                || (i != 0 && event.offset < previous) { return Err(ProcessError::InvalidEvents); }
            previous = event.offset;
        }
        Ok(())
    }

    unsafe fn process_channels_validated(&mut self, inputs: &[*const f32], outputs: &[*mut f32], frames: usize, events: &[ParameterEvent]) {
        let mut start = 0;
        for event in events {
            let end = event.offset as usize;
            self.channel_segment(inputs, outputs, start, end);
            self.parameters[event.parameter as usize] = event.value;
            start = end;
        }
        self.channel_segment(inputs, outputs, start, frames);
    }

    unsafe fn channel_segment(&mut self, inputs: &[*const f32], outputs: &[*mut f32], start: usize, end: usize) {
        if start == end { return; }
        // The kernel receives two arrays of channel pointers, each advanced to the segment's first frame.
        let mut segment_inputs = [std::ptr::null::<f32>(); crate::plan::MAX_CHANNELS];
        let mut segment_outputs = [std::ptr::null_mut::<f32>(); crate::plan::MAX_CHANNELS];
        for (slot, base) in segment_inputs.iter_mut().zip(inputs) { *slot = base.add(start); }
        for (slot, base) in segment_outputs.iter_mut().zip(outputs) { *slot = base.add(start); }
        let block = BlockV1 { input: segment_inputs.as_ptr().cast(), output: segment_outputs.as_mut_ptr().cast(),
            frames: (end - start) as u32, sample_rate: self.sample_rate };
        (self.process)(self.context.as_mut_ptr(), self.parameters.as_ptr(), &block);
    }

    fn validate(&self, input_len: usize, frames: usize, events: &[ParameterEvent]) -> std::result::Result<(), ProcessError> {
        // A multichannel module has no one-channel entry: use `process_channels`.
        if self.channels.is_some() { return Err(ProcessError::InvalidBuffers); }
        if frames > self.max_frames || (frames != 0 && self.has_input && input_len != frames) {
            return Err(ProcessError::InvalidBuffers);
        }
        if events.len() > MAX_EVENTS { return Err(ProcessError::InvalidEvents); }
        let mut previous = 0;
        for (i, event) in events.iter().enumerate() {
            if event.offset as usize >= frames || event.parameter as usize >= self.parameters.len()
                || (i != 0 && event.offset < previous) { return Err(ProcessError::InvalidEvents); }
            previous = event.offset;
        }
        Ok(())
    }

    unsafe fn process_validated(&mut self, input: *const f32, output: *mut f32, frames: usize, events: &[ParameterEvent]) {
        let mut start = 0;
        for event in events {
            let end = event.offset as usize;
            self.segment(input, output, start, end);
            self.parameters[event.parameter as usize] = event.value;
            start = end;
        }
        self.segment(input, output, start, frames);
    }

    unsafe fn segment(&mut self, input: *const f32, output: *mut f32, start: usize, end: usize) {
        if start == end { return; }
        let context = self.context.as_mut_ptr();
        let parameters = self.parameters.as_ptr();
        match self.execution_mode {
            ExecutionMode::Block => {
                let block = BlockV1 { input: if self.has_input { input.add(start) } else { std::ptr::null() },
                    output: output.add(start), frames: (end - start) as u32, sample_rate: self.sample_rate };
                (self.process)(context, parameters, &block);
            }
            ExecutionMode::Tick => {
                for i in start..end {
                    let x = if self.has_input { *input.add(i) } else { 0.0 };
                    *output.add(i) = (self.tick.expect("a one-channel module has a tick"))(context, parameters, x, self.sample_rate);
                }
            }
        }
    }

    pub fn reprepare(&mut self, sample_rate: f32, max_frames: usize) -> Result<()> {
        if !valid_preparation(sample_rate, max_frames) { return Err("invalid sample rate or prepared frame capacity".into()); }
        self.sample_rate = sample_rate;
        self.max_frames = max_frames;
        self.context.fill(0);
        self.context[..self.state_words].copy_from_slice(&self.initial);
        for (value, bits) in self.parameters.iter_mut().zip(&self.parameter_initial) { *value = f32::from_bits(*bits); }
        Ok(())
    }

    pub fn execution_mode(&self) -> ExecutionMode { self.execution_mode }
    pub fn set_execution_mode(&mut self, mode: ExecutionMode) { self.execution_mode = mode; }
    pub fn max_frames(&self) -> usize { self.max_frames }
    pub fn sample_rate(&self) -> f32 { self.sample_rate }
    pub fn parameters(&self) -> &[f32] { &self.parameters }
    pub fn parameters_mut(&mut self) -> &mut [f32] { &mut self.parameters }
    pub fn state(&self) -> &[u32] { &self.context[..self.state_words] }
    pub fn rings(&self) -> &[u32] { &self.context[self.ring_start..] }
    /// Restore the initial state words and silence every ring delay: the language's reset clears delay history.
    pub fn reset(&mut self) {
        self.context[..self.state_words].copy_from_slice(&self.initial);
        self.context[self.ring_start..].fill(0);
    }
}

/// CL10: an interleaved 32-bit float WAV of planar channels of one length, in the order given.
pub fn write_wav_channels(path: &Path, channels: &[Vec<f32>], sample_rate: u32) -> Result<()> {
    use std::io::Write;
    let count = u16::try_from(channels.len()).ok().filter(|count| (1..=crate::plan::MAX_CHANNELS as u16).contains(count))
        .ok_or("WAV channel count must be 1 to 8")?;
    let frames = channels[0].len();
    if channels.iter().any(|channel| channel.len() != frames) { return Err("WAV channels differ in length".into()); }
    if channels.iter().flatten().any(|x| !x.is_finite()) { return Err("refusing a nonfinite WAV render".into()); }
    let align = 4 * u32::from(count);
    let bytes = u32::try_from(frames).ok().and_then(|frames| frames.checked_mul(align)).filter(|bytes| *bytes <= u32::MAX - 72)
        .ok_or("WAV too large")?;
    // The layout is the language's own writer's (`musicalqlang::host::write_wav_channels`), byte for byte: a plain
    // float format chunk for one or two channels, WAVE_FORMAT_EXTENSIBLE with the IEEE-float subformat and no
    // speaker mask for more, then a `fact` chunk with the frame count, then the data.
    let extensible = count > 2;
    let format_bytes: u32 = if extensible { 40 } else { 16 };
    let mut file = std::io::BufWriter::with_capacity(1 << 16, std::fs::File::create(path).map_err(|e| e.to_string())?);
    let mut header = Vec::new();
    header.extend_from_slice(b"RIFF"); header.extend_from_slice(&(32 + format_bytes + bytes).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt "); header.extend_from_slice(&format_bytes.to_le_bytes());
    header.extend_from_slice(&(if extensible { 0xfffeu16 } else { 3u16 }).to_le_bytes()); header.extend_from_slice(&count.to_le_bytes());
    header.extend_from_slice(&sample_rate.to_le_bytes()); header.extend_from_slice(&(sample_rate * align).to_le_bytes());
    header.extend_from_slice(&(align as u16).to_le_bytes()); header.extend_from_slice(&32u16.to_le_bytes());
    if extensible {
        header.extend_from_slice(&22u16.to_le_bytes()); header.extend_from_slice(&32u16.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        header.extend_from_slice(&[3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
    }
    header.extend_from_slice(b"fact"); header.extend_from_slice(&4u32.to_le_bytes());
    header.extend_from_slice(&(frames as u32).to_le_bytes());
    header.extend_from_slice(b"data"); header.extend_from_slice(&bytes.to_le_bytes());
    file.write_all(&header).map_err(|e| e.to_string())?;
    for frame in 0..frames {
        for channel in channels { file.write_all(&channel[frame].to_le_bytes()).map_err(|e| e.to_string())?; }
    }
    file.flush().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn write_wav(path: &Path, samples: &[f32], sample_rate: u32) -> Result<()> {
    use std::io::Write;
    if samples.iter().any(|x| !x.is_finite()) { return Err("refusing a nonfinite WAV render".into()); }
    let bytes = u32::try_from(samples.len().checked_mul(4).ok_or("WAV size overflow")?).map_err(|_| "WAV too large")?;
    // Buffered: one system call per sample made a 60-second render issue 2.9 million writes.
    let mut file = std::io::BufWriter::with_capacity(1 << 16, std::fs::File::create(path).map_err(|e| e.to_string())?);
    let mut header = Vec::new();
    header.extend_from_slice(b"RIFF"); header.extend_from_slice(&(36 + bytes).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt "); header.extend_from_slice(&16u32.to_le_bytes());
    header.extend_from_slice(&3u16.to_le_bytes()); header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&sample_rate.to_le_bytes()); header.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    header.extend_from_slice(&4u16.to_le_bytes()); header.extend_from_slice(&32u16.to_le_bytes());
    header.extend_from_slice(b"data"); header.extend_from_slice(&bytes.to_le_bytes());
    file.write_all(&header).map_err(|e| e.to_string())?;
    for sample in samples { file.write_all(&sample.to_le_bytes()).map_err(|e| e.to_string())?; }
    file.flush().map_err(|e| e.to_string())?;
    Ok(())
}
