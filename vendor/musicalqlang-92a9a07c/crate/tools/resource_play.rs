use crate::{
    audio_asset::{self, Asset},
    automation_store::Timeline,
    event_cursor::{EventCursor, PlaybackError},
    output, resource_session_commands, score_store, session_store,
};
use musicalqlang::{
    backend::{SampleBankBackend, SampleBankBuild, EVENT_CAPACITY, MAX_FRAMES},
    host::{
        encode_wav_channels,
        resource_session::ResourceSession,
        sample_bank::{SampleBankInstance, SampleBankModule},
    },
    ir::{Program, MAX_CHANNELS},
    rate_profile::NativeRateProfile,
    source_modules::{load_module, FilesystemProvider},
    table_resource::sha256,
};
use std::{collections::BTreeMap, fs, path::Path};

struct Options<'a> {
    frames: usize,
    build_dir: &'a Path,
    input: Option<&'a str>,
    block: Option<usize>,
    processor: Option<&'a str>,
    source_root: Option<&'a Path>,
    hoisted: bool,
    llvm_opt: u8,
    audio_opt: bool,
}

struct Capture<'a> {
    bindings: LaneBindings<'a>,
    rate: u32,
    capacity: u32,
    automation: Option<&'a str>,
}

enum LaneBindings<'a> {
    Ordered(Vec<u32>),
    Named(BTreeMap<&'a str, u32>),
}

impl<'a> LaneBindings<'a> {
    fn parse(channels: Option<&str>, bindings: Option<&'a str>) -> Result<Self, String> {
        let channel = |number| score_store::decimal(number, u32::MAX.into()).map(|value| value as u32);
        match (channels, bindings) {
            (Some(channels), None) => channels
                .split(',')
                .map(channel)
                .collect::<Result<Vec<_>, _>>()
                .map(Self::Ordered),
            (None, Some(bindings)) => {
                let mut named = BTreeMap::new();
                for entry in bindings.split(',') {
                    let (name, number) = entry
                        .split_once('=')
                        .filter(|(name, _)| !name.is_empty())
                        .ok_or("resource-capture lane bindings require NAME=CHANNEL")?;
                    let number = channel(number)
                        .map_err(|error| format!("sample lane '{name}' channel: {error}"))?;
                    if named.insert(name, number).is_some() {
                        return Err(format!("duplicate sample lane binding '{name}'"));
                    }
                }
                Ok(Self::Named(named))
            }
            _ => Err("resource-capture requires exactly one of --channels or --lane-bindings".into()),
        }
    }

    fn resolve(self, program: &Program) -> Result<Vec<u32>, String> {
        let count = lanes(program)?;
        let mut bindings = match self {
            Self::Ordered(channels) if channels.len() == count => return Ok(channels),
            Self::Ordered(_) => {
                return Err("resource-capture channels must match the number of declared sample lanes".into());
            }
            Self::Named(bindings) => bindings,
        };
        if program.sample_lanes.len() != count {
            return Err("resource-capture --lane-bindings requires names for all source lanes".into());
        }
        let mut channels = Vec::with_capacity(count);
        let mut missing = None;
        for name in &program.sample_lanes {
            match bindings.remove(name.as_str()) {
                Some(channel) => channels.push(channel),
                None => {
                    missing.get_or_insert(name);
                }
            }
        }
        if let Some((name, _)) = bindings.first_key_value() {
            return Err(format!("unknown sample lane binding '{name}'"));
        }
        if let Some(name) = missing {
            return Err(format!("missing sample lane binding '{name}'"));
        }
        Ok(channels)
    }
}

