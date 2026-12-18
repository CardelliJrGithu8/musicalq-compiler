use std::{fs, path::Path};

use musicalqcompiler::{
    module::{self, HEADER_BYTES}, plan::{CompletionObservation, DelayPolicy, Plan}, reference::Evaluator,
};

const INPUTS: [f32; 8] = [0.0, 1.0, -0.25, 0.0, 0.5, -1.0, 0.75, 0.0];
const DISTANCES: [(f32, usize); 8] = [(3.5,4), (3.25,3), (0.0,1), (-1.0,1), (17.0,7), (4.5,4), (1.0,1), (7.0,7)];

fn word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset+4].copy_from_slice(&value.to_le_bytes());
}

fn candidate_descriptor(original: &[u8], completion: CompletionObservation) -> Vec<u8> {
    let mut result = original.to_vec();
    for value in [1, completion.complete as u32, completion.on_token as u32, completion.off_token as u32,
                  completion.on_parameter as u32, completion.off_parameter as u32] {
        result.extend(value.to_le_bytes());
    }
    let (total, identity) = (result.len() as u32, (result.len() - HEADER_BYTES) as u32);
    let context = u32::from_le_bytes(result[16..20].try_into().unwrap());
    word(&mut result, 4, total);
    word(&mut result, 52, identity);
    word(&mut result, 16, context + 4);
    result
}

fn model(plan: &Plan) -> Vec<u8> {
    let mut evidence = Vec::new();
    for rotation in 0..INPUTS.len() {
        let mut actual = Evaluator::new(plan);
        let mut recent = [0.0f32; 3];
        let mut history = [0.0f32; 7];
        let (mut a, mut b, mut gate) = (0, 0, true);
        for frame in 0..4096 {
            let sample = INPUTS[(frame + rotation) % INPUTS.len()];
            let (declared, distance) = DISTANCES[(frame / 7 + rotation) % DISTANCES.len()];
            actual.parameters_mut()[0] = declared;
            let prior = recent[(a + 2) % 3];
            let delayed = history[(b + 7 - distance) % 7];
            let pcm = ((sample + delayed) + prior).to_bits();
            let flags = 1 + 2 * u32::from(delayed > 0.5 && gate);
            assert_eq!(pcm, actual.tick(plan, sample, 48000.).to_bits(), "rotation {rotation}, frame {frame}, distance {declared}");
            recent[a] = sample;
            history[b] = prior;
            a = (a + 1) % 3;
            b = (b + 1) % 7;
            gate = !gate;
            let rings: Vec<u32> = [a as u32].into_iter().chain(recent.map(f32::to_bits))
                .chain([b as u32]).chain(history.map(f32::to_bits)).collect();
            assert_eq!(actual.rings(), rings);
            assert_eq!(actual.state()[0].to_bits(), u32::from(gate));
            for value in [sample.to_bits(), declared.to_bits(), pcm, flags, u32::from(gate)].into_iter().chain(rings) {
                evidence.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    evidence
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let program = musicalqlang::compile(include_str!("ring-effect.aud"), None).unwrap();
    program.verify().unwrap();
    let source = program.completion.as_ref().unwrap();
    assert_eq!(program.header_words(), 5);
    assert_eq!((program.write_index_word(0), program.write_index_word(1)), (9, 10));
    assert_eq!((program.ring_word(0), program.ring_word(1), program.ring_word(2)), (11, 14, 21));
    assert_eq!(program.state_bytes(), 100);
    assert!(Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap_err().contains("delay"));
    let mut control = program.clone();
    control.completion = None;
    let ring = Plan::lower_with_delays(&control, DelayPolicy::RingAlways).unwrap();
    assert_eq!(ring.delays.iter().map(|slot| slot.capacity).collect::<Vec<_>>(), [3, 7]);
    assert_eq!(ring.ring_words(), 12);
    let old_offset = 4 * (4 + ring.state_initial.len() + ring.parameter_initial.len());
    assert_eq!(old_offset, 32);
    assert!(old_offset < 4*program.ring_word(2));

    let completion = CompletionObservation { complete: source.complete, on_token: source.on_token, off_token: source.off_token,
        on_parameter: source.on_parameter, off_parameter: source.off_parameter };
    let mut hybrid = ring.clone();
    hybrid.completion = Some(completion);
    assert!(hybrid.verify().unwrap_err().contains("ring delays cannot accompany a completion observation"));
    assert!(module::descriptor(&hybrid).is_err());
    let descriptor = module::descriptor(&ring).unwrap();
    assert_eq!(module::identity_version(&ring), 6);
    let experiment = candidate_descriptor(&descriptor, completion);
    // Leaving the version unchanged admits query construction through the
    // legacy family. Real ring completion needs a separate admitted identity.
    assert!(module::llvm_query(&descriptor).is_ok() && module::llvm_query(&experiment).is_ok());
    assert!(module::append_native_query(&mut Vec::new(), &descriptor).is_ok());
    assert!(module::append_native_query(&mut Vec::new(), &experiment).is_ok());
    fs::write(out.join("ordinary-ring.descriptor"), descriptor).unwrap();
    fs::write(out.join("hypothetical-v6-tail.descriptor"), experiment).unwrap();
    fs::write(out.join("reference.bin"), model(&ring)).unwrap();
    fs::write(out.join("layout.txt"), format!("state=100 report=84 fixed_report={old_offset}\n")).unwrap();
}
