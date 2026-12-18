use super::{Event, SampleBankModule};
use crate::{backend::SampleBankBackend, sample_bank::PreparedSampleBank};
use std::{fs, ptr};

const EVENTS: usize = 40;
const INPUT_POINTERS: usize = 48;
const OUTPUT_POINTERS: usize = 52;
const BANK_POINTERS: usize = 58;
const DRY: usize = 64;
const LEFT: usize = 72;
const RIGHT: usize = 80;
const FIRST_PLANE: usize = 88;
const SECOND_PLANE: usize = 96;
const SENTINEL: u32 = 99.0f32.to_bits();

#[repr(align(8))]
struct Arena([u32; 112]);

#[derive(Clone, Copy)]
enum Binding {
    Disjoint,
    AdjacentPlane,
    SharedPlane,
    PlaneAt(usize),
    TableAt(usize),
    MisalignedPlane,
    LaneCount(u32),
    SampleFrames(u32),
    ZeroFrames(bool),
}

fn dispatch(
    module: &SampleBankModule,
    prepared: &[u32],
    name: &str,
    binding: Binding,
    expected: i32,
) {
    let mut arena = Arena([SENTINEL; 112]);
    assert!(prepared.len() < EVENTS);
    arena.0[..prepared.len()].copy_from_slice(prepared);
    arena.0[EVENTS..EVENTS + 3].copy_from_slice(&[0, 0, 0.5f32.to_bits()]);
    arena.0[DRY..DRY + 4].fill(0);
    arena.0[FIRST_PLANE..FIRST_PLANE + 3].copy_from_slice(&[1.0f32, 2.0, 3.0].map(f32::to_bits));
    arena.0[SECOND_PLANE..SECOND_PLANE + 3]
        .copy_from_slice(&[10.0f32, 20.0, 30.0].map(f32::to_bits));
    if matches!(binding, Binding::AdjacentPlane) {
        arena.0.copy_within(SECOND_PLANE..SECOND_PLANE + 3, RIGHT + 4);
    }
    let base = arena.0.as_mut_ptr();
    let word = |index: usize| base.wrapping_add(index);
    let input = word(INPUT_POINTERS).cast::<*const f32>();
    let output = word(OUTPUT_POINTERS).cast::<*mut f32>();
    let mut plane2 = word(SECOND_PLANE).cast_const();
    let mut table = word(BANK_POINTERS).cast::<*const u32>();
    let mut lanes = 2;
    let mut sample_frames = 3;
    let mut frames = 4;
    let mut event_count = 1;
    match binding {
        Binding::Disjoint => {}
        Binding::AdjacentPlane => plane2 = word(RIGHT + 4),
        Binding::SharedPlane => plane2 = word(FIRST_PLANE),
        Binding::PlaneAt(index) => plane2 = word(index),
        Binding::TableAt(index) => table = word(index).cast(),
        Binding::MisalignedPlane => plane2 = word(SECOND_PLANE).cast::<u8>().wrapping_add(1).cast(),
        Binding::LaneCount(count) => lanes = count,
        Binding::SampleFrames(count) => sample_frames = count,
        Binding::ZeroFrames(with_bank) => {
            frames = 0;
            event_count = 0;
            if !with_bank {
                lanes = 0;
                sample_frames = 0;
            }
        }
    }

    unsafe {
        input.write(word(DRY).cast());
        output.write(word(LEFT).cast());
        output.add(1).write(word(RIGHT).cast());
        table.write_unaligned(word(FIRST_PLANE));
        table.add(1).write_unaligned(plane2);
    }

    let before = arena.0;
    let binding_pointer = if lanes == 0 { ptr::null() } else { table.cast_const() };
    let status = unsafe {
        (module.process)(
            base,
            input,
            output,
            frames,
            word(EVENTS).cast::<Event>(),
            event_count,
            binding_pointer,
            lanes,
            sample_frames,
        )
    };
    assert_eq!(status, expected, "{name}");
    if expected != 0 || frames == 0 {
        assert_eq!(arena.0, before, "{name} changed prepared state or guarded storage");
    } else {
        assert_eq!(
            arena.0[LEFT..LEFT + 4],
            [1.0f32, 1.0, 2.0, 3.0].map(f32::to_bits),
            "{name}"
        );
        let right = if matches!(binding, Binding::SharedPlane) {
            [1.5f32, 0.5, 1.0, 1.5]
        } else {
            [15.0f32, 5.0, 10.0, 15.0]
        };
        assert_eq!(arena.0[RIGHT..RIGHT + 4], right.map(f32::to_bits), "{name}");
        assert_ne!(arena.0[..prepared.len()], before[..prepared.len()]);
        for range in [
            prepared.len()..LEFT, LEFT + 4..RIGHT, RIGHT + 4..arena.0.len(),
        ] {
            assert_eq!(arena.0[range.clone()], before[range], "{name} changed adjacent storage");
        }
    }
}

