use super::*;

const DOWNMIX: &str = include_str!("../../docs/development/C477/downmix.aud");
const WIDE: &str = include_str!("../../docs/development/C477/wide.aud");

fn channel_sample(lane: usize, frame: usize) -> f32 {
    (((frame * (2 * lane + 3) + lane * 13) % 101) as i32 - 50) as f32 / 16.0
}

fn expected_output<const OUT: usize>(lane: usize, frame: usize, amount: f32) -> u32 {
    let table = [-0.0, 0.625, -0.25];
    if OUT == 1 {
        ((channel_sample(0, frame) - channel_sample(1, frame)) * amount + table[(frame + 2) % 3]).to_bits()
    } else {
        (channel_sample(lane, frame) + amount * table[(frame + lane + 2) % 3]).to_bits()
    }
}

fn run_shape<const IN: usize, const OUT: usize>(trace: &mut impl Write, shape: u32, name: &str, source: &str) {
    let program = musicalqlang::compile(source, None).unwrap();
    let mut input_guard = GuardedInput::<IN>::new();
    let mut output_guard = GuardedInput::<OUT>::new();
    let guard_pair = u64::from(GUARD) | (u64::from(GUARD) << 32);
    let schedules = [&[FRAMES][..], &[0, 1, 17, 2047, 2031], &[FRAMES]];
    for (route, suffix) in ["ORDINARY", "EVENTS"].into_iter().enumerate() {
        let key = format!("C478_{name}_{suffix}");
        let path = PathBuf::from(env::var_os(&key).unwrap());
        let mut held = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        let mut image = Vec::new();
        held.read_to_end(&mut image).unwrap();
        assert_eq!(sha256(&image), env::var(format!("{key}_SHA")).unwrap());
        let module = unsafe { Module::load(&path) }.unwrap();
        let req = module.requirements();
        assert_eq!((req.input_count, req.output_count, req.state_bytes, req.parameter_count), (IN as u32, OUT as u32, 24, 1));
        let with_events = route == 1;
        assert_eq!(module.event_requirements().is_some(), with_events);
        let exports = unsafe { module.exports() };
        let schedule: &[(usize, f32)] = if with_events { &EVENTS } else { &[] };
        for mode in [0x1f80, 0x7fe5] {
            for (case, blocks) in schedules.into_iter().take(if OUT == 1 { 2 } else { 3 }).enumerate() {
                let mut native = module.instance(48000.0, FRAMES as u32).unwrap();
                native.check_identity(&program, &path).unwrap();
                let header: [u32; 4] = native.state_bits()[..4].try_into().unwrap();
                let mut begin = 0;
                let mut amount = 0.5;
                for &frames in blocks {
                    let end = begin + frames;
                    let signal: [Vec<f32>; IN] = std::array::from_fn(|lane| (begin..end).map(|frame| channel_sample(lane, frame)).collect());
                    let mut storage: [Vec<u64>; OUT] = std::array::from_fn(|_| vec![guard_pair; frames.div_ceil(2) + 2]);
                    let outputs = storage.each_mut().map(|lane| lane.as_mut_ptr().cast::<f32>().wrapping_add(2));
                    let mut inputs = signal.each_ref().map(|lane| lane.as_ptr());
                    if case == 1 && frames != 0 {
                        // Cross the input assignment against the output order.
                        for (lane, input) in inputs.iter_mut().take(OUT).enumerate() {
                            let output = outputs[OUT - 1 - lane];
                            unsafe { ptr::copy_nonoverlapping(*input, output, frames); }
                            *input = output.cast_const();
                        }
                    }
                    let (input_list, output_list) = if frames == 0 {
                        (ptr::null(), ptr::null())
                    } else if case == 2 {
                        let input_list = outputs[OUT - 2].cast::<*const f32>();
                        let output_list = outputs[OUT - 1].cast::<*mut f32>();
                        unsafe {
                            input_list.copy_from_nonoverlapping(inputs.as_ptr(), IN);
                            output_list.copy_from_nonoverlapping(outputs.as_ptr(), OUT);
                        }
                        (input_list.cast_const(), output_list.cast_const())
                    } else {
                        (input_guard.store(inputs), output_guard.store(outputs.map(|p| p.cast_const())).cast::<*mut f32>())
                    };
                    let events: Vec<_> = schedule.iter().filter(|(frame, _)| (begin..end).contains(frame))
                        .map(|&(frame, value)| Event { offset: (frame - begin) as u32, index: 0, value }).collect();
                    assert_eq!(process(exports, with_events, mode, native.raw_state(), input_list, output_list, frames, &events), 0);
                    record(trace, [shape, route as u32, mode, case as u32, begin as u32, frames as u32]);
                    for frame in begin..end {
                        for &(_, value) in schedule.iter().filter(|&&(offset, _)| offset == frame) { amount = value; }
                        for (lane, &out) in outputs.iter().enumerate() {
                            let word = unsafe { out.add(frame - begin).read() }.to_bits();
                            assert_eq!(word, expected_output::<OUT>(lane, frame, amount), "{name}, route {route}, case {case}, frame {frame}, lane {lane}");
                            record(trace, [word]);
                        }
                    }
                    for (storage, out) in storage.iter().zip(outputs) {
                        assert_eq!(storage[0], guard_pair);
                        assert_eq!(unsafe { out.add(frames).read() }.to_bits(), GUARD);
                    }
                    let state = [header[0], header[1], header[2], header[3], (end as u32).wrapping_sub(1), amount.to_bits()];
                    assert_eq!(native.state_bits(), state);
                    record(trace, state);
                    begin = end;
                }
                assert_eq!(begin, FRAMES);
            }

            let mut native = module.instance(48000.0, FRAMES as u32).unwrap();
            let before = native.state_bits().to_vec();
            let signal = [[0.25f32; 8]; IN];
            let records = [Event { offset: 0, index: 0, value: 0.75 }, Event { offset: 7, index: 1, value: 1.0 }];
            for control in (if OUT == 1 { 2 } else { 0 })..(if with_events { 5 } else { 3 }) {
                let mut storage = [[guard_pair; 6]; OUT];
                let mut outputs = storage.each_mut().map(|lane| lane.as_mut_ptr().cast::<f32>().wrapping_add(2));
                let mut inputs = signal.each_ref().map(|lane| lane.as_ptr());
                match control {
                    0 => outputs[OUT - 1] = outputs[0],
                    1 => outputs[OUT - 1] = outputs[0].wrapping_add(1),
                    2 => inputs[IN - 1] = outputs[OUT - 1].wrapping_add(1).cast_const(),
                    4 => unsafe { outputs[OUT - 1].cast::<Event>().write(records[0]); },
                    _ => {}
                }
                let before_output = storage;
                let input_list = input_guard.store(inputs);
                let output_list = output_guard.store(outputs.map(|p| p.cast_const())).cast::<*mut f32>();
                let status = if control == 4 {
                    let saved = mxcsr();
                    set_mxcsr(mode);
                    let event = outputs[OUT - 1].cast::<Event>().cast_const();
                    let status = unsafe { exports.process_channels_events.unwrap()(native.raw_state(), input_list, output_list, 8, event, 1) };
                    let returned = mxcsr();
                    set_mxcsr(saved);
                    assert_eq!(returned, mode);
                    status
                } else {
                    let count = if control == 3 { 2 } else { 1 };
                    process(exports, with_events, mode, native.raw_state(), input_list, output_list, 8, &records[..count])
                };
                assert_eq!(status, if control >= 3 { 4 } else { 3 });
                assert_eq!(native.state_bits(), before);
                assert_eq!(storage, before_output);
                record(trace, [shape, route as u32, mode, control, status as u32]);
                record(trace, before.iter().copied());
            }
        }
    }
}

#[test]
#[ignore = "Requires the exact C477 images and a reviewed bounded C478 launch"]
fn admitted_planar_tables_match_every_lane() {
    let capture = PathBuf::from(env::var_os("C478_CAPTURE").unwrap());
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
    run_shape::<2, 1>(&mut trace, 0, "DOWNMIX", DOWNMIX);
    run_shape::<8, 8>(&mut trace, 1, "WIDE", WIDE);
    trace.flush().unwrap();
    println!("425984 exact PCM words, 312 processing checkpoint words and 24 no-effect refusals");
}
