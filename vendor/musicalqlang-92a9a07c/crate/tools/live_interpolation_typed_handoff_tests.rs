use super::*;
use crate::{
    automation_store::Timeline,
    checkpoint_library::PinnedModule,
    interpolation_checkpoint_store::{Checkpoint, Expected},
    interpolation_session::Session,
    interpolation_session_store::Config,
    streamed_interpolation::{Dispatch, NativeWords},
    wasapi::tests::{inject, Call, Injection},
};
use musicalqlang::{
    backend::{Backend, Llvm, LlvmPerFrame},
    compile,
};
use std::path::PathBuf;

const SOURCE: &str = "processor Typed {
    param bias:f32=0.0 id 10;
    state count:i32=0;
    state total:f32=0.0;
    state saved:i32=16777217;
    output left:sample;
    output right:sample;
    process {
        left=to_f32(count & 15)*0.000244140625+bias;
        right=to_f32(to_i32(total) & 15)*0.000244140625+bias;
        count<-count+1;
        total<-total+3.0;
        saved<-saved;
    }
}";
const TARGET: &str = "processor Typed {
    param bias:f32=0.0 id 10;
    state total:i32=0;
    state count:f32=0.0;
    output left:sample;
    output right:sample;
    process {
        left=to_f32(to_i32(count) & 15)*0.000244140625+bias;
        right=to_f32((total+1) & 15)*0.000244140625+bias;
        total<-total+3;
        count<-count+1.0;
    }
}";
const RECEIPT: &str =
    "\"migration_plan_version\":4,\"typed_state_conversions\":{\"i32_to_f32\":1,\"f32_to_i32\":1}";

struct Image {
    path: PathBuf,
    hash: String,
    module: PinnedModule,
    source: String,
}

impl Image {
    fn build(root: &Path, source: &str, backend: &dyn Backend, opt: u8) -> Self {
        let program = compile(source, None).unwrap();
        backend.build(&program, root, "target", opt, true).unwrap();
        let path = root.join("target.dll");
        let hash = sha256(&fs::read(&path).unwrap());
        let module = unsafe { PinnedModule::load_exact(&path, &hash) }.unwrap();
        fs::write(root.join("fixture.aud"), source).unwrap();
        Self {
            path,
            hash,
            module,
            source: source.into(),
        }
    }
}

struct Saved<'a> {
    image: &'a Image,
    path: PathBuf,
    bytes: Vec<u8>,
    hash: String,
    initial: Checkpoint,
    config: Config,
}

impl<'a> Saved<'a> {
    fn new(image: &'a Image, config: Config, path: PathBuf) -> Self {
        let program = compile(&image.source, None).unwrap();
        let recipe = Recipe::capture(
            image.source.clone(),
            Timeline::capture(&program, &[]).unwrap().encode(),
            None,
            None,
            None,
            config,
            vec![],
        )
        .unwrap();
        let bytes = recipe.encode();
        let hash = sha256(&bytes);
        let session = Session::prepare(
            image.module.module(),
            recipe.program(),
            None,
            recipe.policies(),
            config.stream(),
            recipe.preset(),
            recipe.targets(),
            recipe.durations(),
            config.total,
        )
        .unwrap();
        let expected = Expected {
            recipe: &hash,
            target: &image.hash,
            bridge: None,
        };
        let initial = unsafe { Checkpoint::capture(&bytes, &session, expected) }.unwrap();
        fs::write(&path, &bytes).unwrap();
        Self {
            image,
            path,
            bytes,
            hash,
            initial,
            config,
        }
    }

    fn checkpoint(&self, frame: u32, state: &[u32]) -> Vec<u8> {
        let mut target = self.initial.native_words().target.clone();
        let program = self.initial.recipe().program();
        let start = program.header_words();
        assert_eq!(program.states.len(), state.len());
        target[start..start + state.len()].copy_from_slice(state);
        let expected = Expected {
            recipe: &self.hash,
            target: &self.image.hash,
            bridge: None,
        };
        unsafe {
            Checkpoint::from_migration(
                &self.bytes,
                frame,
                self.config.dispatch,
                NativeWords {
                    target,
                    ramps: Vec::new(),
                },
                expected,
            )
        }
        .unwrap()
        .encode()
    }
}

