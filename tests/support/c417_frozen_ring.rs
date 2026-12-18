use super::{check_canaries, counted, guarded_context, mxcsr, set_mxcsr, BlockV1, Loaded, Plan, Restore, CANARY};
use musicalqcompiler::{module, plan::DelayPolicy};
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::PathBuf, ptr, slice};

const FRAMES: usize = 8197;
const FROZEN_WORDS: [u32; 3] = [0x3f000000, 0x80000000, 0x3e800000];
const LIVE_WORDS: [u32; 5] = [0x3fc00000, 0x3e000000, 0x3f800000, 0x3e800000, 0x40000000];
const DISTANCES: [u32; 16] = [1, 0x80000001, 0x7f800000, 0xff800000, 0x7fc00021,
    0x7f800001, 0x3f800000, 0x3fbfffff, 0x3fc00000, 0x3fc00001, 0x401fffff,
    0x40200000, 0x40200001, 0x40400000, 0x40400001, 0x80000000];

fn write_words(path: PathBuf, words: impl Iterator<Item = u32>) {
    let mut output = BufWriter::new(File::create_new(path).unwrap());
    for word in words {
        output.write_all(&word.to_le_bytes()).unwrap();
    }
    output.flush().unwrap();
}

#[test]
#[ignore = "requires admitted C416 images and a bounded native launch"]
fn c417_unwritten_ring_reads_and_preserves_seeded_history() {
    let source = include_str!("../../docs/development/C416/frozen-ring.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let mut base = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
    assert!(base.delays.iter().all(|delay| delay.write.is_some()));
    base.delays[0].write = None;
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C417_MANIFEST").unwrap());
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let mut report = BufWriter::new(File::create_new(out.join("observations.csv")).unwrap());
    writeln!(report, "profile,seed,mode,partition,calls,frames,count").unwrap();
    let input: Vec<_> = (0..FRAMES).map(|frame| f32::from_bits(DISTANCES[frame % DISTANCES.len()])).collect();
    let mut captures = 0;
    for line in fs::read_to_string(manifest).unwrap().lines() {
        let [profile, image, expected_hash]: [&str; 3] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let image = PathBuf::from(image);
        let mut plan = base.clone();
        let all_frozen = profile == "all-frozen";
        assert!(profile == "mixed" || all_frozen);
        if all_frozen {
            plan.delays[1].write = None;
        }
        assert_eq!(sha256(&fs::read(&image).unwrap()), expected_hash);
        assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
        let loaded = unsafe { Loaded::open(&image) };
        let descriptor = module::descriptor(&plan).unwrap();
        let actual = unsafe { slice::from_raw_parts((loaded.query)(), descriptor.len()) };
        assert_eq!(actual, descriptor);

        let ring_start = 2 + plan.ring_start_word();
        let live = ring_start + 4;
        assert_eq!(2 + plan.context_words(), live + 6);
        for (seed, first_head, second_head) in [("zero", 0, 0), ("seeded", 2, 4), ("invalid-head", u32::MAX, u32::MAX)] {
            let mut initial = guarded_context(&plan);
            if seed != "zero" {
                initial[ring_start] = first_head;
                initial[ring_start+1..live].copy_from_slice(&FROZEN_WORDS);
                initial[live] = second_head;
                initial[live+1..live+6].copy_from_slice(&LIVE_WORDS);
            }
            for mode in ["tick", "block"] {
                for (partition, chunks, caller) in [("wide", &[4096usize][..], 0x1f80),
                    ("split", &[1, 63, 257, 4096, 17][..], 0x7fe5)] {
                    let _restore = Restore(mxcsr());
                    unsafe { set_mxcsr(caller) };
                    let mut context = initial.clone();
                    let parameters = [0f32];
                    let context_ptr = unsafe { context.as_mut_ptr().add(2) };
                    let empty = BlockV1 { input: ptr::null(), output: ptr::null_mut(), frames: 0, sample_rate: 48000.0 };
                    let (_, ops) = counted(|| unsafe { (loaded.process)(context_ptr, parameters.as_ptr(), &empty) });
                    assert_eq!(ops, [0; 3]);
                    assert_eq!(context, initial);
                    assert_eq!(mxcsr(), caller);
                    let mut output = vec![f32::from_bits(CANARY); FRAMES + 2];
                    let mut frame = 0;
                    let mut packet = 0;
                    let mut calls = 0;
                    while frame < FRAMES {
                        let end = (frame + chunks[packet % chunks.len()]).min(FRAMES);
                        if mode == "tick" {
                            for (sample, sink) in input[frame..end].iter().zip(&mut output[frame+1..end+1]) {
                                let (result, ops) = counted(|| unsafe {
                                    (loaded.tick)(context_ptr, parameters.as_ptr(), *sample, 48000.0)
                                });
                                *sink = result;
                                assert_eq!(ops, [0; 3]);
                                assert_eq!(mxcsr(), caller);
                                calls += 1;
                            }
                        } else {
                            let block = BlockV1 { input: input[frame..end].as_ptr(),
                                output: output[frame+1..end+1].as_mut_ptr(), frames: (end-frame) as u32, sample_rate: 48000.0 };
                            let (_, ops) = counted(|| unsafe {
                                (loaded.process)(context_ptr, parameters.as_ptr(), &block)
                            });
                            assert_eq!(ops, [0; 3]);
                            assert_eq!(mxcsr(), caller);
                            calls += 1;
                        }
                        frame = end;
                        packet += 1;
                    }
                    assert_eq!(context[2], FRAMES as u32);
                    check_canaries(&context, &plan);
                    assert_eq!(output[0].to_bits(), CANARY);
                    assert_eq!(output[FRAMES+1].to_bits(), CANARY);
                    let rings = &context[ring_start..live+6];
                    assert_eq!(&rings[..4], &initial[ring_start..live]);
                    if all_frozen {
                        assert_eq!(&rings[4..], &initial[live..live+6]);
                    }
                    let label = format!("{profile}-{seed}-{mode}-{partition}");
                    write_words(out.join(format!("{label}.pcm")), output[1..FRAMES+1].iter().map(|value| value.to_bits()));
                    write_words(out.join(format!("{label}.rings")), rings.iter().copied());
                    writeln!(report, "{profile},{seed},{mode},{partition},{calls},{FRAMES},{}", context[2]).unwrap();
                    captures += 1;
                }
            }
        }
    }
    assert_eq!(captures, 24);
    report.flush().unwrap();
    println!("{captures} unwritten-ring traces with full storage observations");
}
