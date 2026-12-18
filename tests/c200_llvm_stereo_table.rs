use musicalqcompiler::{
    artifact::Backend,
    plan::{Instruction, ScalarType},
    public::{self, Layout, LlvmOptions, Storage},
    reference::Evaluator,
};
use std::{env, path::Path};

const SOURCE: &str = include_str!("../docs/development/C200/stereo_wrap.aud");
const TABLE: [u32; 3] = [0x8000_0000, 0x3f00_0000, 0xc000_0000];

#[test]
fn stereo_wrapped_table_reads_before_independent_index_commits() {
    let program = musicalqlang::compile(SOURCE, Some("StereoWrap")).unwrap();
    let plan = public::lower_with_storage(&program, Storage::Ssa).unwrap();
    let layout = Layout::new_ssa(&program, &plan).unwrap();
    let channels = plan.channels.as_ref().unwrap();
    assert_eq!((channels.inputs, channels.outputs.len()), (0, 2));
    assert_eq!(plan.tables, vec![TABLE.to_vec()]);
    assert_eq!(plan.state_types, [ScalarType::I32; 2]);
    assert_eq!(plan.state_initial, [u32::MAX, 1]);
    assert_eq!((layout.state_bytes, layout.parameter_offset), (24, 24));
    for (slot, root) in channels.outputs.iter().copied().enumerate() {
        let Instruction::TableReadWrap { resource, index } = plan.values[root].instruction else {
            panic!("channel {slot} must read the shared table directly")
        };
        assert_eq!(resource, 0);
        assert!(matches!(plan.values[index].instruction, Instruction::State(s) if s == slot));
    }

    let seeds = [
        [-1, 1],
        [0, 0],
        [0, 1],
        [0, 2],
        [i32::MAX, i32::MIN],
        [i32::MIN, i32::MAX],
    ];
    let mut seen = [[false; 3]; 3];
    for seed in seeds {
        let mut seeded = plan.clone();
        seeded.state_initial = seed.map(|value| value as u32).to_vec();
        let mut evaluator = Evaluator::new(&seeded);
        let mut indices = seed;
        for _ in 0..4096 {
            let offsets = indices.map(|value| value.rem_euclid(3) as usize);
            let mut actual = [f32::NAN; 2];
            evaluator.tick_channels(&seeded, &[], 48_000.0, &mut actual);
            assert_eq!(
                actual.map(f32::to_bits),
                offsets.map(|offset| TABLE[offset])
            );
            seen[offsets[0]][offsets[1]] = true;
            indices = [indices[0].wrapping_add(1), indices[1].wrapping_sub(1)];
            assert!(evaluator
                .state()
                .iter()
                .zip(indices)
                .all(|(word, index)| word.to_bits() == index as u32));
        }
    }
    assert_eq!(seen, [[true; 3]; 3]);

    if let Some(destination) = env::var_os("C200_CONSTRUCTION_OUT") {
        let destination = Path::new(&destination);
        assert!(destination.is_absolute());
        std::fs::create_dir(destination).unwrap();
        public::build_tables(
            &program,
            Backend::Llvm,
            destination,
            3,
            false,
            LlvmOptions::default(),
        )
        .unwrap();
    }
}