#[test]
fn j011_native_sample_bank_preflight_rejects_raw_overlap_before_effects() {
    let source = concat!(
        "processor Main {input dry:sample; sample_lane a; sample_lane b; ",
        "scratch memory:sample[8]; state pos:i32=-1; param gain:f32=1.0; ",
        "output left:sample; output right:sample; process {",
        "left=sample_read_clamp(a,pos)+dry+scratch_read(memory,0); ",
        "right=sample_read_wrap(b,pos)*gain; memory[0]<-dry; pos<-pos+1; }}",
    );
    let program = crate::compile(source, None).unwrap();
    let scratch = program.scratch_word(0);
    let scratch_table = scratch.next_multiple_of(2);
    assert!(scratch_table + 4 <= scratch + 8);
    let root = std::env::var_os("MQ_J011_RAW_PREFLIGHT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("mq-j011-raw-{}", std::process::id())));
    fs::create_dir(&root).unwrap();
    let bank = PreparedSampleBank::prepare(
        48_000.0,
        3,
        2,
        [1.0f32, 2.0, 3.0, 10.0, 20.0, 30.0].map(f32::to_bits).to_vec(),
    )
    .unwrap();
    for hoisted in [false, true] {
        for opt in [0, 3] {
            let out = root.join(format!("{hoisted}-{opt}"));
            let build = SampleBankBackend { hoisted }
                .build_admitted(&program, &out, "raw-preflight", opt)
                .unwrap();
            let dll = build.artifacts.library.as_ref().unwrap();
            let module = unsafe { SampleBankModule::load(dll, &program, &build.admission) }.unwrap();
            let instance = module.instance(48_000.0, 8, bank.bind(&[0, 1]).unwrap()).unwrap();
            let prepared = instance.state_bits();
            let cases = [
                ("plane overlaps last state word", Binding::PlaneAt(prepared.len() - 1)),
                ("plane overlaps scratch", Binding::PlaneAt(scratch)),
                ("plane overlaps event value", Binding::PlaneAt(EVENTS + 2)),
                ("plane overlaps input pointer table", Binding::PlaneAt(INPUT_POINTERS + 1)),
                ("plane overlaps output pointer table", Binding::PlaneAt(OUTPUT_POINTERS + 3)),
                ("plane overlaps bank pointer table", Binding::PlaneAt(BANK_POINTERS + 3)),
                ("plane overlaps left buffer", Binding::PlaneAt(LEFT)),
                ("plane partly overlaps right buffer", Binding::PlaneAt(RIGHT + 3)),
                ("table overlaps scratch backed by state", Binding::TableAt(scratch_table)),
                ("table overlaps event value", Binding::TableAt(EVENTS + 2)),
                ("table overlaps input pointer table", Binding::TableAt(INPUT_POINTERS)),
                ("table overlaps output pointer table", Binding::TableAt(OUTPUT_POINTERS)),
                ("table overlaps left buffer", Binding::TableAt(LEFT)),
                ("table overlaps right buffer", Binding::TableAt(RIGHT)),
                ("table is misaligned", Binding::TableAt(BANK_POINTERS + 1)),
                ("plane is misaligned", Binding::MisalignedPlane),
                ("lane count too small", Binding::LaneCount(1)),
                ("lane count too large", Binding::LaneCount(3)),
                ("zero sample frames", Binding::SampleFrames(0)),
                ("negative signed sample frames", Binding::SampleFrames(u32::MAX)),
                ("zero callback frames with bank", Binding::ZeroFrames(true)),
            ];
            for (name, binding) in cases {
                dispatch(&module, prepared, name, binding, 6);
            }
            dispatch(&module, prepared, "fresh disjoint bank", Binding::Disjoint, 0);
            dispatch(&module, prepared, "plane starts immediately after output", Binding::AdjacentPlane, 0);
            dispatch(&module, prepared, "same read-only plane in both lanes", Binding::SharedPlane, 0);
            dispatch(&module, prepared, "zero frames with no bank", Binding::ZeroFrames(false), 0);
            println!("J011_RAW_PREFLIGHT hoisted={hoisted} opt={opt} refusals={} controls=4",
                     cases.len());
        }
    }
}
