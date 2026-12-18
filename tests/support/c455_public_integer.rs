use super::{local_events, mxcsr, CallerMode, Event, Module, SENTINEL};
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}};

const LEFT: [i32; 16] = [
    i32::MIN,-2147483520,-16777216,-65536,-255,-33,-3,-1,0,1,3,127,255,65535,16777216,2147483520,
];
const RIGHT: [i32; 23] = [
    i32::MIN,-2147483520,-129,-65,-64,-63,-33,-32,-31,-1,0,1,7,15,30,31,32,33,63,64,65,127,2147483520,
];
const FRAMES: usize = 4108;
const EVENTS: [(u32,u32,i32); 5] = [(0,0,-33),(63,0,31),(63,0,32),(4096,0,-33),(4107,0,65)];

fn state_words(a: i32, b: i32) -> [u32; 10] {
    let count = b as u32 & 31;
    [a.wrapping_abs(), !a, a.min(b), a.max(b), a & b, a | b, a ^ b,
        a.wrapping_shl(count), a.wrapping_shr(count), ((a as u32) >> count) as i32].map(|word|word as u32)
}

fn save(path: &Path, samples: &[f32]) {
    let mut out = BufWriter::new(File::create_new(path).unwrap());
    for word in samples {
        out.write_all(&word.to_bits().to_le_bytes()).unwrap();
    }
    out.flush().unwrap();
}

#[test]
#[ignore = "requires exact C454 public images and a bounded native launch"]
fn c455_public_legacy_integer_matches_counts_and_state() {
    let program = musicalqlang::compile(include_str!("../../docs/development/C422/scalar-integer.aud"), None).unwrap();
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C455_MANIFEST").unwrap());
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let manifest = fs::read_to_string(manifest).unwrap();
    let mut trace = BufWriter::new(File::create_new(output.join("raw.csv")).unwrap());
    let mut report = BufWriter::new(File::create_new(output.join("events.csv")).unwrap());
    writeln!(trace,"opt,caller,entry,a,b,output,abs,not,min,max,and,or,xor,shl,sar,shr").unwrap();
    writeln!(report,"opt,caller,partition,call,last_frame,rhs,abs,not,min,max,and,or,xor,shl,sar,shr").unwrap();
    let input: Vec<_> = (0..FRAMES).map(|i| LEFT[i%LEFT.len()] as f32).collect();
    let updates = EVENTS.map(|(at,index,rhs)| (at,index,(rhs as f32).to_bits()));
    let canary = f32::from_bits(SENTINEL);
    let mut cases = 0;
    for line in manifest.lines() {
        let [opt, file, digest]: [&str;3] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let path = Path::new(file);
        assert_eq!(sha256(&fs::read(path).unwrap()), digest);
        let module = unsafe { Module::load(path) }.unwrap();
        assert!(module.event_requirements().is_none());
        let requirements = module.requirements();
        assert_eq!((requirements.input_count, requirements.output_count, requirements.parameter_count, requirements.state_bytes),
            (1,1,1,60));
        for caller in [0x1f80,0x7fe5] {
            let mut instance = module.instance(48000.0,4096).unwrap();
            instance.check_identity(&program,path).unwrap();
            let header = instance.state_bits()[..4].to_vec();
            let _mode = CallerMode::install(caller);
            for a in LEFT {
                for b in RIGHT {
                    assert_eq!(instance.set_param(0,b as f32),0);
                    for entry in ["disjoint","alias"] {
                        let mut samples = [canary, a as f32, canary];
                        let status = if entry == "alias" {
                            instance.process_in_place(&mut samples[1..2])
                        } else {
                            instance.process(Some(&[a as f32]),&mut samples[1..2])
                        };
                        assert_eq!(status,0);
                        assert_eq!(mxcsr(),caller);
                        assert_eq!([samples[0].to_bits(),samples[2].to_bits()],[SENTINEL;2]);
                        assert_eq!(&instance.state_bits()[4..14],&state_words(a,b));
                        assert_eq!(&instance.state_bits()[..4],header);
                        assert_eq!(instance.state_bits()[14],(b as f32).to_bits());
                        write!(trace,"{opt},{caller},{entry},{a},{b},{}",samples[1].to_bits()).unwrap();
                        for value in &instance.state_bits()[4..14] { write!(trace,",{value}").unwrap(); }
                        writeln!(trace).unwrap();
                        cases += 1;
                    }
                }
            }
            assert_eq!(instance.set_param(0,-33.0),0);
            let mut alias = input[..4096].to_vec();
            assert_eq!(instance.process_in_place(&mut alias),0);
            assert_eq!(&instance.state_bits()[4..14],&state_words(LEFT[4095%LEFT.len()],-33));
            assert_eq!(mxcsr(),caller);
            save(&output.join(format!("alias-{opt}-{caller}.pcm")),&alias);

            for (partition,sizes) in [("wide",&[4096usize][..]),("split",&[1,63,257,17][..])] {
                assert_eq!(instance.prepare(48000.0,4096),0);
                let mut pcm = vec![canary;FRAMES+2];
                let (mut frame,mut calls,mut current) = (0,0,3);
                while frame < FRAMES {
                    let end = (frame+sizes[calls%sizes.len()]).min(FRAMES);
                    let events = local_events(&updates,frame,end);
                    assert_eq!(instance.process_events_by_splitting(Some(&input[frame..end]),&mut pcm[frame+1..=end],&events),0);
                    if let Some(event) = events.last() { current = event.value as i32; }
                    assert_eq!(mxcsr(),caller);
                    assert_eq!(&instance.state_bits()[4..14],&state_words(LEFT[(end-1)%LEFT.len()],current));
                    assert_eq!(&instance.state_bits()[..4],header);
                    assert_eq!(instance.state_bits()[14],(current as f32).to_bits());
                    write!(report,"{opt},{caller},{partition},{calls},{},{current}",end-1).unwrap();
                    for value in &instance.state_bits()[4..14] { write!(report,",{value}").unwrap(); }
                    writeln!(report).unwrap();
                    frame = end;
                    calls += 1;
                }
                assert_eq!([pcm[0].to_bits(),pcm[FRAMES+1].to_bits()],[SENTINEL;2]);
                let before = instance.state_bits().to_vec();
                let invalid = [Event{offset:0,index:0,value:7.0},Event{offset:4095,index:1,value:0.25}];
                let mut guard = vec![canary;4096];
                assert_eq!(instance.process_events_by_splitting(Some(&input[..4096]),&mut guard,&invalid),4);
                assert!(guard.iter().all(|sample| sample.to_bits()==SENTINEL));
                assert_eq!(instance.process(None,&mut []),0);
                assert_eq!(instance.state_bits(),before);
                assert_eq!(mxcsr(),caller);
                save(&output.join(format!("events-{opt}-{caller}-{partition}.pcm")),&pcm[1..=FRAMES]);
            }
        }
    }
    assert_eq!(cases,2944);
    trace.flush().unwrap();
    report.flush().unwrap();
    println!("2944 raw public integers, four in-place blocks and eight split-event captures");
}
