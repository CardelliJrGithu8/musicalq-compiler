use super::{counted, mxcsr, set_mxcsr, ExecutionMode, Instance, Loaded, ParameterEvent, Plan, ProcessError, Restore, CANARY};
use musicalqcompiler::reference::Evaluator;
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::PathBuf};

const FRAMES: usize = 4120;
const INPUTS: [u32; 24] = [
    0, 0x80000000, 1, 0x80000001, 0x3f800000, 0xbf800000, 0x3fe00000, 0xbfe00000,
    0x40500000, 0xc0500000, 0x41f80000, 0x42000000, 0xc2000000, 0x4effffff, 0x4f000000,
    0xceffffff, 0xcf000000, 0xcf000001, 0x7f7fffff, 0x7f800000, 0xff800000,
    0x7fc00021, 0xffc00045, 0x7f800001,
];
const COUNTS: [f32; 16] = [
    -65.0, -33.0, -32.0, -31.0, -1.75, -0.0, 0.0, 1.75, 31.0, 32.0, 33.0, 63.0, 64.0, 65.0,
    -2_147_483_648.0, 2_147_483_648.0,
];
const EVENTS: [(usize, usize, f32); 8] = [
    (0, 0, 31.0), (0, 1, 0.25), (63, 0, 32.0), (63, 0, -33.0), (63, 1, -0.5),
    (4096, 0, 65.0), (4096, 1, 0.75), (FRAMES - 1, 0, -32.0),
];

