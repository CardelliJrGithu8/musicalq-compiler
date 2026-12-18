mod audio_asset;
#[cfg(all(windows, target_arch = "x86_64"))]
mod audio_device;
#[allow(dead_code)]
mod checkpoint_library;
#[allow(dead_code)]
mod preset_store;

use checkpoint_library::PinnedModule;
use musicalqlang::{
    accounting,
    backend::json_string,
    host::{write_wav_channels, Instance, Module},
    ir::MAX_CHANNELS,
    table_resource::sha256,
};
use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

const SCHEMA: &str = "musicalqlang.audio-render/1";
const SWITCH_SCHEMA: &str = "musicalqlang.audio-render-switch/1";
const DEVICE_SCHEMA: &str = "musicalqlang.audio-render-device/1";
const LIVE_DEVICE_SCHEMA: &str = "musicalqlang.audio-render-device-live/1";
const SWITCH_HELP: &str = "audiorender switch --module TRUSTED.dll --module-sha256 DIGEST --replacement TRUSTED.dll --replacement-sha256 DIGEST --at-frame FRAME --out NEW.wav --sample-rate RATE --frames FRAMES --block BLOCK [--input DECODED.mqaudio] [--param INDEX:U32_BITS ...] [--json]\nProcess an ordinary native-v1 preview and attempt one reset replacement between callbacks. FRAME must be greater than zero and less than FRAMES. A refused candidate leaves the running instance in place. Parameters supplied on the command line configure the initial instance. The replacement uses its own initial state and controls. The command renders to a file.";
const HELP: &str = "audiorender --module TRUSTED.dll --out NEW.wav --sample-rate RATE --frames FRAMES --block BLOCK [--input DECODED.mqaudio] [--param INDEX:U32_BITS ...] [--json]\naudiorender --capabilities [--json]\nRun an explicitly trusted native module without a compiler. Input is the private MQAUDIO1 decoded-asset format, with exact matching rate, channels and frames; omission supplies silence. No rate conversion, channel remix, padding, truncation, clipping, looping, hardware playback or live replacement. Rate 8000..192000; block 1..4096; positive frames through 600 seconds. Parameter words are decimal u32 native setter words. Outputs must be fresh; encoded staging audio and any partial publication remain as evidence.";

struct Options {
    module: PathBuf,
    output: PathBuf,
    input: Option<PathBuf>,
    rate: u32,
    frames: usize,
    block: usize,
    parameters: Vec<(u32, u32)>,
}

struct SwitchRequest {
    initial_sha256: String,
    path: PathBuf,
    sha256: String,
    frame: usize,
}

