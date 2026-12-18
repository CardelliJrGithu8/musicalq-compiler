use super::{block, open, required, Input as PinnedInput};
use crate::{
    accounting, command_options, fail, fresh, integer,
    interpolation_bridge_store::is_digest,
    interpolation_checkpoint_store::Expected,
    interpolation_session_store::{self, Recipe},
    live_interpolation::{self, Update, PACKET_BUDGET, PLANE_CAPACITY},
    preset_store::parameter_ids,
    quote, sha256,
    wasapi::{Device, StreamProgress},
    winmm_midi_input::{self, Input, Packet},
    Failure, SCHEMA,
};
use musicalqlang::host::encode_wav_channels;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const HELP: &str = "live-interpolation-play midi devices [--json]\nlive-interpolation-play midi DLL RECIPE MAP NEW.wav --native-dir DIRECTORY --recipe-sha256 HASH --target-sha256 HASH (--device ID | --replay PACKETS) [--bridge-capsule FILE --bridge-sha256 HASH] [--callback-block B] [--queue-capacity N] [--json]\nRoute explicit MIDI 1 controllers and notes to stable parameter IDs. Play the finite startup recipe on the Windows shared stereo endpoint. The WAV records confirmed submissions.";
const MAX_MAP_BYTES: usize = 128 * 1024;
const MAX_REPLAY_BYTES: usize = 1024 * 1024;
type RouteKey = (u8, u8);

#[cfg(test)]
#[path = "live_interpolation_midi_tests.rs"]
mod tests;

struct Routes {
    controls: BTreeMap<RouteKey, u32>,
    notes: BTreeMap<RouteKey, u32>,
}

fn dec(value: &str, limit: u32) -> Result<u32, String> {
    crate::automation_store::decimal(value, limit)
}

impl Routes {
    fn parse(text: &str, parameters: &BTreeMap<u32, u32>) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some("musicalq-midi-map 1") {
            return Err("expected musicalq-midi-map 1".into());
        }
        let mut routes = Self {
            controls: BTreeMap::new(),
            notes: BTreeMap::new(),
        };
        let mut ids = BTreeSet::new();
        for (index, line) in lines.enumerate() {
            let fields: Vec<_> = line.split_ascii_whitespace().collect();
            let [kind, channel, key, id] = fields.as_slice() else {
                return Err(format!(
                    "MIDI map line {} requires kind, channel, address and parameter ID",
                    index + 2
                ));
            };
            let options = match *kind {
                "cc" => (&mut routes.controls, 119),
                "note" => (&mut routes.notes, 127),
                _ => return Err(format!("unknown MIDI map kind {kind}")),
            };
            let channel = dec(channel, 16)?
                .checked_sub(1)
                .ok_or("MIDI channels are 1 through 16")? as u8;
            let address = dec(key, options.1)? as u8;
            let id = dec(id, u32::MAX)?;
            if !parameters.contains_key(&id) {
                return Err(format!(
                    "MIDI route refers to unknown stable parameter ID {id}"
                ));
            }
            if options.0.insert((channel, address), id).is_some() || !ids.insert(id) {
                return Err("MIDI route key and destination ID must each be unique".into());
            }
        }
        if ids.is_empty() {
            return Err("MIDI map has no routes".into());
        }
        Ok(routes)
    }

    fn route(&self, word: u32, frame: u64, updates: &mut Vec<Update>) -> Result<(), String> {
        let [status, address, value, _] = word.to_le_bytes();
        let channel = status & 0xf;
        let kind = status >> 4;
        if (kind < 8) || (matches!(kind, 8 | 9 | 11) && (address > 127 || value > 127)) {
            return Err("malformed complete MIDI short record".into());
        }
        let mut append = |id, value: u8| {
            if updates.len() == updates.capacity() {
                return Err("MIDI callback window exceeds its prepared target capacity");
            }
            updates.push(Update {
                frame,
                id,
                target: Some((f32::from(value) / 127.0).to_bits()),
                duration: None,
            });
            Ok(())
        };
        if kind == 11 && matches!(address, 120 | 123) {
            for (_, &id) in self.notes.range((channel, 0)..=(channel, 127)) {
                append(id, 0)?;
            }
        } else {
            let route = match kind {
                8 | 9 => self.notes.get(&(channel, address)),
                11 => self.controls.get(&(channel, address)),
                _ => None,
            };
            if let Some(&id) = route {
                append(id, if kind == 8 { 0 } else { value })?;
            }
        }
        Ok(())
    }
}