fn route(dispatch: Dispatch) -> &'static str {
    if dispatch == Dispatch::Native {
        "native"
    } else {
        "split"
    }
}

fn plan(root: &Path, before: &Saved<'_>, after: &Saved<'_>, exact: bool) -> PathBuf {
    let dispatch = route(before.config.dispatch);
    let rates = if before.config.rate == after.config.rate {
        String::new()
    } else {
        format!("sample-rate {} {}\n", before.config.rate, after.config.rate)
    };
    let state = if exact {
        "state-i32-to-f32 0 1\nstate-f32-to-i32 1 0\ndrop-state 2\n"
    } else {
        "drop-state 0\nstate-f32-to-i32 1 0\nstate-i32-to-f32 2 1\n"
    };
    let name = if exact {
        "exact.audimigration"
    } else {
        "inexact.audimigration"
    };
    let result = root.join(name);
    fs::write(&result, format!("musicalq-interpolation-migration 4\ndispatch {dispatch}\n{rates}native-block {} {}\nparameter 10 10\n{state}", before.config.block, after.config.block)).unwrap();
    result
}

fn request(
    before: &Saved<'_>,
    after: &Saved<'_>,
    plan: &Path,
    output: &Path,
    cut: u32,
) -> Vec<String> {
    let native = output.with_extension("native");
    [
        before.image.path.to_str().unwrap(),
        before.path.to_str().unwrap(),
        after.image.path.to_str().unwrap(),
        after.path.to_str().unwrap(),
        plan.to_str().unwrap(),
        output.to_str().unwrap(),
        "--source-frame",
        &cut.to_string(),
        "--native-dir",
        native.to_str().unwrap(),
        "--old-recipe-sha256",
        &before.hash,
        "--new-recipe-sha256",
        &after.hash,
        "--old-target-sha256",
        &before.image.hash,
        "--new-target-sha256",
        &after.image.hash,
        "--plan-sha256",
        &sha256(&fs::read(plan).unwrap()),
        "--source-block",
        "31",
        "--destination-block",
        "53",
        "--json",
    ]
    .map(str::to_string)
    .to_vec()
}

fn pcm(tick: u32, count: u32, replacement: bool) -> Vec<f32> {
    (tick..tick + count)
        .flat_map(|frame| {
            [
                (frame & 15) as f32 / 4096.0,
                ((frame * 3 + u32::from(replacement)) & 15) as f32 / 4096.0,
            ]
        })
        .collect()
}

fn checkpoint_receipt(root: &Path, receipt: &str, field: &str, bytes: Vec<u8>) {
    assert!(
        receipt.contains(&format!("\"{field}_sha256\":\"{}\"", sha256(&bytes))),
        "missing {field}"
    );
    fs::write(root.join(format!("{field}.audicheckpoint")), bytes).unwrap();
}

fn old_state(tick: u32) -> [u32; 3] {
    [tick, (3.0 * tick as f32).to_bits(), 16_777_217]
}

fn new_state(tick: u32) -> [u32; 2] {
    [3 * tick, (tick as f32).to_bits()]
}

fn retimed(frame: u32, a: u32, b: u32) -> u32 {
    (f64::from(frame) * f64::from(b) / f64::from(a)).round_ties_even() as u32
}