fn decimal(value: &OsString, name: &str, maximum: u64) -> Result<u64, String> {
    let text = value
        .to_str()
        .ok_or_else(|| format!("{name} requires unsigned decimal text"))?;
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("{name} requires unsigned decimal in 0..{maximum}"));
    }
    text.parse::<u64>()
        .ok()
        .filter(|number| *number <= maximum)
        .ok_or_else(|| format!("{name} requires unsigned decimal in 0..{maximum}"))
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn options(args: &[OsString]) -> Result<Options, String> {
    let mut module = None;
    let mut output = None;
    let mut input = None;
    let mut rate = None;
    let mut frames = None;
    let mut block = None;
    let mut parameters = Vec::new();
    let mut indices = BTreeSet::new();
    let mut flags = BTreeSet::new();
    let mut index = 0;
    while index < args.len() {
        let flag = args[index]
            .to_str()
            .ok_or("option names require valid Unicode")?;
        if !matches!(
            flag,
            "--module" | "--out" | "--input" | "--sample-rate" | "--frames" | "--block" | "--param" | "--json"
        ) {
            return Err(format!("unsupported option '{flag}'"));
        }
        if flag != "--param" && !flags.insert(flag.to_owned()) {
            return Err(format!("duplicate option '{flag}'"));
        }
        if flag == "--json" {
            index += 1;
            continue;
        }
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--module" => module = Some(PathBuf::from(value)),
            "--out" => output = Some(PathBuf::from(value)),
            "--input" => input = Some(PathBuf::from(value)),
            "--sample-rate" => rate = Some(decimal(value, flag, 192000)? as u32),
            "--frames" => frames = Some(decimal(value, flag, 600 * 192000)?),
            "--block" => block = Some(decimal(value, flag, 4096)? as usize),
            "--param" => {
                let text = value.to_str().ok_or("--param requires INDEX:U32_BITS")?;
                let (left, right) = text.split_once(':').ok_or("--param requires INDEX:U32_BITS")?;
                let parameter = decimal(&OsString::from(left), "parameter index", u32::MAX as u64)? as u32;
                let bits = decimal(&OsString::from(right), "parameter bits", u32::MAX as u64)? as u32;
                if !indices.insert(parameter) {
                    return Err(format!("duplicate parameter index {parameter}"));
                }
                parameters.push((parameter, bits));
            }
            _ => unreachable!(),
        }
        index += 2;
    }
    let rate = rate.ok_or("--sample-rate is required")?;
    let frames = frames.ok_or("--frames is required")?;
    let block = block.ok_or("--block is required")?;
    if !(8000..=192000).contains(&rate) || frames == 0 || frames > 600 * u64::from(rate) || block == 0 {
        return Err("rate 8000..192000, block 1..4096 and positive frames through 600 seconds are required".into());
    }
    Ok(Options {
        module: module.ok_or("--module is required")?,
        output: output.ok_or("--out is required")?,
        input,
        rate,
        frames: usize::try_from(frames).map_err(|_| "frame count exceeds the address domain")?,
        block,
        parameters,
    })
}

fn parse_switch(args: &[OsString]) -> Result<(Options, SwitchRequest), String> {
    let mut common = Vec::new();
    let mut initial = None;
    let mut path = None;
    let mut replacement = None;
    let mut frame = None;
    let mut index = 0;
    let digest = |value: &OsString| -> Result<String, String> {
        let value = value.to_str().ok_or("DLL SHA-256 requires lowercase hexadecimal text")?;
        if !is_sha256(value) {
            return Err("DLL SHA-256 requires 64 lowercase hexadecimal characters".into());
        }
        Ok(value.to_owned())
    };
    let mut seen = BTreeSet::new();
    while index < args.len() {
        let flag = &args[index];
        if flag == "--json" {
            common.push(flag.clone());
            index += 1;
            continue;
        }
        let value = args.get(index + 1).ok_or_else(|| format!("missing value for {}", flag.to_string_lossy()))?;
        if let Some(name @ ("--module-sha256" | "--replacement" | "--replacement-sha256" | "--at-frame")) = flag.to_str() {
            if !seen.insert(name) {
                return Err(format!("duplicate option {name}"));
            }
            match name {
                "--module-sha256" => initial = Some(digest(value)?),
                "--replacement-sha256" => replacement = Some(digest(value)?),
                "--replacement" => path = Some(PathBuf::from(value)),
                "--at-frame" => frame = Some(decimal(value, "switch frame", 600 * 192000)? as usize),
                _ => unreachable!(),
            }
        } else {
            common.extend([flag.clone(), value.clone()]);
        }
        index += 2;
    }
    let options = options(&common)?;
    let request = SwitchRequest {
        initial_sha256: initial.ok_or("--module-sha256 is required")?,
        path: path.ok_or("--replacement is required")?,
        sha256: replacement.ok_or("--replacement-sha256 is required")?,
        frame: frame.ok_or("--at-frame is required")?,
    };
    if request.frame == 0 || request.frame >= options.frames {
        return Err("switch frame must be greater than zero and less than the total frames".into());
    }
    if !request.path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("dll")) {
        return Err("replacement requires a .dll filename".into());
    }
    Ok((options, request))
}

