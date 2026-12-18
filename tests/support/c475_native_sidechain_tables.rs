use super::*;

const SOURCE: &str = include_str!("../../docs/development/C474/sidechain-tables.aud");

fn signals(frame: usize) -> [f32; 3] {
    [(frame as i32 % 29 - 14) as f32 / 8.0,
     ((frame * 17 % 59) as i32 - 29) as f32 / 16.0,
     ((frame * 7 % 37) as i32 - 18) as f32 / 8.0]
}

fn sidechain_output(frame: usize, gain: f32) -> [u32; 2] {
    let [left, right, key] = signals(frame);
    let table = [-0.0, 0.625, -0.25];
    [left + (key * gain) * table[(frame + 2) % 3], right - (key * 0.5) * table[frame % 3]].map(f32::to_bits)
}

#[test]
#[ignore = "Requires the exact C474 images and a reviewed bounded C475 launch"]
fn admitted_sidechain_uses_all_three_input_planes() {
    let capture = PathBuf::from(env::var_os("C475_CAPTURE").unwrap());
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let mut guard = GuardedInput::<3>::new();
    for (route, suffix) in ["ORDINARY", "EVENTS"].into_iter().enumerate() {
        let name = format!("C475_{suffix}");
        let path = PathBuf::from(env::var_os(&name).unwrap());
        let mut held = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        let mut bytes = Vec::new();
        held.read_to_end(&mut bytes).unwrap();
        assert_eq!(sha256(&bytes), env::var(format!("{name}_SHA")).unwrap());
        let module = unsafe { Module::load(&path) }.unwrap();
        let req = module.requirements();
        assert_eq!((req.input_count, req.output_count, req.state_bytes, req.parameter_count), (3, 2, 24, 1));
        let with_events = route == 1;
        assert_eq!(module.event_requirements().is_some(), with_events);
        let schedule: &[(usize, f32)] = if with_events { &EVENTS } else { &[] };
        let exports = unsafe { module.exports() };
        for mode in [0x1f80, 0x7fe5] {
            for (case, blocks) in [&[FRAMES][..], &[0, 1, 17, 2047, 2031], &[FRAMES], &[FRAMES]].into_iter().enumerate() {
                let mut native = module.instance(48000.0, FRAMES as u32).unwrap();
                native.check_identity(&program, &path).unwrap();
                let header: [u32; 4] = native.state_bits()[..4].try_into().unwrap();
                let mut begin = 0;
                let mut gain = 0.5;
                for &frames in blocks {
                    let end = begin + frames;
                    let input: [Vec<f32>; 3] = std::array::from_fn(|lane| (begin..end).map(|frame| signals(frame)[lane]).collect());
                    let guard_words = u64::from(GUARD) | (u64::from(GUARD) << 32);
                    // A u64 allocation gives the embedded input array pointer alignment.
                    let mut left = vec![guard_words; frames.div_ceil(2) + 2];
                    let mut right = vec![f32::from_bits(GUARD); frames + 2];
                    let outputs = [left.as_mut_ptr().cast::<f32>().wrapping_add(2), right.as_mut_ptr().wrapping_add(1)];
                    let mut pointers = input.each_ref().map(|plane| plane.as_ptr());
                    if (case == 1 || case == 2) && frames != 0 {
                        let alias = outputs[case - 1];
                        unsafe { ptr::copy_nonoverlapping(pointers[2], alias, frames); }
                        pointers[2] = alias.cast_const();
                    }
                    let (input_list, output_list) = if frames == 0 {
                        (ptr::null(), ptr::null())
                    } else if case == 3 {
                        let embedded = outputs[0].cast::<*const f32>();
                        unsafe { embedded.copy_from_nonoverlapping(pointers.as_ptr(), pointers.len()); }
                        (embedded.cast_const(), outputs.as_ptr())
                    } else {
                        (guard.store(pointers), outputs.as_ptr())
                    };
                    let events: Vec<_> = schedule.iter().filter(|(frame, _)| (begin..end).contains(frame))
                        .map(|&(frame, value)| Event { offset: (frame - begin) as u32, index: 0, value }).collect();
                    assert_eq!(process(exports, with_events, mode, native.raw_state(), input_list, output_list, frames, &events), 0);
                    record(&mut trace, [route as u32, mode, case as u32, begin as u32, frames as u32]);
                    let left_pcm = unsafe { std::slice::from_raw_parts(outputs[0], frames) };
                    for (frame, (&l, &r)) in (begin..end).zip(left_pcm.iter().zip(&right[1..frames + 1])) {
                        for &(_, value) in schedule.iter().filter(|&&(offset, _)| offset == frame) { gain = value; }
                        let actual = [l.to_bits(), r.to_bits()];
                        assert_eq!(actual, sidechain_output(frame, gain), "route {route}, case {case}, frame {frame}");
                        record(&mut trace, actual);
                    }
                    assert_eq!(left[0], guard_words);
                    assert_eq!(unsafe { outputs[0].add(frames).read() }.to_bits(), GUARD);
                    assert_eq!([right[0].to_bits(), right[frames + 1].to_bits()], [GUARD; 2]);
                    let state = [header[0], header[1], header[2], header[3], (end as u32).wrapping_sub(1), gain.to_bits()];
                    assert_eq!(native.state_bits(), state);
                    record(&mut trace, state);
                    begin = end;
                }
                assert_eq!(begin, FRAMES);
            }

            let mut native = module.instance(48000.0, FRAMES as u32).unwrap();
            let before = native.state_bits().to_vec();
            let left_main = [0.5; 8];
            let right_main = [-0.25; 8];
            let key_signal = [0.125; 8];
            let mut left = [f32::from_bits(GUARD); 9];
            let mut right = left;
            let outputs = [left.as_mut_ptr(), right.as_mut_ptr()];
            let records = [Event { offset: 0, index: 0, value: 0.75 }, Event { offset: 7, index: 1, value: 1.0 }];
            let key_controls = [outputs[0].wrapping_add(1).cast_const(), outputs[1].wrapping_add(1).cast_const(),
                native.raw_state().cast::<f32>().cast_const(), key_signal.as_ptr()];
            for (control, key) in key_controls.into_iter().take(if with_events { 4 } else { 3 }).enumerate() {
                let input_list = guard.store([left_main.as_ptr(), right_main.as_ptr(), key]);
                let frames = if control == 2 { 2 } else { 8 };
                let records = &records[..if control == 3 { 2 } else { 1 }];
                let status = process(exports, with_events, mode, native.raw_state(), input_list, outputs.as_ptr(), frames, records);
                assert_eq!(status, if control == 3 { 4 } else { 3 });
                assert_eq!(native.state_bits(), before);
                assert!(left.iter().chain(&right).all(|sample| sample.to_bits() == GUARD));
                record(&mut trace, [route as u32, mode, control as u32, status as u32, frames as u32]);
                record(&mut trace, before.iter().copied());
            }
        }
    }
    trace.flush().unwrap();
    println!("131072 exact PCM words, 192 processing checkpoint words and 14 no-effect refusals");
}