fn packets(text: &str) -> Result<Vec<Packet>, String> {
    let mut lines = text.lines();
    if lines.next() != Some("musicalq-midi-packets 1") {
        return Err("expected musicalq-midi-packets 1".into());
    }
    let mut last = 0;
    lines.map(|line| {
        let (milliseconds, word) = line.split_once(' ').ok_or("MIDI replay record requires a timestamp and packed word")?;
        let milliseconds = dec(milliseconds, u32::MAX)?;
        if milliseconds < last || word.len() != 8 || !word.starts_with("00")
            || !word.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err("MIDI replay requires monotone timestamps and eight lowercase hex digits with leading 00".into());
        }
        last = milliseconds;
        let word = u32::from_str_radix(word, 16).map_err(|err| err.to_string())?;
        Ok(Packet { milliseconds, word })
    }).collect()
}

fn due_frame(origin: u64, rate: u32, milliseconds: u32) -> u64 {
    origin + (u64::from(rate) * u64::from(milliseconds)).div_ceil(1000)
}

struct Source {
    port: Option<Input>,
    replay: std::vec::IntoIter<Packet>,
    pending: Option<Packet>,
    last: u32,
    startup: Option<String>,
    seen: usize,
    ignored: usize,
}

impl Source {
    fn next(
        &mut self,
        origin: u64,
        rate: u32,
        end: u64,
        routes: &Routes,
        scratch: &mut Vec<Update>,
    ) -> Result<(), String> {
        if let Some(error) = self.startup.take() {
            return Err(error);
        }
        if let Some(port) = &self.port {
            port.health()?;
        }
        scratch.clear();
        for index in 0..=PACKET_BUDGET {
            let Some(packet) = self.pending.take().or_else(|| match &self.port {
                Some(port) => port.packet(),
                None => self.replay.next(),
            }) else {
                break;
            };
            if packet.milliseconds < self.last {
                return Err("MIDI driver timestamp moved backward".into());
            }
            self.last = packet.milliseconds;
            let frame = due_frame(origin, rate, packet.milliseconds);
            if frame >= end {
                self.pending = Some(packet);
                break;
            }
            if index == PACKET_BUDGET {
                return Err("too many MIDI messages became due in one native callback".into());
            }
            let before = scratch.len();
            routes.route(packet.word, frame, scratch)?;
            self.seen += 1;
            self.ignored += usize::from(before == scratch.len());
        }
        Ok(())
    }

    fn finish(self) -> Result<u64, String> {
        if let Some(error) = self.startup {
            return Err(error);
        }
        let pending = u64::from(self.pending.is_some()) + self.replay.len() as u64;
        self.port
            .map_or(Ok(pending), |port| port.finish().map(|more| pending + more))
    }
}

fn read_text(path: &str, limit: usize) -> Result<String, Failure> {
    let bytes = interpolation_session_store::read_regular(Path::new(path), limit)
        .map_err(|error| fail("input", error.to_string()))?;
    String::from_utf8(bytes).map_err(|error| fail("input", error.to_string()))
}