fn parse(args: &[String], capture: bool) -> Result<(Options<'_>, Option<Capture<'_>>), String> {
    let name = if capture {
        "resource-capture"
    } else {
        "resource-play"
    };
    let mut flags = BTreeMap::new();
    let mut audio_opt = true;
    let mut args = args.iter().map(String::as_str);
    while let Some(flag) = args.next() {
        if flag == "--no-audio-opt" {
            if !std::mem::replace(&mut audio_opt, false) {
                return Err(format!("duplicate {name} flag '{flag}'"));
            }
            continue;
        }
        let standard = matches!(
            flag,
            "--frames"
                | "--build-dir"
                | "--input"
                | "--block"
                | "--processor"
                | "--source-root"
                | "--lowering"
                | "--llvm-opt"
        );
        let capture_flag = capture
            && matches!(
                flag,
                "--channels" | "--lane-bindings" | "--sample-rate" | "--capacity" | "--automation"
            );
        if !(standard || capture_flag) {
            return Err(format!("unknown {name} flag '{flag}'"));
        }
        let value = args
            .next()
            .ok_or_else(|| format!("{name} {flag} requires a value"))?;
        if flags.insert(flag, value).is_some() {
            return Err(format!("duplicate {name} flag '{flag}'"));
        }
    }
    let get = |flag| flags.get(flag).copied();
    let require = |flag| get(flag).ok_or_else(|| format!("{name} requires {flag}"));
    let frames = score_store::decimal(require("--frames")?, u32::MAX.into())? as usize;
    if !capture && frames == 0 {
        return Err("resource-play needs positive frame count".into());
    }
    let llvm_opt = match get("--llvm-opt").unwrap_or("3") {
        "0" => 0,
        "3" => 3,
        _ => return Err(format!("{name} --llvm-opt supports 0 or 3")),
    };
    let hoisted = match get("--lowering").unwrap_or("hoisted") {
        "hoisted" => true,
        "per-frame" => false,
        _ => return Err(format!("{name} --lowering supports hoisted or per-frame")),
    };
    let block = get("--block")
        .map(|value| positive(value, MAX_FRAMES, "block size"))
        .transpose()?
        .map(|value| value as usize);
    let options = Options {
        frames,
        build_dir: Path::new(require("--build-dir")?),
        input: get("--input"),
        block,
        processor: get("--processor"),
        source_root: get("--source-root").map(Path::new),
        hoisted,
        llvm_opt,
        audio_opt,
    };
    let extra = if capture {
        let rate_profile = NativeRateProfile::NativeV1;
        let rate = positive(
            require("--sample-rate")?,
            rate_profile.maximum_hz(),
            "sample rate",
        )?;
        if rate < rate_profile.minimum_hz() {
            return Err(format!(
                "sample rate must be {}..{}",
                rate_profile.minimum_hz(),
                rate_profile.maximum_hz()
            ));
        }
        let bindings = LaneBindings::parse(get("--channels"), get("--lane-bindings"))?;
        let capacity = get("--capacity")
            .map(|value| positive(value, MAX_FRAMES, "capacity"))
            .transpose()?
            .unwrap_or(MAX_FRAMES);
        Some(Capture {
            bindings,
            rate,
            capacity,
            automation: get("--automation"),
        })
    } else {
        None
    };
    Ok((options, extra))
}

fn positive(text: &str, maximum: u32, label: &str) -> Result<u32, String> {
    let value = score_store::decimal(text, u64::from(maximum))? as u32;
    if value == 0 {
        return Err(format!("{label} must be positive"));
    }
    Ok(value)
}

impl Options<'_> {
    fn output(&self, destination: &Path, extension: &str, inputs: &[&str]) -> Result<(), String> {
        if std::path::absolute(destination).map_err(|error| error.to_string())?
            == std::path::absolute(self.build_dir).map_err(|error| error.to_string())?
        {
            return Err("resource output requires a path distinct from the build directory".into());
        }
        output(destination, extension, inputs)
    }

    fn program(&self, source: &Path) -> Result<Program, String> {
        if !source
            .extension()
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case("aud"))
        {
            return Err("resource workflow requires .aud source".into());
        }
        let root = self.source_root.unwrap_or_else(|| {
            source
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
        });
        let provider = FilesystemProvider::new(root).map_err(|error| error.to_string())?;
        let request = provider
            .entry_request(source)
            .map_err(|error| error.to_string())?;
        let bundle = load_module(&provider, &request).map_err(|error| error.diagnostic())?;
        let mut program = bundle
            .compile(self.processor)
            .map_err(|error| error.diagnostic())?
            .program;
        if self.audio_opt {
            program
                .eliminate_dead()
                .map_err(|error| error.to_string())?;
        }
        Ok(program)
    }

    fn inbound(&self, program: &Program) -> Result<Option<Asset>, String> {
        if self.frames == 0 {
            return if self.input.is_none() {
                Ok(None)
            } else {
                Err("zero-frame capture does not accept an input stream".into())
            };
        }
        match (program.inputs.len(), self.input) {
            (0, None) => Ok(None),
            (0, Some(_)) => Err("zero-input source does not accept an input stream".into()),
            (_, None) => Err("source audio inputs require --input FILE.mqaudio".into()),
            (count, Some(file)) => {
                let (input, _) = audio_asset::read(Path::new(file))?;
                if input.channels as usize != count || input.frames != self.frames as u64 {
                    return Err("input stream frames or channels differ".into());
                }
                Ok(Some(input))
            }
        }
    }

    fn build(&self, source: &Path, program: &Program) -> Result<SampleBankBuild, String> {
        let name = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or("resource source filename requires UTF-8")?;
        SampleBankBackend {
            hoisted: self.hoisted,
        }
        .build_admitted(program, self.build_dir, name, self.llvm_opt)
    }

    fn block(&self, capacity: u32) -> Result<usize, String> {
        let block = self.block.unwrap_or((capacity as usize).min(64));
        if block > capacity as usize {
            return Err("block exceeds checkpoint or requested native capacity".into());
        }
        Ok(block)
    }
}

