use super::{
    project, HostTimeProjectionError, HostTimeRow, HostTimeSegment, BEAT_VALID, PLAYING,
    PLAYING_VALID, TEMPO_VALID,
};

fn playing() -> HostTimeSegment {
    HostTimeSegment {
        anchor_frame: 0,
        anchor_beat: Some(0.0),
        bpm: Some(120.0),
        playing: Some(true),
        generation: 13,
    }
}

#[test]
fn production_phase_clamps_before_the_next_integer_beat() {
    let segment = HostTimeSegment {
        anchor_beat: Some(f64::from_bits(1.0f64.to_bits() - 1)),
        ..playing()
    };
    let mut output = [HostTimeRow::default()];
    project(segment, 48_000.0, 0, &mut output).unwrap();
    assert_eq!(
        output[0],
        HostTimeRow {
            flags: BEAT_VALID | PLAYING_VALID | PLAYING | TEMPO_VALID,
            tempo_bits: 120.0f32.to_bits(),
            beat: 0,
            phase_bits: 0x3f7f_ffff,
            generation: 13,
        }
    );
}

#[test]
fn production_phase_normalizes_subnormal_and_negative_zero() {
    let mut output = [HostTimeRow::default()];
    for (position, phase_word) in [
        (f64::from(f32::from_bits(1)), 0),
        (-0.0, 0),
        (f64::from(f32::MIN_POSITIVE), 0x0080_0000),
    ] {
        project(
            HostTimeSegment { anchor_beat: Some(position), ..playing() },
            48_000.0,
            0,
            &mut output,
        )
        .unwrap();
        assert_ne!(output[0].flags & BEAT_VALID, 0);
        assert_eq!((output[0].beat, output[0].phase_bits), (0, phase_word));
    }
}

#[test]
fn production_stopped_segment_holds_its_anchor() {
    let segment = HostTimeSegment {
        anchor_frame: -10,
        anchor_beat: Some(-0.25),
        bpm: None,
        playing: Some(false),
        ..playing()
    };
    let mut output = [HostTimeRow::default(); 3];
    project(segment, 44_100.0, 1_000, &mut output).unwrap();
    assert_eq!(
        output,
        [HostTimeRow {
            flags: BEAT_VALID | PLAYING_VALID,
            beat: -1,
            phase_bits: 0x3f40_0000,
            generation: 13,
            ..HostTimeRow::default()
        }; 3]
    );
}

#[test]
fn production_missing_rate_preserves_only_the_supplied_anchor_row() {
    let segment = HostTimeSegment {
        anchor_beat: Some(2.75),
        bpm: None,
        ..playing()
    };
    let mut output = [HostTimeRow::default(); 3];
    project(segment, 48_000.0, 0, &mut output).unwrap();
    assert_eq!(output[0].flags, BEAT_VALID | PLAYING_VALID | PLAYING);
    assert_eq!((output[0].beat, output[0].phase_bits), (2, 0x3f40_0000));
    assert_eq!(output[1..], [HostTimeRow {
        flags: PLAYING_VALID | PLAYING,
        generation: 13,
        ..HostTimeRow::default()
    }; 2]);
}

fn read_mxcsr() -> u32 {
    let mut bits = 0u32;
    unsafe {
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut bits, options(nostack, preserves_flags));
    }
    bits
}

fn write_mxcsr(bits: u32) {
    unsafe {
        std::arch::asm!("ldmxcsr [{}]", in(reg) &bits, options(nostack, preserves_flags));
    }
}

struct RestoreMode(u32);

impl Drop for RestoreMode {
    fn drop(&mut self) {
        write_mxcsr(self.0);
    }
}

#[test]
fn production_rounds_nearest_even_and_restores_the_caller_modes() {
    let host = HostTimeSegment {
        anchor_beat: Some(f64::from_bits(0x3fe8_0000_1000_0000)),
        ..playing()
    };
    let saved = RestoreMode(read_mxcsr());
    let mut output = [HostTimeRow::default(); 2];
    let input_mode = 0xdfc0;
    write_mxcsr(input_mode);
    let accepted = project(host, 48_000.0, 0, &mut output);
    let after_success = read_mxcsr();
    let accepted_rows = output;
    let refused = project(host, 48_000.0, i64::MAX, &mut output);
    let after_refusal = read_mxcsr();
    drop(saved);
    assert_eq!(accepted, Ok(()));
    assert_eq!(accepted_rows[0].phase_bits, 0x3f40_0000);
    assert_eq!(refused, Err(HostTimeProjectionError::InvalidRange));
    assert_eq!(output, accepted_rows);
    assert_eq!((after_success, after_refusal), (input_mode, input_mode));
}

#[test]
fn production_keeps_the_fixed_anchor_through_the_reported_beat_boundary() {
    let segment = playing();
    let mut whole = [HostTimeRow::default(); 1024];
    let mut divided = whole;
    project(segment, 48_000.0, 71_680, &mut whole).unwrap();
    for (offset, rows) in divided.chunks_mut(127).enumerate() {
        project(segment, 48_000.0, 71_680 + (offset * 127) as i64, rows).unwrap();
    }
    assert_eq!(whole, divided);
    assert_eq!((whole[320].beat, whole[320].phase_bits), (3, 0));
    let new_anchor = HostTimeSegment {
        anchor_frame: 71_680,
        anchor_beat: Some(2.9866666666666664),
        ..segment
    };
    let mut observed = [HostTimeRow::default()];
    project(new_anchor, 48_000.0, 72_000, &mut observed).unwrap();
    assert_eq!((observed[0].beat, observed[0].phase_bits), (2, 0x3f7f_ffff));
}