fn checked_path(path: &Path, directory: bool) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() || path.to_str().is_none() {
        return Err("paths require nonempty valid Unicode".into());
    }
    let absolute = std::path::absolute(path).map_err(|error| error.to_string())?;
    for part in absolute.components() {
        if matches!(part, Component::ParentDir) {
            return Err(format!("{}: parent traversal is not supported", path.display()));
        }
        if let Component::Normal(name) = part {
            if name.to_str().is_none_or(|text| text.contains(':')) {
                return Err(format!("{}: alternate streams are not supported", path.display()));
            }
        }
        #[cfg(windows)]
        if let Component::Prefix(prefix) = part {
            if !matches!(prefix.kind(), std::path::Prefix::Disk(_)) {
                return Err(format!("{}: a local ordinary drive path is required", path.display()));
            }
        }
    }
    let mut current = PathBuf::new();
    for part in absolute.components() {
        current.push(part.as_os_str());
        let metadata = fs::symlink_metadata(&current)
            .map_err(|error| format!("{}: {error}", current.display()))?;
        #[cfg(windows)]
        let reparse = {
            use std::os::windows::fs::MetadataExt;
            metadata.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let reparse = metadata.file_type().is_symlink();
        if reparse {
            return Err(format!("{}: reparse or symbolic-link paths are not supported", current.display()));
        }
    }
    let metadata = fs::metadata(&absolute).map_err(|error| error.to_string())?;
    if directory && !metadata.is_dir() || !directory && !metadata.is_file() {
        return Err(format!("{}: wrong file kind", path.display()));
    }
    let canonical = fs::canonicalize(&absolute).map_err(|error| error.to_string())?;
    #[cfg(windows)]
    let canonical = PathBuf::from(canonical.to_str().ok_or("canonical path requires valid Unicode")?.strip_prefix(r"\\?\").ok_or("canonical path lacks the expected local drive prefix")?);
    Ok(canonical)
}

fn fresh_output(path: &Path, inputs: &[&Path]) -> Result<PathBuf, String> {
    let name = path.file_name().and_then(|name| name.to_str()).ok_or("output requires a valid Unicode filename")?;
    if name.contains(':') || !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("wav")) {
        return Err("fresh output requires a .wav filename without alternate streams".into());
    }
    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let parent = checked_path(parent, true)?;
    let target = parent.join(name);
    for input in inputs {
        if target == *input || preset_store::same_file_identity(input, &target)? {
            return Err("output aliases an input or native module".into());
        }
    }
    match fs::symlink_metadata(&target) {
        Ok(_) => Err("output already exists; select a fresh .wav path".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(target),
        Err(error) => Err(format!("cannot inspect output: {error}")),
    }
}

fn zeros(count: usize) -> Result<Vec<f32>, String> {
    let mut result = Vec::new();
    result.try_reserve_exact(count).map_err(|error| format!("cannot allocate audio buffer: {error}"))?;
    result.resize(count, 0.0);
    Ok(result)
}

fn read_hash(path: &Path) -> Result<String, String> {
    let path = checked_path(path, false)?;
    fs::read(&path).map(|bytes| sha256(&bytes)).map_err(|error| format!("{}: cannot verify identity: {error}", path.display()))
}

fn encode_fresh(parent: &Path, samples: &[f32], channels: u16, rate: u32) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = checked_path(parent, true)?;
    let stage = loop {
        let candidate = parent.join(format!(".audiorender-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match fs::create_dir(&candidate) {
            Ok(()) => break checked_path(&candidate, true)?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("cannot claim encoded WAV evidence: {error}")),
        }
    };
    let encoded = stage.join("encoded.wav");
    write_wav_channels(&encoded, samples, channels, rate)
        .map_err(|error| format!("{error}; encoded evidence directory retained at {}", stage.display()))?;
    checked_path(&encoded, false)
}

fn publish(encoded: &Path, output: &Path) -> Result<String, String> {
    let encoded = checked_path(encoded, false)?;
    let expected = read_hash(&encoded)?;
    let mut source = File::open(&encoded).map_err(|error| error.to_string())?;
    let mut destination = OpenOptions::new().write(true).create_new(true).open(output)
        .map_err(|error| format!("{}: cannot exclusively publish WAV: {error}; encoded evidence: {}", output.display(), encoded.display()))?;
    let copied = std::io::copy(&mut source, &mut destination)
        .and_then(|bytes| destination.sync_all().map(|()| bytes))
        .map_err(|error| format!("{error}; partial output and encoded evidence retained at {} and {}", output.display(), encoded.display()))?;
    drop(destination);
    if copied != fs::metadata(&encoded).map_err(|error| error.to_string())?.len() || read_hash(output)? != expected || read_hash(&encoded)? != expected {
        return Err("WAV publication identity differs; partial output and encoded evidence retained".into());
    }
    Ok(expected)
}

struct Timeline {
    block: usize,
    position: usize,
    calls: usize,
    last_block: usize,
    decoded: Vec<Vec<f32>>,
    silence: Vec<f32>,
    channels: Vec<Vec<f32>>,
}

impl Timeline {
    fn new(options: &Options, shape: (usize, usize), samples: Option<&[f32]>) -> Result<Self, String> {
        let (input_count, output_count) = shape;
        let mut decoded = Vec::new();
        if let Some(samples) = samples {
            for channel in 0..input_count {
                let mut data = zeros(options.frames)?;
                for (frame, sample) in data.iter_mut().enumerate() {
                    *sample = samples[frame * input_count + channel];
                }
                decoded.push(data);
            }
        }
        let silence = zeros(options.block)?;
        let mut channels = Vec::new();
        for _ in 0..output_count {
            channels.push(zeros(options.frames)?);
        }
        Ok(Self { block: options.block, position: 0, calls: 0, last_block: 0, decoded, silence, channels })
    }

    fn process_until(&mut self, instance: &mut Instance<'_>, limit: usize) -> Result<(), String> {
        let (input_count, output_count) = instance.channels();
        let mut status = 0;
        accounting::begin();
        while self.position < limit {
            let start = self.position;
            let end = (start + self.block - start % self.block).min(limit);
            let frames = end - start;
            let mut inputs: [&[f32]; MAX_CHANNELS] = [&self.silence[..frames]; MAX_CHANNELS];
            for (view, samples) in inputs.iter_mut().zip(&self.decoded) {
                *view = &samples[start..end];
            }
            let mut outputs: [&mut [f32]; MAX_CHANNELS] = Default::default();
            for (view, samples) in outputs.iter_mut().zip(&mut self.channels) {
                *view = &mut samples[start..end];
            }
            status = instance.process_channels(&inputs[..input_count], &mut outputs[..output_count]);
            self.calls += 1;
            self.last_block = frames;
            if status != 0 {
                break;
            }
            self.position = end;
        }
        let (allocations, frees) = accounting::end();
        if status != 0 {
            return Err(format!("native processing status {status}; allocations={allocations}, frees={frees}"));
        }
        if allocations != 0 || frees != 0 {
            return Err(format!("native processing allocated or freed Rust memory: allocations={allocations}, frees={frees}"));
        }
        Ok(())
    }
}

fn set_initial_parameters(instance: &mut Instance<'_>, parameters: &[(u32, u32)]) -> Result<(), String> {
    for &(index, bits) in parameters {
        let status = instance.set_param(index, f32::from_bits(bits));
        if status != 0 {
            return Err(format!("native parameter {index} rejected word {bits}: status {status}"));
        }
    }
    Ok(())
}

fn validate_parameter_indices(parameters: &[(u32, u32)], parameter_count: u32) -> Result<(), String> {
    for (index, _) in parameters {
        if *index >= parameter_count {
            return Err(format!("parameter index {index} is outside native parameter count {parameter_count}"));
        }
    }
    Ok(())
}

enum SwitchOutcome {
    Activated { path: PathBuf, owner: PinnedModule },
    Rejected { stage: &'static str, reason: String },
}

fn admit_candidate(request: &SwitchRequest, options: &Options, shape: (usize, usize)) -> Result<(PathBuf, PinnedModule), String> {
    let path = checked_path(&request.path, false)?;
    for original in std::iter::once(options.module.as_path()).chain(options.input.as_deref()) {
        if path == original || preset_store::same_file_identity(original, &path)? {
            return Err("replacement aliases the initial image or decoded input".into());
        }
    }
    let owner = unsafe { PinnedModule::load_exact(&path, &request.sha256)? };
    let requirements = owner.module().requirements();
    if (requirements.input_count as usize, requirements.output_count as usize) != shape {
        return Err("replacement input/output counts differ from the active instance".into());
    }
    Ok((path, owner))
}

fn render(mut options: Options, switch: Option<SwitchRequest>) -> Result<String, String> {
    options.module = checked_path(&options.module, false)?;
    options.input = options.input.as_ref().map(|path| checked_path(path, false)).transpose()?;
    if options.input.as_ref().is_some_and(|path| path == &options.module)
        || options.input.as_ref().map(|path| preset_store::same_file_identity(path, &options.module)).transpose()?.unwrap_or(false)
    {
        return Err("decoded input aliases the native module".into());
    }
    let mut inputs = vec![options.module.as_path()];
    if let Some(input) = &options.input {
        inputs.push(input);
    }
    options.output = fresh_output(&options.output, &inputs)?;
    let asset = options.input.as_ref().map(|path| audio_asset::read(path)).transpose()?;
    if let Some((asset, _)) = &asset {
        if asset.sample_rate != options.rate || asset.frames != options.frames as u64 {
            return Err("decoded input rate/frame count differs from the explicit render request".into());
        }
    }
    let module_hash = read_hash(&options.module)?;
    let pinned = switch.as_ref().map(|request| unsafe {
        PinnedModule::load_exact(&options.module, &request.initial_sha256)
    }).transpose()?;
    let ordinary = if pinned.is_none() { Some(unsafe { Module::load(&options.module)? }) } else { None };
    let module = pinned.as_ref().map(PinnedModule::module).or(ordinary.as_ref()).unwrap();
    let requirements = module.requirements();
    if let Some((asset, _)) = &asset {
        if asset.channels != requirements.input_count || requirements.input_count == 0 {
            return Err(format!("decoded input has {} channels but native module requires {}", asset.channels, requirements.input_count));
        }
    }
    validate_parameter_indices(&options.parameters, requirements.parameter_count)?;
    if read_hash(&options.module)? != module_hash {
        return Err("native module changed while loading".into());
    }
    let mut instance = module.instance(options.rate as f32, options.block as u32)?;
    set_initial_parameters(&mut instance, &options.parameters)?;
    let (input_count, output_count) = instance.channels();
    let mut timeline = Timeline::new(&options, (input_count, output_count), asset.as_ref().map(|(asset, _)| asset.samples.as_slice()))?;
    let prefix = switch.as_ref().map_or(options.frames, |request| request.frame);
    timeline.process_until(&mut instance, prefix)?;
    let replacement = if let Some(request) = &switch {
        let candidate = admit_candidate(request, &options, (input_count, output_count));
        let outcome = match candidate {
            Ok((path, owner)) => {
                let preparation_error = match owner.module().instance(options.rate as f32, options.block as u32) {
                    Ok(mut successor) => {
                        drop(instance);
                        timeline.process_until(&mut successor, options.frames)?;
                        None
                    }
                    Err(reason) => {
                        timeline.process_until(&mut instance, options.frames)?;
                        Some(reason)
                    }
                };
                match preparation_error {
                    Some(reason) => SwitchOutcome::Rejected { stage: "prepare", reason },
                    None => SwitchOutcome::Activated { path, owner },
                }
            }
            Err(reason) => {
                timeline.process_until(&mut instance, options.frames)?;
                SwitchOutcome::Rejected { stage: "admit", reason }
            }
        };
        Some(outcome)
    } else {
        None
    };
    if let Some(SwitchOutcome::Activated { path, .. }) = &replacement {
        inputs.push(path);
    }
    let Timeline { channels, calls, last_block, .. } = timeline;
    if channels.iter().flatten().any(|value| !value.is_finite()) {
        return Err("native render produced nonfinite samples; no WAV published".into());
    }
    if read_hash(&options.module)? != module_hash {
        return Err("native module changed during rendering; no WAV published".into());
    }
    if let (Some(path), Some((_, expected))) = (&options.input, &asset) {
        if read_hash(path)? != *expected {
            return Err("decoded input changed during rendering; no WAV published".into());
        }
    }
    let sample_count = options.frames.checked_mul(output_count).ok_or("interleaved output sample count overflow")?;
    let mut interleaved = Vec::new();
    interleaved.try_reserve_exact(sample_count).map_err(|error| format!("cannot allocate interleaved output: {error}"))?;
    for frame in 0..options.frames {
        for channel in &channels {
            interleaved.push(channel[frame]);
        }
    }
    let encoded = encode_fresh(options.output.parent().unwrap(), &interleaved, output_count as u16, options.rate)?;
    fresh_output(&options.output, &inputs)?;
    if read_hash(&options.module)? != module_hash {
        return Err("native module changed before publication; encoded evidence retained".into());
    }
    if let (Some(path), Some((_, expected))) = (&options.input, &asset) {
        if read_hash(path)? != *expected {
            return Err("decoded input changed before publication; encoded evidence retained".into());
        }
    }
    let wav_hash = publish(&encoded, &options.output)?;
    if read_hash(&options.module)? != module_hash {
        return Err("native module changed after publication; output and encoded evidence retained".into());
    }
    if let (Some(path), Some((_, expected))) = (&options.input, &asset) {
        if read_hash(path)? != *expected {
            return Err("decoded input changed after publication; output and encoded evidence retained".into());
        }
    }
    let input = match (&options.input, &asset) {
        (Some(path), Some((asset, hash))) => format!("{{\"path\":{},\"sha256\":{},\"channels\":{},\"sample_rate\":{},\"frames\":{}}}", json_string(&path.to_string_lossy()), json_string(hash), asset.channels, asset.sample_rate, asset.frames),
        _ => "null".into(),
    };
    let parameters = options.parameters.iter().map(|(index, bits)| format!("{{\"index\":{index},\"f32_bits\":{bits}}}")).collect::<Vec<_>>().join(",");
    let (schema, operation) = if switch.is_some() { (SWITCH_SCHEMA, "switch") } else { (SCHEMA, "render") };
    let detail = match (switch, replacement) {
        (Some(request), Some(replacement)) => {
            let requested = json_string(&request.sha256);
            let frame = request.frame;
            match replacement {
                SwitchOutcome::Activated { path, owner } => format!(",\"replacement\":{{\"status\":\"activated\",\"frame\":{frame},\"path\":{},\"requested_sha256\":{requested},\"loaded_sha256\":{},\"state_policy\":\"reset\"}}", json_string(&path.to_string_lossy()), json_string(owner.sha256())),
                SwitchOutcome::Rejected { stage, reason } => format!(",\"replacement\":{{\"status\":\"rejected\",\"frame\":{frame},\"path\":{},\"requested_sha256\":{requested},\"stage\":\"{stage}\",\"reason\":{},\"state_policy\":\"continue\"}}", json_string(&request.path.to_string_lossy()), json_string(&reason)),
            }
        }
        _ => String::new(),
    };
    Ok(format!("{{\"schema\":\"{schema}\",\"status\":\"ok\",\"operation\":\"{operation}\",\"module\":{},\"module_sha256\":{},\"input\":{input},\"output\":{},\"wav_sha256\":{},\"input_channels\":{input_count},\"output_channels\":{output_count},\"sample_rate\":{},\"frames\":{},\"block\":{},\"process_calls\":{calls},\"last_block_frames\":{last_block},\"parameters\":[{parameters}],\"processing_allocations\":0,\"processing_frees\":0,\"compiler_invoked\":false,\"encoded_wav\":{}{detail}}}", json_string(&options.module.to_string_lossy()), json_string(&module_hash), json_string(&options.output.to_string_lossy()), json_string(&wav_hash), options.rate, options.frames, options.block, json_string(&encoded.to_string_lossy())))
}

fn execute(args: &[OsString]) -> Result<String, String> {
    if let Some((command, remaining)) = args.split_first() {
        if command == "device-live" {
            #[cfg(all(windows, target_arch = "x86_64"))]
            return audio_device::execute_live(remaining);
            #[cfg(not(all(windows, target_arch = "x86_64")))]
            return Err("the live device preview requires Windows x64".into());
        }
        if command == "device" {
            #[cfg(all(windows, target_arch = "x86_64"))]
            return audio_device::execute(remaining);
            #[cfg(not(all(windows, target_arch = "x86_64")))]
            return Err("the device preview requires Windows x64".into());
        }
        if command == "switch" {
            if remaining == ["--help"] {
                return Ok(SWITCH_HELP.into());
            }
            if remaining == ["--capabilities"] || remaining == ["--capabilities", "--json"] {
                let supported = cfg!(all(target_os = "windows", target_arch = "x86_64"));
                return Ok(format!(concat!(
                    "{{\"schema\":\"musicalqlang.audio-render-switch-capabilities/1\",\"status\":\"ok\",\"operation\":\"capabilities\",",
                    "\"result_schema\":\"musicalqlang.audio-render-switch/1\",\"native_host_supported\":{},\"rate_profile\":\"native-v1\",",
                    "\"exact_dll_digests_required\":true,\"matching_channel_counts_required\":true,\"minimum_switch_frame\":1,",
                    "\"maximum_replacements_per_run\":1,\"on_activation\":\"reset\",\"on_candidate_refusal\":\"continue\",\"output\":\"wave-file\"}}"
                ), supported));
            }
            let (options, request) = parse_switch(remaining)?;
            return render(options, Some(request));
        }
    }
    if args == ["--help"] {
        return Ok(HELP.into());
    }
    if args == ["--capabilities"] || args == ["--capabilities", "--json"] {
        return Ok(format!("{{\"schema\":\"musicalqlang.audio-render-capabilities/1\",\"status\":\"ok\",\"operation\":\"capabilities\",\"native_host_supported\":{},\"input_format\":\"MQAUDIO1\",\"input_format_version\":1,\"minimum_sample_rate\":8000,\"maximum_sample_rate\":192000,\"maximum_channels\":8,\"maximum_seconds\":600,\"maximum_block\":4096,\"static_raw_parameters\":true,\"silence_input\":true,\"exact_input_shape_required\":true,\"resampling\":false,\"channel_remixing\":false,\"compiler_invoked\":false,\"physical_device_verified\":false,\"daw_verified\":false}}", cfg!(all(target_os = "windows", target_arch = "x86_64"))));
    }
    render(options(args)?, None)
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (text, code) = match execute(&args) {
        Ok(text) => (text, 0),
        Err(error) => {
            let (schema, operation) = match args.first().and_then(|arg| arg.to_str()) {
                Some("switch") => (SWITCH_SCHEMA, "switch"),
                Some("device") => (DEVICE_SCHEMA, "device"),
                Some("device-live") => (LIVE_DEVICE_SCHEMA, "device-live"),
                _ => (SCHEMA, "render"),
            };
            (format!("{{\"schema\":\"{schema}\",\"status\":\"error\",\"operation\":\"{operation}\",\"diagnostics\":[{}]}}", json_string(&error)), 1)
        }
    };
    let result = std::io::stdout().lock().write_all(format!("{text}\n").as_bytes());
    if let Err(error) = result {
        eprintln!("cannot publish audiorender result: {error}");
        std::process::exit(1);
    }
    std::process::exit(code);
}