pub(crate) fn run(args: &[String], json: bool) -> Result<String, Failure> {
    if args == ["--help"] {
        return Ok(HELP.into());
    }
    if args == ["devices"] || args == ["devices", "--json"] {
        let devices = winmm_midi_input::devices().map_err(|error| fail("midi", error))?;
        if !json {
            return Ok(if devices.is_empty() {
                "No WinMM MIDI input devices found.".into()
            } else {
                devices
                    .iter()
                    .map(|(id, name)| format!("{id} {name}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        }
        let rows: Vec<_> = devices
            .iter()
            .map(|(id, name)| format!("{{\"id\":{id},\"name\":{}}}", quote(name)))
            .collect();
        return Ok(format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"midi-devices\",\"ok\":true,\"devices\":[{}]}}", rows.join(",")));
    }
    if args.len() < 4 || args[..4].iter().any(|arg| arg.starts_with("--")) {
        return Err(fail(
            "argument",
            "MIDI requires DLL, startup recipe, route map and fresh WAV",
        ));
    }
    let options = command_options(
        args,
        4,
        &[
            "--native-dir",
            "--recipe-sha256",
            "--target-sha256",
            "--device",
            "--replay",
            "--bridge-capsule",
            "--bridge-sha256",
            "--callback-block",
            "--queue-capacity",
        ],
    )?;
    let device_id = options
        .get("--device")
        .map(|value| integer(value, u32::MAX))
        .transpose()?;
    let replay_path = options.get("--replay");
    if device_id.is_some() == replay_path.is_some() {
        return Err(fail("argument", "select exactly one MIDI input source"));
    }
    let recipe_pin = required(&options, "--recipe-sha256")?;
    let target_pin = required(&options, "--target-sha256")?;
    let capsule_pin = options.get("--bridge-sha256").copied();
    let capsule = options.get("--bridge-capsule").copied();
    if capsule.is_some() != capsule_pin.is_some()
        || [Some(recipe_pin), Some(target_pin), capsule_pin]
            .into_iter()
            .flatten()
            .any(|pin| !is_digest(pin))
    {
        return Err(fail(
            "argument",
            "MIDI requires exact recipe and DLL pins and paired capsule file and pin",
        ));
    }
    let capacity = options
        .get("--queue-capacity")
        .map_or(Ok(8192), |value| integer(value, 32768))? as usize;
    let output = Path::new(&args[3]);
    let directory = Path::new(required(&options, "--native-dir")?);
    if capacity == 0
        || output.extension().and_then(|extension| extension.to_str()) != Some("wav")
        || fresh(output)? == fresh(directory)?
    {
        return Err(fail(
            "input",
            "MIDI requires positive queue capacity, a fresh .wav and a distinct native namespace",
        ));
    }
    let map_text = read_text(&args[2], MAX_MAP_BYTES)?;
    let replay_text = replay_path
        .map(|path| read_text(path, MAX_REPLAY_BYTES))
        .transpose()?;
    let replay = replay_text
        .as_deref()
        .map(packets)
        .transpose()
        .map_err(|error| fail("midi", error))?
        .unwrap_or_default();
    let midi_port = device_id
        .map(Input::open)
        .transpose()
        .map_err(|error| fail("midi", error))?;
    let device = Device::open().map_err(|error| fail("setup", error))?;
    fs::create_dir(directory).map_err(|error| fail("setup", error.to_string()))?;
    let opened = open(
        PinnedInput {
            dll: &args[0],
            recipe: &args[1],
            capsule,
            pins: Expected {
                recipe: recipe_pin,
                target: target_pin,
                bridge: capsule_pin,
            },
        },
        directory,
    )?;
    let recipe = Recipe::parse(&opened.recipe).map_err(|error| fail("setup", error.to_string()))?;
    let config = recipe.config();
    let origin = u64::from(device.capacity);
    let inputs = recipe.program().inputs.len();
    if config.rate != device.rate
        || origin >= u64::from(config.total)
        || inputs > 1
        || recipe.program().outputs.len() != 2
        || !recipe.targets().records().is_empty()
        || recipe
            .durations()
            .is_some_and(|timeline| !timeline.records().is_empty())
        || (recipe.policies().is_empty() != capsule_pin.is_none())
    {
        return Err(fail("binding", "MIDI requires a stereo recipe at the endpoint rate with empty saved automation, a playing suffix and the selected capsule"));
    }
    let routes = Routes::parse(
        &map_text,
        &parameter_ids(recipe.program()).map_err(|error| fail("binding", error))?,
    )
    .map_err(|error| fail("midi", error))?;
    if replay.last().is_some_and(|packet| {
        due_frame(origin, device.rate, packet.milliseconds) >= u64::from(config.total)
    }) {
        return Err(fail(
            "midi",
            "replay packet is at or past the end of the recipe",
        ));
    }
    let (mut producer, mut live) = live_interpolation::prepare(
        opened.target.module(),
        recipe.program(),
        opened.bridge.as_ref().map(|(bridge, pin)| (bridge, pin)),
        recipe.policies(),
        config.stream(),
        recipe.preset(),
        capacity,
    )
    .map_err(|error| fail("setup", error))?;
    let block = block(&options, "--callback-block", config.block)?;
    let mut samples = Vec::new();
    let words = config.total as usize * 2;
    samples
        .try_reserve_exact(words)
        .map_err(|error| fail("setup", error.to_string()))?;
    samples.resize(words, 0.0);
    let (mut left, mut right, input) = (vec![0.0; block], vec![0.0; block], vec![0.0; block]);
    let mut scratch = Vec::with_capacity(capacity.min(PLANE_CAPACITY));
    let source = RefCell::new(Source {
        port: midi_port,
        replay: replay.into_iter(),
        pending: None,
        last: 0,
        startup: None,
        seen: 0,
        ignored: 0,
    });
    let confirmed = Cell::new(0);
    let mut late = 0u64;
    let mut applied = 0u64;
    let mut callbacks = 0usize;
    let report = device.play(
        &mut samples,
        |progress| match progress {
            StreamProgress::Started(frame) => {
                confirmed.set(frame);
                let mut source = source.borrow_mut();
                source.startup = source.port.as_ref().and_then(|port| port.start().err());
            }
            StreamProgress::Submitted(frame) => confirmed.set(frame),
        },
        |first, _, packet| {
            if first as u64 != live.clock().device_frame {
                return Err("MIDI live and WASAPI submission clocks differ".into());
            }
            for chunk in packet.chunks_mut(2 * block) {
                let clock = live.clock();
                let count = chunk.len() / 2;
                if clock.device_frame >= origin {
                    source.borrow_mut().next(
                        origin,
                        device.rate,
                        clock.device_frame + count as u64,
                        &routes,
                        &mut scratch,
                    )?;
                    if !scratch.is_empty() {
                        producer
                            .publish(clock.generation, &scratch)
                            .map_err(|error| format!("MIDI queue refused {error:?}"))?;
                    }
                }
                let view = [&input[..count]];
                accounting::begin();
                let result = live.process_at(
                    clock.device_frame,
                    &view[..inputs],
                    &mut [&mut left[..count], &mut right[..count]],
                );
                let traffic = accounting::end();
                let stats =
                    result.map_err(|error| format!("MIDI native callback refused {error:?}"))?;
                if traffic != (0, 0) || stats.deferred || stats.retired as usize != scratch.len() {
                    return Err("MIDI callback allocation or delivery count differs".into());
                }
                for ((pair, &left), &right) in chunk
                    .chunks_exact_mut(2)
                    .zip(&left[..count])
                    .zip(&right[..count])
                {
                    if !left.is_finite() || !right.is_finite() {
                        return Err("MIDI callback produced nonfinite output".into());
                    }
                    pair.copy_from_slice(&[left, right]);
                }
                late += u64::from(stats.late_packets);
                applied += u64::from(stats.retired);
                callbacks += 1;
            }
            Ok(())
        },
    );
    let clock_error = |stage, error| {
        let mut result = fail(stage, error);
        result.device = confirmed.get() as u64;
        result.transport = result.device;
        result.poison = live.is_poisoned();
        result
    };
    let report = report.map_err(|error| clock_error("midi", error))?;
    let source = source.into_inner();
    let (seen, ignored) = (source.seen, source.ignored);
    let pending = source
        .finish()
        .map_err(|error| clock_error("midi", error))?;
    if (replay_text.is_some() && (pending != 0 || late != 0))
        || report.submitted_frames != config.total as usize
        || live.clock().device_frame != u64::from(config.total)
    {
        return Err(clock_error(
            "midi",
            "MIDI delivery or terminal device clock differs".into(),
        ));
    }
    let wav = encode_wav_channels(&samples, 2, device.rate)
        .map_err(|error| clock_error("publication", error))?;
    interpolation_session_store::write_new(output, "wav", &wav).map_err(|error| {
        let mut result = clock_error("publication", error.message);
        result.created = error.created;
        result.partial = error.created;
        result
    })?;
    if !json {
        return Ok(format!(
            "MIDI applied {applied} updates and drained {} stereo frames to {}",
            report.submitted_frames,
            output.display()
        ));
    }
    let source_name = if device_id.is_some() {
        "winmm"
    } else {
        "replay"
    };
    let device_id = crate::frame_field(device_id.map(|id| id as usize));
    let capsule_hash = capsule_pin.map_or_else(|| "null".into(), quote);
    let replay_hash = replay_text
        .as_deref()
        .map_or_else(|| "null".into(), |text| quote(&sha256(text.as_bytes())));
    Ok(format!(
        "{{\"schema\":\"{SCHEMA}\",\"operation\":\"midi\",\"ok\":true,\"input\":\"{source_name}\",\"device_id\":{device_id},\"backend\":\"wasapi-shared-event\",\"sample_rate\":{},\"channels\":2,\"origin_frame\":{origin},\"submitted_frames\":{},\"render_events\":{},\"callbacks\":{callbacks},\"drained\":true,\"messages_seen\":{seen},\"messages_ignored\":{ignored},\"updates_applied\":{applied},\"late_updates\":{late},\"pending_messages\":{pending},\"callback_allocations\":0,\"callback_frees\":0,\"recipe_sha256\":{},\"target_sha256\":{},\"capsule_sha256\":{capsule_hash},\"map_sha256\":{},\"replay_sha256\":{replay_hash},\"output\":{},\"wav_sha256\":{}}}",
        device.rate, report.submitted_frames, report.render_events, quote(recipe_pin), quote(target_pin),
        quote(&sha256(map_text.as_bytes())), quote(&output.to_string_lossy()), quote(&sha256(&wav))
    ))
}
