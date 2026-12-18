//! C060 independent exact dyadic/event contract, not generated-code evidence.
//! No compiler/Plan/reference/backend imports, floating arithmetic, or native APIs.
//! Stage as tests/support/c060_oracle.rs; root alone runs the consuming tests.

pub(crate) const SOURCE: &str = include_str!("../../docs/development/C060/fixtures/event-dyadic.aud");
pub(crate) const WHOLE_FRAMES: usize = 6;
pub(crate) const PARTITIONS: [usize; 8] = [0, 1, 0, 2, 0, 1, 2, 0];
pub(crate) const MAX_FRAMES: usize = 18;
pub(crate) const MAX_EVENTS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Event {
    pub(crate) frame: usize,
    pub(crate) parameter: usize,
    pub(crate) word: u32,
}

pub(crate) const TIMELINE: [Event; 8] = [
    Event { frame: 0, parameter: 0, word: 0x3f00_0000 },
    Event { frame: 0, parameter: 0, word: 0x3e80_0000 },
    Event { frame: 1, parameter: 0, word: 0x3f00_0000 },
    Event { frame: 2, parameter: 1, word: 0x3e80_0000 },
    Event { frame: 3, parameter: 0, word: 0x3e80_0000 },
    Event { frame: 4, parameter: 1, word: 0x3f80_0000 },
    Event { frame: 4, parameter: 1, word: 0x3f00_0000 },
    Event { frame: 5, parameter: 0, word: 0x3f00_0000 },
];
pub(crate) const OUTPUTS: [u32; 6] = [
    0x3f40_0000, 0xbe80_0000, 0x3f40_0000, 0x3ea0_0000, 0x3ea0_0000, 0x3e20_0000,
];
pub(crate) const STATES: [[u32; 2]; 6] = [
    [0, 0x3e80_0000], [0x3f40_0000, 0], [0x3f00_0000, 0x3e40_0000],
    [0x3ee0_0000, 0x3e00_0000], [0x3ec0_0000, 0x3e60_0000], [0x3f38_0000, 0x3e40_0000],
];
pub(crate) const PARAMETERS: [[u32; 2]; 6] = [
    [0x3e80_0000, 0x3f00_0000], [0x3f00_0000, 0x3f00_0000], [0x3f00_0000, 0x3e80_0000],
    [0x3e80_0000, 0x3e80_0000], [0x3e80_0000, 0x3f00_0000], [0x3f00_0000, 0x3f00_0000],
];
pub(crate) const REPORTS: [[u32; 4]; 6] = [
    [1, 0x3f00_0000, 0xbe80_0000, 0], [3, 0, 0x3e80_0000, 0],
    [3, 0x3f40_0000, 0, 0], [1, 0x3f00_0000, 0x3e40_0000, 0],
    [1, 0x3ee0_0000, 0x3e00_0000, 0], [3, 0x3ec0_0000, 0x3e60_0000, 0],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    InvalidEvents(&'static str),
    OracleDomain(&'static str),
}
type Answer<T> = Result<T, Refusal>;
fn domain(reason: &'static str) -> Refusal { Refusal::OracleDomain(reason) }

/// Reduced n * 2^e. Integer bounds are oracle restrictions, not DSP ABI rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dyadic { n: i64, e: i32 }
impl Dyadic {
    fn new(mut n: i128, mut e: i32) -> Answer<Self> {
        if n == 0 { return Ok(Self { n: 0, e: 0 }); }
        while n % 2 == 0 {
            n /= 2;
            e = e.checked_add(1).ok_or_else(|| domain("exponent overflow"))?;
        }
        if !(-256..=256).contains(&e) { return Err(domain("bounded exponent")); }
        Ok(Self { n: i64::try_from(n).map_err(|_| domain("bounded integer numerator"))?, e })
    }
    fn from_word(raw: u32) -> Answer<Self> {
        if raw == 0 { return Ok(Self { n: 0, e: 0 }); }
        let exponent = (raw >> 23) & 255;
        if !(1..=254).contains(&exponent) {
            return Err(domain("normal finite or positive zero input only"));
        }
        let magnitude = i128::from((raw & 0x007f_ffff) | 0x0080_0000);
        Self::new(if raw >> 31 != 0 { -magnitude } else { magnitude }, exponent as i32 - 150)
    }
    fn aligned(self, exponent: i32) -> Answer<i128> {
        let shift = self.e - exponent;
        if !(0..=63).contains(&shift) { return Err(domain("bounded integer alignment")); }
        i128::from(self.n).checked_mul(1i128 << shift).ok_or_else(|| domain("alignment overflow"))
    }
    fn add(self, other: Self) -> Answer<Self> {
        let exponent = self.e.min(other.e);
        Self::new(self.aligned(exponent)?.checked_add(other.aligned(exponent)?)
            .ok_or_else(|| domain("sum overflow"))?, exponent)
    }
    fn subtract(self, other: Self) -> Answer<Self> {
        let exponent = self.e.min(other.e);
        Self::new(self.aligned(exponent)?.checked_sub(other.aligned(exponent)?)
            .ok_or_else(|| domain("difference overflow"))?, exponent)
    }
    fn multiply(self, other: Self) -> Answer<Self> {
        if (self.n == 0 && other.n < 0) || (other.n == 0 && self.n < 0) {
            return Err(domain("negative zero product outside oracle domain"));
        }
        Self::new(i128::from(self.n).checked_mul(i128::from(other.n))
            .ok_or_else(|| domain("product overflow"))?,
            self.e.checked_add(other.e).ok_or_else(|| domain("product exponent overflow"))?)
    }
    fn at_least(self, other: Self) -> Answer<bool> {
        let exponent = self.e.min(other.e);
        Ok(self.aligned(exponent)? >= other.aligned(exponent)?)
    }
    fn word(self) -> Answer<u32> {
        if self.n == 0 { return Ok(0); }
        let magnitude = self.n.unsigned_abs();
        let leading = 63 - magnitude.leading_zeros();
        if leading > 23 { return Err(domain("binary32 result requires rounding")); }
        let exponent = self.e + leading as i32;
        if !(-126..=127).contains(&exponent) { return Err(domain("normal finite binary32 result only")); }
        Ok((if self.n < 0 { 0x8000_0000 } else { 0 }) | (((exponent + 127) as u32) << 23)
            | ((magnitude << (23 - leading)) as u32 & 0x007f_ffff))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) output: u32,
    pub(crate) state: [u32; 2],
    pub(crate) parameters: [u32; 2],
    pub(crate) report: [u32; 4],
    pub(crate) applied_events: Vec<Event>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) frames: Vec<Frame>,
    pub(crate) state: [u32; 2],
    pub(crate) parameters: [u32; 2],
    pub(crate) report: [u32; 4],
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Oracle {
    left: Dyadic,
    right: Dyadic,
    controls: [Dyadic; 2],
    report: [u32; 4],
}
impl Oracle {
    pub(crate) fn new() -> Self {
        Self { left: Dyadic { n: 1, e: -1 }, right: Dyadic { n: -1, e: -2 },
            controls: [Dyadic { n: 1, e: -2 }, Dyadic { n: 1, e: -1 }], report: [0; 4] }
    }
    pub(crate) fn state(&self) -> [u32; 2] {
        [self.left.word().expect("admitted left"), self.right.word().expect("admitted right")]
    }
    pub(crate) fn parameters(&self) -> [u32; 2] {
        [self.controls[0].word().expect("admitted on control"), self.controls[1].word().expect("admitted off control")]
    }
    pub(crate) fn report(&self) -> [u32; 4] { self.report }
    pub(crate) fn set_parameter(&mut self, index: usize, raw: u32) -> Answer<()> {
        if index >= 2 { return Err(domain("model parameter index")); }
        let value = Dyadic::from_word(raw)?;
        self.controls[index] = value;
        Ok(())
    }
    fn tick(&mut self, applied_events: Vec<Event>) -> Answer<Frame> {
        let incoming = self.state();
        let next_left = self.right.add(self.controls[0])?;
        let next_right = self.left.multiply(self.controls[1])?;
        let state = [next_left.word()?, next_right.word()?];
        let complete = next_left.at_least(Dyadic { n: 1, e: -1 })?;
        let output = self.left.subtract(self.right)?.word()?;
        let report = [1 | (u32::from(complete) << 1), incoming[0], incoming[1], 0];
        // Both next values and report tokens use incoming state. Commit together.
        self.left = next_left;
        self.right = next_right;
        self.report = report;
        Ok(Frame { output, state, parameters: self.parameters(), report, applied_events })
    }
    pub(crate) fn ordinary(&mut self, frames: usize) -> Answer<Block> { self.block(frames, &[]) }
    pub(crate) fn block(&mut self, frames: usize, events: &[Event]) -> Answer<Block> {
        if frames > MAX_FRAMES { return Err(domain("bounded frame oracle")); }
        if events.len() > MAX_EVENTS { return Err(domain("bounded event oracle")); }
        let mut previous = 0;
        for event in events {
            if event.frame >= frames { return Err(Refusal::InvalidEvents("event frame outside call")); }
            if event.frame < previous { return Err(Refusal::InvalidEvents("descending event frame")); }
            if event.parameter >= 2 { return Err(Refusal::InvalidEvents("event parameter index")); }
            previous = event.frame;
        }
        // Numeric domain checks are separate from native event-list validity.
        for event in events { Dyadic::from_word(event.word)?; }
        let mut trial = self.clone();
        let mut cursor = 0;
        let mut trace = Vec::with_capacity(frames);
        for frame in 0..frames {
            let begin = cursor;
            while cursor < events.len() && events[cursor].frame == frame {
                let event = events[cursor];
                trial.set_parameter(event.parameter, event.word)?;
                cursor += 1;
            }
            trace.push(trial.tick(events[begin..cursor].to_vec())?);
        }
        let result = Block { frames: trace, state: trial.state(), parameters: trial.parameters(), report: trial.report };
        *self = trial; // Refusals, including a later inexact result, leave the model untouched.
        Ok(result)
    }
}

/// One independent contract assertion bundle; consuming suite owns its test count.
pub(crate) fn verify_contract() -> String {
    let mut oracle = Oracle::new();
    let whole = oracle.block(WHOLE_FRAMES, &TIMELINE).expect("exact whole timeline");
    for (index, frame) in whole.frames.iter().enumerate() {
        assert_eq!(frame.output, OUTPUTS[index], "literal audio frame {index}");
        assert_eq!(frame.state, STATES[index], "literal state frame {index}");
        assert_eq!(frame.parameters, PARAMETERS[index], "literal parameters frame {index}");
        assert_eq!(frame.report, REPORTS[index], "literal report frame {index}");
    }
    assert_eq!((whole.state, whole.parameters, whole.report), (STATES[5], PARAMETERS[5], REPORTS[5]));
    assert_ne!(&whole.frames[0].report[1..3], &whole.frames[0].state);
    let wrong_sequential_right = Dyadic::from_word(STATES[0][0]).unwrap()
        .multiply(Dyadic::from_word(PARAMETERS[0][1]).unwrap()).unwrap().word().unwrap();
    assert_ne!(wrong_sequential_right, STATES[0][1]);
    assert_eq!(STATES[2][0], 0x3f00_0000); // Exact >= boundary: a > mutation clears bit one.
    assert_eq!(REPORTS[2][0], 3);
    let mut reversed = TIMELINE;
    reversed.swap(0, 1);
    let changed = Oracle::new().block(WHOLE_FRAMES, &reversed).unwrap();
    assert_ne!(changed.frames[0].state, STATES[0]);
    assert_ne!(changed.frames[1].output, OUTPUTS[1]);
    let missing_last = Oracle::new().block(WHOLE_FRAMES, &TIMELINE[..7]).unwrap();
    assert_eq!(missing_last.state[0], 0x3ef0_0000);
    assert_eq!(missing_last.report[0], 1);
    assert_ne!(missing_last.report, REPORTS[5]);

    let mut split = Oracle::new();
    let mut start = 0;
    let mut boundary_reports = Vec::new();
    for count in PARTITIONS {
        let before = split.clone();
        let events: Vec<_> = TIMELINE.iter().filter(|event| event.frame >= start && event.frame < start + count)
            .map(|event| Event { frame: event.frame - start, ..*event }).collect();
        let block = split.block(count, &events).expect("rebased exact partition");
        for (offset, frame) in block.frames.iter().enumerate() {
            let index = start + offset;
            assert_eq!((frame.output, frame.state, frame.parameters, frame.report),
                (OUTPUTS[index], STATES[index], PARAMETERS[index], REPORTS[index]));
        }
        if count == 0 { assert_eq!(split, before, "zero preserves state, parameters and report"); }
        else { assert_eq!(block.report, REPORTS[start + count - 1], "last report at boundary"); }
        boundary_reports.push(block.report);
        start += count;
    }
    assert_eq!(start, WHOLE_FRAMES);
    assert_eq!(split, oracle);
    let mut ordinary = Oracle::new();
    for index in 0..WHOLE_FRAMES {
        for event in TIMELINE.iter().filter(|event| event.frame == index) {
            ordinary.set_parameter(event.parameter, event.word).unwrap();
        }
        let frame = ordinary.ordinary(1).unwrap().frames.remove(0);
        assert_eq!((frame.output, frame.state, frame.parameters, frame.report),
            (OUTPUTS[index], STATES[index], PARAMETERS[index], REPORTS[index]));
    }
    assert_eq!(ordinary, oracle);
    let mut empty_events = oracle.clone();
    let mut ordinary_again = oracle.clone();
    assert_eq!(empty_events.block(2, &[]), ordinary_again.ordinary(2));
    assert_eq!(empty_events, ordinary_again);

    let invalid = [
        vec![Event { frame: 0, parameter: 0, word: 0x3f00_0000 }, Event { frame: 3, parameter: 1, word: 0x3e80_0000 }],
        vec![Event { frame: 1, parameter: 0, word: 0x3f00_0000 }, Event { frame: 0, parameter: 1, word: 0x3e80_0000 }],
        vec![Event { frame: 0, parameter: 2, word: 0x3e80_0000 }],
    ];
    for events in invalid {
        let mut probe = Oracle::new(); let before = probe.clone();
        assert!(matches!(probe.block(3, &events), Err(Refusal::InvalidEvents(_))));
        assert_eq!(probe, before);
    }
    let mut probe = Oracle::new(); let before = probe.clone();
    assert!(matches!(probe.block(0, &TIMELINE[..1]), Err(Refusal::InvalidEvents(_))));
    assert_eq!(probe, before);
    assert!(matches!(probe.block(1, &vec![TIMELINE[0]; 9]), Err(Refusal::OracleDomain(_))));
    assert_eq!(probe, before);
    for raw in [0x8000_0000, 1, 0x7f80_0000, 0xff80_0000, 0x7f81_2345, 0x7fc1_2345] {
        assert!(matches!(probe.set_parameter(0, raw), Err(Refusal::OracleDomain(_))));
        assert_eq!(probe, before);
    }
    assert!(matches!(probe.block(2, &[Event { frame: 0, parameter: 0, word: 0x3e80_0001 }]),
        Err(Refusal::OracleDomain("binary32 result requires rounding"))));
    assert_eq!(probe, before, "mid-call inexact oracle domain refusal is atomic");
    let mut negative_zero = Oracle::new();
    negative_zero.set_parameter(1, 0xbf00_0000).unwrap();
    let before_negative_zero = negative_zero.clone();
    assert!(matches!(negative_zero.block(2, &[]),
        Err(Refusal::OracleDomain("negative zero product outside oracle domain"))));
    assert_eq!(negative_zero, before_negative_zero, "later negative-zero product domain refusal is atomic");
    let event_rows: Vec<[u32; 3]> = TIMELINE.iter()
        .map(|event| [event.frame as u32, event.parameter as u32, event.word]).collect();
    format!("{{\n  \"schema\":\"C060-exact-event-oracle-contract-v1\",\n  \"frames\":6,\n  \"event_count\":8,\n  \"events\":{event_rows:?},\n  \"outputs\":{OUTPUTS:?},\n  \"states\":{STATES:?},\n  \"parameters\":{PARAMETERS:?},\n  \"reports\":{REPORTS:?},\n  \"partitions\":{PARTITIONS:?},\n  \"partition_end_reports\":{boundary_reports:?},\n  \"literal_frames_checked\":6,\n  \"same_frame_order_and_last_event_causal\":true,\n  \"incoming_capture_and_simultaneous_commit_checked\":true,\n  \"zero_and_invalid_lists_preserve_model\":true,\n  \"oracle_domain_refusals_are_not_native_statuses\":true,\n  \"generated_code_observed\":false,\n  \"runtime_evidence\":false\n}}\n")
}