fn lanes(program: &Program) -> Result<usize, String> {
    program
        .sample_bank
        .map(|shape| shape.query_words()[2] as usize)
        .ok_or("resource workflow source must declare sample lanes".into())
}

fn family(program: &Program) -> &'static str {
    if program.scratch.is_empty() {
        "sample-bank"
    } else {
        "sample-bank+scratch"
    }
}

fn verify_stream_rate(input: Option<&Asset>, rate: u32) -> Result<(), String> {
    if input.is_some_and(|stream| stream.sample_rate != rate) {
        return Err(
            "input stream rate differs from checkpoint engine rate or requested sample rate".into(),
        );
    }
    Ok(())
}

fn process(
    instance: &mut SampleBankInstance<'_>,
    program: &Program,
    frames: usize,
    block: usize,
    input: Option<&Asset>,
    mut cursor: EventCursor,
    mut samples: Option<&mut Vec<f32>>,
) -> Result<(), String> {
    let input_count = program.inputs.len();
    let output_count = program.outputs.len();
    let mut input_lanes = [(); MAX_CHANNELS].map(|_| vec![0.0; block]);
    let mut output_lanes = [(); MAX_CHANNELS].map(|_| vec![0.0; block]);
    for start in (0..frames).step_by(block) {
        let count = block.min(frames - start);
        if let Some(input) = input {
            for (channel, lane) in input_lanes.iter_mut().take(input_count).enumerate() {
                for (frame, sample) in lane[..count].iter_mut().enumerate() {
                    *sample = input.samples[(start + frame) * input_count + channel];
                }
            }
        }
        let inputs = input_lanes.each_ref().map(|lane| &lane[..count]);
        let mut outputs = output_lanes.each_mut().map(|lane| &mut lane[..count]);
        cursor
            .process(count as u32, |events| {
                instance.process_channels(
                    &inputs[..input_count],
                    &mut outputs[..output_count],
                    events,
                )
            })
            .map_err(|error| match error {
                PlaybackError::Native(status) => {
                    format!("resource native callback failed at frame {start} with status {status}")
                }
                other => format!("resource event cursor failed at frame {start}: {other:?}"),
            })?;
        if let Some(samples) = samples.as_deref_mut() {
            for frame in 0..count {
                samples.extend(output_lanes[..output_count].iter().map(|lane| lane[frame]));
            }
        }
    }
    Ok(())
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let [source, session, asset, output_file, rest @ ..] = args else {
        return Err(
            "resource-play needs SOURCE SESSION ASSET NEW.wav --frames N --build-dir NEW_DIR"
                .into(),
        );
    };
    let (options, _) = parse(rest, false)?;
    let destination = Path::new(output_file);
    let mut paths = vec![source.as_str(), session, asset];
    paths.extend(options.input);
    options.output(destination, "wav", &paths)?;

    let record = resource_session_commands::read_session(session)?;
    let envelope = ResourceSession::parse(&record)?;
    let bank = resource_session_commands::prepare_asset(Path::new(asset))?;
    let lease = envelope.bind_bank(&bank)?;
    let source = Path::new(source);
    let program = options.program(source)?;
    if lanes(&program)? != lease.lanes().len() || family(&program) != envelope.family() {
        return Err("resource-play source and session resource shape differ".into());
    }
    let input = options.inbound(&program)?;
    let output_count = program.outputs.len();
    let sample_count = options
        .frames
        .checked_mul(output_count)
        .filter(|count| *count <= (u32::MAX as usize - if output_count > 2 { 72 } else { 48 }) / 4)
        .ok_or("resource-play WAV extent exceeds RIFF")?;
    let build = options.build(source, &program)?;
    let library = build
        .artifacts
        .library
        .as_ref()
        .ok_or("resource-play expected a linked native image")?;
    let image = fs::read(library).map_err(|error| error.to_string())?;
    if sha256(&image) != envelope.library_digest() {
        return Err("resource-play rebuilt image differs from checkpoint library digest".into());
    }
    let module = unsafe { SampleBankModule::load(library, &program, &build.admission) }?;
    let mut instance = module.restore_checkpoint_bytes(envelope.checkpoint_bytes(), lease)?;
    let rate = instance.sample_rate();
    if rate.fract() != 0.0 {
        return Err("resource-play WAV requires an integral checkpoint sample rate".into());
    }
    let rate = rate as u32;
    verify_stream_rate(input.as_ref(), rate)?;
    let block = options.block(instance.max_frames())?;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(sample_count)
        .map_err(|error| format!("cannot allocate resource-play output: {error}"))?;
    let cursor = EventCursor::new(
        &[],
        program.params.len() as u32,
        block as u32,
        EVENT_CAPACITY as usize,
    )?;
    process(
        &mut instance,
        &program,
        options.frames,
        block,
        input.as_ref(),
        cursor,
        Some(&mut samples),
    )?;
    if samples.iter().any(|sample| !sample.is_finite()) {
        return Err("resource-play produced a nonfinite sample".into());
    }
    let wav = encode_wav_channels(&samples, output_count as u16, rate)?;
    session_store::write_bytes_new(destination, "wav", &wav)?;
    println!("{{\"schema\":\"musicalqlang.resource-session-play/1\",\"status\":\"ok\",\"native_image_verified\":true,\"library_sha256\":\"{}\",\"frames\":{},\"sample_rate\":{rate},\"channels\":{output_count},\"block\":{block}}}", envelope.library_digest(), options.frames);
    Ok(())
}

