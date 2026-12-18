use super::{local_events, mxcsr, CallerMode, Event, Module, SENTINEL};
use musicalqlang::{ir::{module_f32, module_sqrt, module_to_i32}, table_resource::sha256};
use std::{fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}};

const INPUTS: [u32; 34] = [
    0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, 0x00800000, 0x80800000,
    0x3effffff, 0x3f000000, 0x3f000001, 0x3f7fffff, 0x3f800000, 0x3f800001,
    0x3fbfffff, 0x3fc00000, 0x3fc00001, 0xbfc00000, 0x40000000, 0x407fffff,
    0x40800000, 0x40800001, 0xbf800000, 0x4effffff, 0x4f000000, 0xceffffff,
    0xcf000000, 0xcf000001, 0x7f7fffff, 0x7f800000, 0xff800000,
    0x7fc00021, 0xffc00045, 0x7f800001,
];
const BOUNDS: [u32; 10] = [0,0x80000000,1,0x80000001,0x3f000000,0xbf800000,0x7f800000,
    0xff800000,0xffc00011,0x7f800401];
const FRAMES: usize = 4108;
const EVENTS: [(u32,u32,u32); 5] = [(0,0,0x80000000),(63,0,0x3f400000),(63,0,0xbf000000),
    (4096,0,0x3ec00000),(4107,0,0)];

fn state_words(input: f32, bound: f32) -> [u32; 5] {
    let _reference_mode = CallerMode::install(0x9fc0);
    [input.to_bits() & 0x7fff_ffff, module_f32("min", input, bound).to_bits(),
        module_f32("max", input, bound).to_bits(), module_to_i32(input) as u32, bound.to_bits()]
}

fn save(path: &Path, samples: &[f32]) {
    let mut out = BufWriter::new(File::create_new(path).unwrap());
    for sample in samples {
        out.write_all(&sample.to_bits().to_le_bytes()).unwrap();
    }
    out.flush().unwrap();
}

#[test]
#[ignore = "requires exact C451 public images and a bounded native launch"]
fn c452_public_legacy_float_matches_raw_and_split_contracts() {
    let program = musicalqlang::compile(include_str!("../../docs/development/C418/scalar-numeric.aud"), None).unwrap();
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C452_MANIFEST").unwrap());
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let manifest = fs::read_to_string(manifest).unwrap();
    let mut trace = BufWriter::new(File::create_new(output.join("raw.csv")).unwrap());
    let mut report = BufWriter::new(File::create_new(output.join("events.csv")).unwrap());
    writeln!(trace,"opt,caller,entry,input,bound,output,abs,min,max,i32").unwrap();
    writeln!(report,"opt,caller,partition,call,last_frame,bound,abs,min,max,i32").unwrap();
    let mut raw_cases = 0;
    let input: Vec<_> = (0..FRAMES).map(|frame| f32::from_bits(INPUTS[frame%INPUTS.len()])).collect();
    let canary = f32::from_bits(SENTINEL);
    for line in manifest.lines() {
        let [opt, file, digest]: [&str; 3] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let path = Path::new(file);
        assert_eq!(sha256(&fs::read(path).unwrap()), digest);
        let module = unsafe { Module::load(path) }.unwrap();
        assert!(module.event_requirements().is_none());
        let requirements = module.requirements();
        assert_eq!((requirements.input_count, requirements.output_count, requirements.parameter_count, requirements.state_bytes),
            (1, 1, 1, 36));
        for caller in [0x1f80, 0x7fe5] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            instance.check_identity(&program, path).unwrap();
            let header = instance.state_bits()[..4].to_vec();
            let _scope = CallerMode::install(caller);
            for edge in INPUTS {
                let x = f32::from_bits(edge);
                for bound in BOUNDS {
                    let b = f32::from_bits(bound);
                    assert_eq!(instance.set_param(0, b), 0);
                    for entry in ["disjoint", "alias"] {
                        let mut pcm = [canary, canary, canary];
                        let status = if entry == "disjoint" {
                            instance.process(Some(&[x]), &mut pcm[1..2])
                        } else {
                            pcm[1] = x;
                            instance.process_in_place(&mut pcm[1..2])
                        };
                        assert_eq!(status, 0);
                        assert_eq!(mxcsr(), caller);
                        assert_eq!([pcm[0].to_bits(), pcm[2].to_bits()], [SENTINEL; 2]);
                        assert_eq!(pcm[1].to_bits(), module_sqrt(x).to_bits());
                        let state = state_words(x,b);
                        assert_eq!(&instance.state_bits()[4..], &state);
                        assert_eq!(&instance.state_bits()[..4], header);
                        writeln!(trace, "{opt},{caller},{entry},{edge},{bound},{},{},{},{},{}",
                            pcm[1].to_bits(),state[0],state[1],state[2],state[3]).unwrap();
                        raw_cases += 1;
                    }
                }
            }
            assert_eq!(instance.set_param(0, 0.5), 0);
            let mut in_place = input[..4096].to_vec();
            assert_eq!(instance.process_in_place(&mut in_place), 0);
            assert_eq!(mxcsr(), caller);
            for (result, x) in in_place.iter().zip(&input) {
                assert_eq!(result.to_bits(), module_sqrt(*x).to_bits());
            }
            save(&output.join(format!("alias-{opt}-{caller}.pcm")), &in_place);

            for (name, sizes) in [("wide",&[4096usize][..]),("split",&[1,63,257,17][..])] {
                assert_eq!(instance.prepare(48000.0, 4096), 0);
                assert_eq!(&instance.state_bits()[..4], header);
                let mut pcm = vec![canary; FRAMES+2];
                let mut frame = 0;
                let mut calls = 0;
                let mut current = 0.5f32;
                while frame < FRAMES {
                    let end = (frame + sizes[calls % sizes.len()]).min(FRAMES);
                    let events = local_events(&EVENTS, frame, end);
                    assert_eq!(instance.process_events_by_splitting(Some(&input[frame..end]),&mut pcm[frame+1..=end],&events), 0);
                    assert_eq!(mxcsr(), caller);
                    if let Some(event) = events.last() { current = event.value; }
                    let state = state_words(input[end-1], current);
                    assert_eq!(&instance.state_bits()[4..], &state);
                    writeln!(report,"{opt},{caller},{name},{calls},{},{},{},{},{},{}",
                        end-1,state[4],state[0],state[1],state[2],state[3]).unwrap();
                    frame = end;
                    calls += 1;
                }
                assert_eq!([pcm[0].to_bits(),pcm[FRAMES+1].to_bits()], [SENTINEL;2]);
                for (result, x) in pcm[1..=FRAMES].iter().zip(&input) {
                    assert_eq!(result.to_bits(), module_sqrt(*x).to_bits());
                }
                let before = instance.state_bits().to_vec();
                let invalid = [Event{offset:0,index:0,value:1.25},Event{offset:4095,index:1,value:0.25}];
                let mut guard = vec![canary;4096];
                assert_eq!(instance.process_events_by_splitting(Some(&input[..4096]), &mut guard, &invalid), 4);
                assert!(guard.iter().all(|sample| sample.to_bits() == SENTINEL));
                assert_eq!(instance.process(None, &mut []), 0);
                assert_eq!(instance.state_bits(), before);
                assert_eq!(mxcsr(), caller);
                save(&output.join(format!("events-{opt}-{caller}-{name}.pcm")), &pcm[1..=FRAMES]);
            }
        }
    }
    assert_eq!(raw_cases,2720);
    trace.flush().unwrap();
    report.flush().unwrap();
    println!("2720 raw public floats, four in-place blocks and eight split-event captures");
}
