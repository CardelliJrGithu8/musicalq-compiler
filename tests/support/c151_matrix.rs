use musicalqcompiler::{emit_llvm_completion_legacy, emit_llvm_completion_legacy_events, lanes,
    llvm::Literals, public::{self, Layout, LlvmOptions, Storage}, Result};
use std::collections::{btree_map::Entry, BTreeMap};

const GAIN: &str = "processor Gain { input x: sample; param gain: f32 = 0.5; state previous: f32 = 0.0; output y: sample; process { y = x * gain + previous; previous <- x * 0.25; } }";
const MONO_EMPTY: &str = "processor Clock { state phase: f32 = 0.25; output y: sample; process { y = phase; phase <- phase + 0.125; } }";
const SHORT: &str = "processor Echo { input x: sample; param mix: f32 = 0.5; delay memory: sample[4]; output y: sample; process { y = x + mix * tap(memory, 3); memory <- x; } }";
const VOICES: &str = "processor Voice { input step: f32; state phase: f32 = 0.0; output y: sample; process { y = phase * phase + step * 0.125; phase <- phase + step; } } processor Poly { param gain: f32 = 0.5; voices v: Voice[5]; output y: sample; process { y = v(step: [0.125, 0.25, 0.375, 0.5, 0.625]) * gain; } }";
const CHANNELS: &str = "processor Stereo { input l: sample; input r: sample; param gain: f32 = 0.5; state previous: f32 = 0.0; output left: sample; output right: sample; process { left = l * gain + previous; right = r * (1.0 - gain); previous <- r * 0.25; } }";
const CHANNELS_EMPTY: &str = "processor StereoClock { state phase: f32 = 0.25; output left: sample; output right: sample; process { left = phase; right = 0.0 - phase; phase <- phase + 0.125; } }";
const CHANNEL_RINGS: &str = "processor StereoEcho { input l: sample; input r: sample; param mix: f32 = 0.5; state previous: f32 = 0.125; delay a: sample[4]; delay b: sample[7]; output left: sample; output right: sample; process { left = l + mix * tap(a, 2); right = r + tap(b, 3) + previous * 0.125; previous <- l * 0.25; a <- r; b <- l; } }";

const COMPLETION: [(&str, &str); 4] = [
    ("incoming", include_str!("../../docs/development/C035/fixtures/incoming.aud")),
    ("computed", include_str!("../../docs/development/C035/fixtures/computed.aud")),
    ("latched", include_str!("../../docs/development/C035/fixtures/latched.aud")),
    ("dyadic", include_str!("../../docs/development/C053/fixtures/dyadic.aud")),
];

fn append(entries: &mut BTreeMap<String, String>, name: String, ir: String, events: bool, channel: bool) -> Result<()> {
    if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
        return Err(format!("invalid emission fixture name: {name:?}"));
    }
    if ir.trim().is_empty() || !ir.contains("\ndefine i32 @aud_query(") {
        return Err(format!("{name}: empty or incomplete public IR"));
    }
    let process = if channel { "\ndefine i32 @aud_process_channels(" } else { "\ndefine i32 @aud_process(" };
    let event_process = if channel { "\ndefine i32 @aud_process_channels_events(" } else { "\ndefine i32 @aud_process_events(" };
    if !ir.contains(process) || ir.contains("\ndefine i32 @aud_query_events(") != events || ir.contains(event_process) != events {
        return Err(format!("{name}: wrong ordinary/event export family"));
    }
    match entries.entry(name) {
        Entry::Vacant(entry) => { entry.insert(ir); Ok(()) }
        Entry::Occupied(entry) => Err(format!("duplicate emission fixture: {}", entry.key())),
    }
}

pub fn complete_irs() -> Result<Vec<(String, String)>> {
    let mut entries = BTreeMap::new();
    for (case, source, legacy) in [
        ("mono-gain", GAIN, true),
        ("mono-noinput-noparam", MONO_EMPTY, true),
        ("mono-short-delay", SHORT, true),
        ("mono-voices-tail", VOICES, true),
        ("channel-input", CHANNELS, false),
        ("channel-noinput-noparam", CHANNELS_EMPTY, false),
        ("channel-rings", CHANNEL_RINGS, false),
    ] {
        let program = musicalqlang::compile(source, None).map_err(|error| format!("{case}: {error}"))?;
        let storages: &[Storage] = if legacy { &[Storage::Legacy, Storage::Ssa] } else { &[Storage::Ssa] };
        for &storage in storages {
            let plan = public::lower_with_storage(&program, storage).map_err(|error| format!("{case} {storage:?}: {error}"))?;
            let layout = match storage {
                Storage::Legacy => Layout::new(&program, &plan),
                Storage::Ssa => Layout::new_ssa(&program, &plan),
                Storage::Compact => return Err("compact LLVM emission is not a matrix route".into()),
            }.map_err(|error| format!("{case} {storage:?}: {error}"))?;
            let storage_name = match storage { Storage::Legacy => "legacy", Storage::Ssa => "ssa", Storage::Compact => unreachable!() };
            for (policy, options) in [
                ("default", LlvmOptions::default()),
                ("interned", LlvmOptions { literals: Literals::Interned, recompute_copy_pointers: false }),
                ("recompute", LlvmOptions { literals: Literals::Legacy, recompute_copy_pointers: true }),
                ("interned-recompute", LlvmOptions { literals: Literals::Interned, recompute_copy_pointers: true }),
            ] {
                if storage == Storage::Legacy && policy != "default" { continue; }
                for (events, suffix) in [(false, "ordinary"), (true, "events")] {
                    let name = format!("{case}-{storage_name}-llvm-{policy}-{suffix}");
                    let ir = (if events { public::emit_llvm_with_events_and_options(&plan, &layout, options) }
                        else { public::emit_llvm_with_options(&plan, &layout, options) })
                        .map_err(|error| format!("{name}: {error}"))?;
                    append(&mut entries, name, ir, events, plan.channels.is_some())?;
                    if storage == Storage::Ssa && options.literals == Literals::Legacy {
                        let name = format!("{case}-{storage_name}-lanes-{policy}-{suffix}");
                        let ir = (if events { public::emit_lanes_with_events_and_options(&plan, &layout, lanes::Options::ALL, options) }
                            else { public::emit_lanes_with_options(&plan, &layout, lanes::Options::ALL, options) })
                            .map_err(|error| format!("{name}: {error}"))?;
                        append(&mut entries, name, ir, events, plan.channels.is_some())?;
                    }
                }
            }
        }
    }
    for (case, source) in COMPLETION {
        let program = musicalqlang::compile(source, None).map_err(|error| format!("completion-{case}: {error}"))?;
        for (events, suffix) in [(false, "ordinary"), (true, "events")] {
            let name = format!("completion-{case}-legacy-llvm-{suffix}");
            let ir = (if events { emit_llvm_completion_legacy_events(&program) } else { emit_llvm_completion_legacy(&program) })
                .map_err(|error| format!("{name}: {error}"))?;
            if !ir.contains("@aud_completion_info_v1(") || !ir.contains("@aud_completion_read_v1(") {
                return Err(format!("{name}: missing completion exports"));
            }
            append(&mut entries, name, ir, events, false)?;
        }
    }
    if entries.len() != 100 { return Err(format!("expected 100 complete IR fixtures, got {}", entries.len())); }
    Ok(entries.into_iter().collect())
}