pub(super) fn capture(args: &[String]) -> Result<(), String> {
    let [source, asset, output_file, rest @ ..] = args else {
        return Err("resource-capture needs SOURCE ASSET NEW.audsession with --channels C0,C1 or --lane-bindings NAME=CHANNEL, plus --sample-rate HZ --frames N --build-dir NEW_DIR".into());
    };
    let (options, capture) = parse(rest, true)?;
    let capture = capture.expect("capture flags parsed");
    let destination = Path::new(output_file);
    let mut paths = vec![source.as_str(), asset];
    paths.extend(options.input);
    paths.extend(capture.automation);
    options.output(destination, "audsession", &paths)?;

    let source = Path::new(source);
    let program = options.program(source)?;
    let channels = capture.bindings.resolve(&program)?;
    let block = options.block(capture.capacity)?;
    let bank = resource_session_commands::prepare_asset(Path::new(asset))?;
    let lease = bank
        .bind(&channels)
        .map_err(|error| format!("sample lease: {error:?}"))?;
    let input = options.inbound(&program)?;
    verify_stream_rate(input.as_ref(), capture.rate)?;
    let events = capture
        .automation
        .map(|path| Timeline::load(Path::new(path))?.resolve(&program))
        .transpose()?
        .unwrap_or_default();
    if events.iter().any(|&(frame, _, _)| frame >= options.frames) {
        return Err("resource-capture automation frames must be inside the captured prefix".into());
    }
    let cursor = EventCursor::new(
        &events,
        program.params.len() as u32,
        block as u32,
        EVENT_CAPACITY as usize,
    )?;

    let build = options.build(source, &program)?;
    let library = build
        .artifacts
        .library
        .as_ref()
        .ok_or("resource-capture expected a linked native image")?;
    let module = unsafe { SampleBankModule::load(library, &program, &build.admission) }?;
    let mut instance = module.instance(capture.rate as f32, capture.capacity, lease)?;
    if options.frames > 0 {
        process(
            &mut instance,
            &program,
            options.frames,
            block,
            input.as_ref(),
            cursor,
            None,
        )?;
    }
    let bytes = instance.resource_session_bytes()?;
    let envelope = ResourceSession::parse(&bytes)?;
    let digest = sha256(&bytes);
    session_store::write_bytes_new(destination, "audsession", &bytes)?;
    println!("{{\"schema\":\"musicalqlang.resource-session-capture/1\",\"status\":\"ok\",\"native_image_verified\":true,\"library_sha256\":\"{}\",\"bank_sha256\":\"{}\",\"lease_sha256\":\"{}\",\"session_sha256\":\"{digest}\",\"frames\":{},\"sample_rate\":{},\"capacity\":{},\"block\":{block},\"automation_events\":{}}}", envelope.library_digest(), bank.digest(), instance.binding_digest(), options.frames, capture.rate, capture.capacity, events.len());
    Ok(())
}