#[test]
fn typed_state_handoff_reports_applied_conversions_headlessly() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/tmp")
        .join(format!("hi010-typed-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let mono = |source: &str| {
        source
            .lines()
            .filter(|line| {
                !line.trim_start().starts_with("right=")
                    && !line.trim_start().starts_with("output right:")
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let old = Image::build(&root.join("old"), &mono(SOURCE), &Llvm, 3);
    let new = Image::build(
        &root.join("new"),
        &mono(TARGET).replace("left=", "left=0.0001220703125+"),
        &LlvmPerFrame,
        0,
    );
    let config = Config {
        rate: 48000,
        block: 64,
        total: 41,
        dispatch: Dispatch::Native,
    };
    let before = Saved::new(&old, config, root.join("old.audinterpolation"));
    let after = Saved::new(
        &new,
        Config {
            block: 127,
            ..config
        },
        root.join("new.audinterpolation"),
    );
    let cut = 7;
    let exact = plan(&root, &before, &after, true);
    let output = root.join("result.wav");
    let mut args = request(&before, &after, &exact, &output, cut);
    args.extend(["--destination-device-frame".into(), "256".into()]);
    let receipt = crate::handoff_cli::run(&args, true)
        .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
    assert!(
        receipt.contains(RECEIPT)
            && receipt.contains("\"destination_device_start\":256")
            && receipt.contains("\"destination_transport_start\":7")
            && receipt.contains("\"destination_dsp_prefix_frames\":0")
    );
    checkpoint_receipt(
        &root,
        &receipt,
        "checkpoint",
        after.checkpoint(cut, &new_state(cut)),
    );
    let expected: Vec<_> = (cut..config.total)
        .map(|frame| (frame & 15) as f32 / 4096.0 + 1.0 / 8192.0)
        .collect();
    assert_eq!(
        fs::read(&output).unwrap(),
        crate::wave_store::encode(&expected, config.rate).unwrap()
    );
    fs::write(root.join("result.json"), receipt).unwrap();
    println!(
        "HI010_TYPED_HEADLESS suffix_words={} evidence={}",
        expected.len(),
        root.display()
    );
}

#[test]
#[ignore = "requires a working Windows default stereo endpoint"]
fn typed_state_handoff_through_wasapi() {
    let root = PathBuf::from(std::env::var_os("MQ_HI010_TYPED_EVIDENCE").unwrap());
    let endpoint = Device::open().unwrap();
    let (rate, capacity) = (endpoint.rate, endpoint.capacity);
    drop(endpoint);
    let changed_rate = if rate <= 96000 { rate * 2 } else { rate / 2 };
    let cut = capacity * 2 + 137;
    let total = capacity * 4 + 521;
    let old = Image::build(&root.join("old"), SOURCE, &Llvm, 3);
    let new = Image::build(&root.join("new"), TARGET, &LlvmPerFrame, 0);
    fs::write(
        root.join("endpoint.txt"),
        format!("{rate},{capacity},{cut},{total},{changed_rate}\n"),
    )
    .unwrap();
    for dispatch in [Dispatch::Native, Dispatch::Split] {
        for target_rate in [rate, changed_rate] {
            let changed = target_rate != rate;
            let dir = root.join(format!("{}-{target_rate}", route(dispatch)));
            fs::create_dir(&dir).unwrap();
            let end = retimed(total, rate, target_rate);
            let before = Saved::new(
                &old,
                Config {
                    rate,
                    block: 64,
                    total,
                    dispatch,
                },
                dir.join("old.audinterpolation"),
            );
            let after = Saved::new(
                &new,
                Config {
                    rate: target_rate,
                    block: 127,
                    total: end,
                    dispatch,
                },
                dir.join("new.audinterpolation"),
            );
            let exact = plan(&dir, &before, &after, true);
            let inexact = plan(&dir, &before, &after, false);
            let output = dir.join(if changed { "actual" } else { "actual.wav" });
            let args = request(&before, &after, &exact, &output, cut);
            fs::write(dir.join("argv.txt"), args.join("\n")).unwrap();
            let receipt = if changed {
                super::rate::run(&args, true)
            } else {
                super::run(&args, true)
            }
            .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
            let words = check_success(&dir, &output, &before, &after, cut, &receipt);
            fs::write(dir.join("actual.json"), &receipt).unwrap();
            println!(
                "HI010_TYPED dispatch={} rates={rate},{target_rate} cut={cut} words={words}",
                route(dispatch)
            );

            let refused = dir.join(if changed { "refused" } else { "refused.wav" });
            let args = request(&before, &after, &inexact, &refused, cut);
            if changed {
                let error = super::rate::run(&args, true).err().unwrap();
                assert_eq!(error.stage, "migration");
                assert!(error
                    .message
                    .contains("word 01000001 cannot convert exactly"));
                let confirmed = error.rate_handoff.unwrap();
                assert!(confirmed.contains(&format!("\"source_confirmed_frames\":{cut}")) &&
                        confirmed.contains("\"source_drained_and_closed\":true,\"destination_client_opened\":false"));
                assert!(!refused.exists());
                fs::write(dir.join("refused.json"), confirmed).unwrap();
                if dispatch == Dispatch::Native {
                    let recovered = dir.join("recovered");
                    let mut args = request(&before, &after, &exact, &recovered, cut);
                    args.push("--recover-rate-change".into());
                    let fault = Injection {
                        call: Call::Release,
                        target: (cut - 1) as usize,
                        code: 0x88890004,
                    };
                    let (result, observations) = inject(&[fault], || super::rate::run(&args, true));
                    let receipt =
                        result.unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
                    let [observation] = observations.as_slice() else {
                        panic!("missing source release fault")
                    };
                    assert!(observation.first > 0 && observation.end > observation.first);
                    let confirmed = observation.first as u32;
                    assert!(receipt.contains(&format!("\"replayed_source_frames\":{confirmed}")));
                    let words =
                        check_success(&recovered, &recovered, &before, &after, confirmed, &receipt);
                    fs::write(dir.join("recovered.json"), receipt).unwrap();
                    println!("HI010_TYPED_RECOVERY rates={rate},{target_rate} confirmed={confirmed} rendered={} words={words}", observation.end);
                }
            } else {
                let receipt = super::run(&args, true)
                    .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
                assert!(
                    receipt.contains("\"status\":\"continued-source\",\"stage\":\"migration\"")
                        && receipt.contains("word 01000001 cannot convert exactly")
                        && !receipt.contains("typed_state_conversions")
                );
                let fallback = dir.join("fallback");
                fs::create_dir(&fallback).unwrap();
                checkpoint_receipt(
                    &fallback,
                    &receipt,
                    "terminal_checkpoint",
                    before.checkpoint(total, &old_state(total)),
                );
                super::tests::matches_bytes(&refused, &pcm(0, total, false), rate);
                fs::write(dir.join("refused.json"), receipt).unwrap();
            }
        }
    }
}

fn check_success(
    dir: &Path,
    output: &Path,
    before: &Saved<'_>,
    after: &Saved<'_>,
    cut: u32,
    receipt: &str,
) -> usize {
    assert!(receipt.contains(RECEIPT) && receipt.contains("\"generation\":1"));
    let a = before.config.rate;
    let b = after.config.rate;
    let target_start = retimed(cut, a, b);
    let target_frames = after.config.total - target_start;
    let prefix = pcm(0, cut, false);
    let suffix = pcm(cut, target_frames, true);
    if a == b {
        assert!(receipt.contains(&format!("\"activation_frame\":{cut}")));
        let expected: Vec<_> = prefix.into_iter().chain(suffix).collect();
        super::tests::matches_bytes(output, &expected, b);
    } else {
        assert!(receipt.contains(&format!("\"transport_start\":{target_start}")));
        super::tests::matches_bytes(&output.join("source.wav"), &prefix, a);
        super::tests::matches_bytes(&output.join("destination.wav"), &suffix, b);
        checkpoint_receipt(
            dir,
            receipt,
            "source_checkpoint",
            before.checkpoint(cut, &old_state(cut)),
        );
    }
    checkpoint_receipt(
        dir,
        receipt,
        "migrated_checkpoint",
        after.checkpoint(target_start, &new_state(cut)),
    );
    checkpoint_receipt(
        dir,
        receipt,
        "terminal_checkpoint",
        after.checkpoint(after.config.total, &new_state(cut + target_frames)),
    );
    2 * (cut + target_frames) as usize
}