#[test]
#[ignore = "requires exact admitted C443 image and a bounded native launch"]
fn c444_allocated_integer_tables_match_native_words_and_state() {
    let plan: Plan = musicalqcompiler::compile(include_str!("../../docs/development/C443/integer-tables.aud"), None).unwrap();
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C444_MANIFEST").unwrap());
    let manifest = fs::read_to_string(manifest).unwrap();
    let mut fields = manifest.trim_end().split('\t');
    let image = PathBuf::from(fields.next().unwrap());
    assert_eq!(sha256(&fs::read(&image).unwrap()), fields.next().unwrap());
    let rvas: Vec<u32> = fields.map(|word| word.parse().unwrap()).collect();
    assert_eq!(rvas.len(), plan.tables.len());
    assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
    let loaded = unsafe { Loaded::open(&image) };
    let check_tables = || {
        for (&rva, table) in rvas.iter().zip(&plan.tables) {
            assert_eq!(unsafe { loaded.words(rva, table.len()) }, *table);
        }
    };
    check_tables();

    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let mut words = BufWriter::new(File::create_new(output.join("raw-operators.tsv")).unwrap());
    let mut report = BufWriter::new(File::create_new(output.join("observations.tsv")).unwrap());
    writeln!(words, "mode\tinput\trhs\tpcm\tabs\tnot\tmin\tmax\tand\tor\txor\tshl\tsar\tshr").unwrap();
    writeln!(report, "mode\tpartition\talias\tframes\tcallbacks\tmxcsr").unwrap();
    let input: Vec<_> = (0..FRAMES).map(|i| f32::from_bits(INPUTS[i % INPUTS.len()])).collect();
    let mut oracle = Evaluator::new(&plan);
    let expected: Vec<_> = input.iter().enumerate().map(|(i, sample)| {
        for &(_, parameter, value) in EVENTS.iter().filter(|(frame, _, _)| *frame == i) {
            oracle.parameters_mut()[parameter] = value;
        }
        oracle.tick(&plan, *sample, 48000.0).to_bits()
    }).collect();
    let terminal: Vec<_> = oracle.state().iter().map(|value| value.to_bits()).collect();
    let sentinel = f32::from_bits(CANARY);
    for (label, mode) in [("tick", ExecutionMode::Tick), ("block", ExecutionMode::Block)] {
        let mut probe = unsafe { Instance::load(&image, &plan, 48000.0) }.unwrap();
        probe.set_execution_mode(mode);
        for rhs in COUNTS {
            for bits in INPUTS {
                let mut reference = Evaluator::new(&plan);
                reference.parameters_mut()[0] = rhs;
                let x = f32::from_bits(bits);
                let mut sample = [sentinel];
                let event = [ParameterEvent { offset: 0, parameter: 0, value: rhs }];
                let _restore = Restore(mxcsr());
                unsafe { set_mxcsr(0x7fe5) };
                assert_eq!(counted(|| probe.process_events(&[x], &mut sample, &event)), (Ok(()), [0; 3]));
                assert_eq!(mxcsr(), 0x7fe5);
                assert_eq!(sample[0].to_bits(), reference.tick(&plan, x, 48000.0).to_bits());
                assert!(probe.state().iter().zip(reference.state()).all(|(a, b)| *a == b.to_bits()));
                write!(words, "{label}\t{bits}\t{}\t{}", rhs.to_bits(), sample[0].to_bits()).unwrap();
                for value in probe.state() {
                    write!(words, "\t{value}").unwrap();
                }
                writeln!(words).unwrap();
            }
        }
        for (partition, sizes, caller) in [("wide", &[4096usize][..], 0x1f80), ("split", &[1, 63, 257, 17][..], 0x7fe5)] {
            for alias in [false, true] {
                let mut instance = unsafe { Instance::load(&image, &plan, 48000.0) }.unwrap();
                instance.set_execution_mode(mode);
                let _restore = Restore(mxcsr());
                unsafe { set_mxcsr(caller) };
                let mut pcm = vec![sentinel; FRAMES + 2];
                if alias {
                    pcm[1..=FRAMES].copy_from_slice(&input);
                }
                let mut frame = 0;
                let mut calls = 0;
                while frame < FRAMES {
                    let end = (frame + sizes[calls % sizes.len()]).min(FRAMES);
                    let events: Vec<_> = EVENTS.iter().filter(|(at, _, _)| (frame..end).contains(at))
                        .map(|&(at, parameter, value)| ParameterEvent { offset: (at - frame) as u32, parameter: parameter as u32, value }).collect();
                    let samples = &mut pcm[frame + 1..=end];
                    let (status, operations) = counted(|| {
                        if alias { instance.process_in_place(samples, &events) }
                        else { instance.process_events(&input[frame..end], samples, &events) }
                    });
                    assert_eq!((status, operations), (Ok(()), [0; 3]));
                    assert_eq!(mxcsr(), caller);
                    frame = end;
                    calls += 1;
                }
                assert_eq!([pcm[0].to_bits(), pcm[FRAMES+1].to_bits()], [CANARY; 2]);
                assert_eq!(instance.state(), terminal);
                for (frame, (actual, expected)) in pcm[1..=FRAMES].iter().zip(&expected).enumerate() {
                    assert_eq!(actual.to_bits(), *expected, "frame {frame}, {label}/{partition}/{alias}");
                }
                let mut refused = input[..4096].to_vec();
                let events = [ParameterEvent { offset: 0, parameter: 1, value: 1.25 },
                    ParameterEvent { offset: 4095, parameter: u32::MAX, value: 0.125 }];
                assert_eq!(counted(|| instance.process_in_place(&mut refused, &events)),
                    (Err(ProcessError::InvalidEvents), [0; 3]));
                assert!(refused.iter().zip(&input).all(|(after, before)| after.to_bits() == before.to_bits()));
                assert_eq!(instance.state(), terminal);
                assert_eq!(instance.parameters().iter().map(|value| value.to_bits()).collect::<Vec<_>>(),
                    [(-32.0f32).to_bits(), 0.75f32.to_bits()]);
                assert_eq!(mxcsr(), caller);
                let file = File::create_new(output.join(format!("{label}-{partition}-{alias}.pcm"))).unwrap();
                let mut file = BufWriter::new(file);
                for sample in &pcm[1..=FRAMES] {
                    file.write_all(&sample.to_bits().to_le_bytes()).unwrap();
                }
                file.flush().unwrap();
                writeln!(report, "{label}\t{partition}\t{alias}\t{FRAMES}\t{calls}\t{caller}").unwrap();
            }
        }
    }
    check_tables();
    report.flush().unwrap();
    words.flush().unwrap();
    println!("Eight allocated integer renders and 768 raw captures");
}
