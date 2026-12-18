//! C064 independent raw-u32 IncomingBody oracle; no compiler/backend/FP/native APIs.
//! Stage as tests/support/c064_incoming_oracle.rs. Root owns the consuming tests.

pub(crate) const SOURCE: &str = include_str!("../../docs/development/C035/fixtures/incoming.aud");
pub(crate) const SOURCE_SHA256: &str =
    "722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980";
pub(crate) const MAX_FRAMES: usize = 4096;
pub(crate) const MAX_EVENTS: usize = 4096;
pub(crate) const WHOLE_FRAMES: usize = 4;
pub(crate) const SINGLE_PARTITIONS: [usize; 4] = [1, 1, 1, 1];
pub(crate) const MIXED_PARTITIONS: [usize; 6] = [0, 1, 0, 2, 1, 0];
pub(crate) const DEFAULT_PARAMETERS: [u32; 2] = [0x3f80_0000, 0x4000_0000];
pub(crate) const PUBLIC_QUIET_WORDS: [u32; 5] = [0, 1, 2, 0x8000_0000, 0xffff_ffff];
pub(crate) const PUBLIC_FIRST_FLAGS: [u32; 5] = [1, 3, 3, 3, 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Event {
    pub(crate) frame: usize,
    pub(crate) parameter: usize,
    pub(crate) word: u32,
}

pub(crate) const TIMELINE: [Event; 7] = [
    Event { frame: 0, parameter: 0, word: 0x8000_0000 },
    Event { frame: 0, parameter: 0, word: 0x7f81_2345 },
    Event { frame: 0, parameter: 1, word: 0xffc5_4321 },
    Event { frame: 1, parameter: 1, word: 0x0000_0001 },
    Event { frame: 2, parameter: 0, word: 0x7fc1_2345 },
    Event { frame: 3, parameter: 0, word: 0x4000_0000 },
    Event { frame: 3, parameter: 1, word: 0xff81_2345 },
];
pub(crate) const OUTPUTS: [u32; 4] = [0; 4];
pub(crate) const INCOMING_QUIET: [u32; 4] = [0, 1, 1, 1];
pub(crate) const STATES: [[u32; 1]; 4] = [[1]; 4];
pub(crate) const PARAMETERS: [[u32; 2]; 4] = [
    [0x7f81_2345, 0xffc5_4321], [0x7f81_2345, 0x0000_0001],
    [0x7fc1_2345, 0x0000_0001], [0x4000_0000, 0xff81_2345],
];
pub(crate) const REPORTS: [[u32; 4]; 4] = [
    [1, 0x7f81_2345, 0xffc5_4321, 0], [3, 0x7f81_2345, 0x0000_0001, 0],
    [3, 0x7fc1_2345, 0x0000_0001, 0], [3, 0x4000_0000, 0xff81_2345, 0],
];
pub(crate) const RAW_PARAMETER_PAIRS: [[u32; 2]; 7] = [
    DEFAULT_PARAMETERS, [0x8000_0000, 0], [0x7f81_2345, 0xffc5_4321],
    [0x0000_0001, 0x007f_ffff], [0x7f80_0000, 0xff80_0000],
    [0xffff_ffff, 0x7fc1_2345], [0xff81_2345, 0x3f80_0000],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    InvalidEvents(&'static str),
    InvalidParameter,
    OracleDomain(&'static str),
}
type Answer<T> = Result<T, Refusal>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BoolImport {
    pub(crate) public_word: u32,
    pub(crate) private_word: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    ParameterWrite { parameter: usize, word: u32 },
    Capture { field: usize, word: u32 },
    CommitQuiet { word: u32 },
    Output { word: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) frame: usize,
    pub(crate) incoming_quiet: u32,
    pub(crate) output: u32,
    pub(crate) state: [u32; 1],
    pub(crate) parameters: [u32; 2],
    pub(crate) report: [u32; 4],
    pub(crate) applied_events: Vec<Event>,
    pub(crate) steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) private_bool_import: Option<BoolImport>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) state: [u32; 1],
    pub(crate) parameters: [u32; 2],
    pub(crate) report: [u32; 4],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Oracle {
    quiet: u32,
    controls: [u32; 2],
    report: [u32; 4],
}

impl Oracle {
    pub(crate) fn new() -> Self {
        Self { quiet: 0, controls: DEFAULT_PARAMETERS, report: [0; 4] }
    }

    /// Canonical trusted-body seed. Noncanonical values are outside this API.
    pub(crate) fn from_words(state: [u32; 1], controls: [u32; 2], report: [u32; 4]) -> Answer<Self> {
        if state[0] > 1 {
            return Err(Refusal::OracleDomain("canonical trusted-body Bool must be 0 or 1"));
        }
        Ok(Self { quiet: state[0], controls, report })
    }

    /// Accepted-header public payload model, not pointer/header admission.
    /// Keep the raw public word until a successful positive block publishes1.
    pub(crate) fn from_public_quiet(raw: u32) -> Self {
        Self::from_public_words(raw, DEFAULT_PARAMETERS, [0; 4])
    }

    pub(crate) fn from_public_words(raw: u32, controls: [u32; 2], report: [u32; 4]) -> Self {
        Self { quiet: raw, controls, report }
    }

    pub(crate) fn state(&self) -> [u32; 1] { [self.quiet] }
    pub(crate) fn parameters(&self) -> [u32; 2] { self.controls }
    pub(crate) fn report(&self) -> [u32; 4] { self.report }

    pub(crate) fn set_parameter(&mut self, index: usize, raw: u32) -> Answer<()> {
        if index >= 2 { return Err(Refusal::InvalidParameter); }
        self.controls[index] = raw;
        Ok(())
    }

    /// Model successful reset: ordinary default state/report, current controls.
    pub(crate) fn reset(&mut self) {
        self.quiet = 0;
        self.report = [0; 4];
    }

    fn tick(&mut self, frame: usize, applied_events: Vec<Event>) -> Frame {
        let incoming_quiet = self.quiet;
        assert!(incoming_quiet <= 1, "private Bool is canonical after import");
        let report = [1 | (incoming_quiet << 1), self.controls[0], self.controls[1], 0];
        let mut steps = applied_events.iter().map(|event| Step::ParameterWrite {
            parameter: event.parameter, word: event.word,
        }).collect::<Vec<_>>();
        for (field, word) in report.iter().copied().enumerate() {
            steps.push(Step::Capture { field, word });
        }
        self.report = report; // Incoming state/current controls, before commit.
        self.quiet = 1;
        steps.push(Step::CommitQuiet { word: 1 });
        steps.push(Step::Output { word: 0 });
        Frame { frame, incoming_quiet, output: 0, state: [1], parameters: self.controls,
            report, applied_events, steps }
    }

    pub(crate) fn ordinary(&mut self, frames: usize) -> Answer<Block> {
        self.block(frames, &[])
    }

    pub(crate) fn block(&mut self, frames: usize, events: &[Event]) -> Answer<Block> {
        if frames > MAX_FRAMES { return Err(Refusal::OracleDomain("bounded frame oracle")); }
        if events.len() > MAX_EVENTS { return Err(Refusal::InvalidEvents("event count exceeds 4096")); }
        let mut previous = 0;
        for event in events {
            if event.frame >= frames { return Err(Refusal::InvalidEvents("event frame outside call")); }
            if event.frame < previous { return Err(Refusal::InvalidEvents("descending event frame")); }
            if event.parameter >= 2 { return Err(Refusal::InvalidEvents("event parameter index")); }
            previous = event.frame;
        }
        if frames == 0 {
            return Ok(Block { private_bool_import: None, frames: Vec::new(), state: self.state(),
                parameters: self.controls, report: self.report });
        }
        // The selected public boundary imports a live Bool by NONZERO, once.
        // Preflight and zero return above leave even noncanonical public bits intact.
        let import = BoolImport { public_word: self.quiet, private_word: u32::from(self.quiet != 0) };
        let mut trial = self.clone();
        trial.quiet = import.private_word;
        let mut cursor = 0;
        let mut trace = Vec::with_capacity(frames);
        for frame in 0..frames {
            let begin = cursor;
            while cursor < events.len() && events[cursor].frame == frame {
                let event = events[cursor];
                trial.set_parameter(event.parameter, event.word).expect("preflight parameter index");
                cursor += 1;
            }
            trace.push(trial.tick(frame, events[begin..cursor].to_vec()));
        }
        assert_eq!(cursor, events.len(), "whole validated list consumed");
        let result = Block { private_bool_import: Some(import), frames: trace, state: trial.state(),
            parameters: trial.controls, report: trial.report };
        *self = trial; // Publish only after the complete successful modeled call.
        Ok(result)
    }
}

/// Called by one root-declared test, not an additional test or execution probe.
pub(crate) fn verify_contract() -> String {
    let mut oracle = Oracle::new();
    let whole = oracle.block(WHOLE_FRAMES, &TIMELINE).expect("valid raw timeline");
    for (index, frame) in whole.frames.iter().enumerate() {
        assert_eq!(frame.output, OUTPUTS[index]);
        assert_eq!(frame.incoming_quiet, INCOMING_QUIET[index]);
        assert_eq!(frame.state, STATES[index]);
        assert_eq!(frame.parameters, PARAMETERS[index]);
        assert_eq!(frame.report, REPORTS[index]);
        let expected_events = TIMELINE.iter().copied().filter(|e| e.frame == index).collect::<Vec<_>>();
        assert_eq!(frame.applied_events, expected_events);
        let mut steps = expected_events.iter().map(|e| Step::ParameterWrite {
            parameter: e.parameter, word: e.word,
        }).collect::<Vec<_>>();
        steps.extend(REPORTS[index].iter().copied().enumerate().map(|(field, word)| Step::Capture { field, word }));
        steps.extend([Step::CommitQuiet { word: 1 }, Step::Output { word: 0 }]);
        assert_eq!(frame.steps, steps);
    }
    assert_eq!((whole.state, whole.parameters, whole.report), ([1], PARAMETERS[3], REPORTS[3]));
    assert_eq!(Oracle::new().ordinary(1).unwrap().report, [1, 0x3f80_0000, 0x4000_0000, 0]);
    assert_eq!(oracle.ordinary(1).unwrap().report[0], 3);
    assert_ne!(REPORTS[0][0], 3, "computed-next completion would be wrong on frame0");
    assert_ne!(REPORTS[0], [1, DEFAULT_PARAMETERS[0], DEFAULT_PARAMETERS[1], 0], "events must precede capture");
    let mut reversed = TIMELINE;
    reversed.swap(0, 1);
    assert_ne!(Oracle::new().block(4, &reversed).unwrap().frames[0].report[1], REPORTS[0][1]);
    assert_ne!(Oracle::new().block(4, &TIMELINE[..6]).unwrap().report, REPORTS[3]);

    for schedule in [&SINGLE_PARTITIONS[..], &MIXED_PARTITIONS[..]] {
        let mut split = Oracle::new();
        let mut consumed = 0;
        let mut joined = Vec::new();
        for &frames in schedule {
            let end = consumed + frames;
            let events = TIMELINE.iter().copied().filter(|e| e.frame >= consumed && e.frame < end)
                .map(|mut e| { e.frame -= consumed; e }).collect::<Vec<_>>();
            let before = split.clone();
            let mut block = split.block(frames, &events).unwrap();
            if frames == 0 { assert_eq!(split, before); assert!(block.private_bool_import.is_none()); }
            for frame in &mut block.frames {
                frame.frame += consumed;
                for event in &mut frame.applied_events { event.frame += consumed; }
            }
            joined.extend(block.frames);
            consumed = end;
        }
        assert_eq!(consumed, WHOLE_FRAMES);
        assert_eq!(joined, whole.frames);
        assert_eq!((split.state(), split.parameters(), split.report()), (whole.state, whole.parameters, whole.report));
    }

    for count in [1, 64, 4096] {
        let ordinary = Oracle::new().ordinary(count).unwrap();
        let empty = Oracle::new().block(count, &[]).unwrap();
        assert_eq!(ordinary, empty);
        for (index, frame) in ordinary.frames.iter().enumerate() {
            assert_eq!(frame.output, 0);
            assert_eq!(frame.state, [1]);
            assert_eq!(frame.report, [if index == 0 { 1 } else { 3 }, DEFAULT_PARAMETERS[0], DEFAULT_PARAMETERS[1], 0]);
        }
        let mut split = Oracle::new();
        split.ordinary(0).unwrap();
        let first = split.ordinary(1).unwrap();
        assert_eq!(first.report[0], 1);
        split.ordinary(0).unwrap();
        split.ordinary(count - 1).unwrap();
        assert_eq!((split.state(), split.parameters(), split.report()), (ordinary.state, ordinary.parameters, ordinary.report));
    }

    for (raw, flags) in PUBLIC_QUIET_WORDS.into_iter().zip(PUBLIC_FIRST_FLAGS) {
        let mut imported = Oracle::from_public_words(raw, DEFAULT_PARAMETERS, [0xa5a5_a5a5; 4]);
        let before = imported.clone();
        assert_eq!(imported.state(), [raw]);
        assert!(imported.ordinary(0).unwrap().private_bool_import.is_none());
        assert_eq!(imported, before, "zero preserves raw public Bool and report");
        let invalid = [TIMELINE[0], Event { frame: 1, parameter: 0, word: 9 }];
        assert!(matches!(imported.block(1, &invalid), Err(Refusal::InvalidEvents(_))));
        assert_eq!(imported, before, "invalid tail preserves raw public Bool and report");
        let block = imported.ordinary(1).unwrap();
        assert_eq!(block.private_bool_import, Some(BoolImport { public_word: raw, private_word: u32::from(raw != 0) }));
        assert_eq!(block.report, [flags, DEFAULT_PARAMETERS[0], DEFAULT_PARAMETERS[1], 0]);
        assert_eq!(block.state, [1]);
        assert_eq!(Oracle::from_public_quiet(raw).ordinary(1).unwrap().report[0], flags);
        if raw > 1 { assert!(matches!(Oracle::from_words([raw], DEFAULT_PARAMETERS, [0; 4]), Err(Refusal::OracleDomain(_)))); }
    }

    for controls in RAW_PARAMETER_PAIRS {
        let mut raw = Oracle::new();
        raw.set_parameter(0, controls[0]).unwrap();
        raw.set_parameter(1, controls[1]).unwrap();
        assert_eq!(raw.ordinary(1).unwrap().report, [1, controls[0], controls[1], 0]);
        assert_eq!(raw.ordinary(1).unwrap().report, [3, controls[0], controls[1], 0]);
    }
    let before = oracle.clone();
    let invalid_lists = [
        vec![TIMELINE[0], Event { frame: 4, parameter: 0, word: 7 }],
        vec![Event { frame: 2, parameter: 0, word: 7 }, Event { frame: 1, parameter: 0, word: 8 }],
        vec![Event { frame: 0, parameter: 2, word: 7 }],
        vec![Event { frame: 0, parameter: 0, word: 7 }; MAX_EVENTS + 1],
    ];
    for events in invalid_lists {
        assert!(matches!(oracle.block(4, &events), Err(Refusal::InvalidEvents(_))));
        assert_eq!(oracle, before);
    }
    assert!(matches!(oracle.block(0, &TIMELINE[..1]), Err(Refusal::InvalidEvents(_))));
    assert!(matches!(oracle.ordinary(MAX_FRAMES + 1), Err(Refusal::OracleDomain(_))));
    assert_eq!(oracle.set_parameter(2, 7), Err(Refusal::InvalidParameter));
    assert_eq!(oracle, before);
    let controls = oracle.parameters();
    oracle.reset();
    assert_eq!((oracle.state(), oracle.parameters(), oracle.report()), ([0], controls, [0; 4]));
    assert_eq!(oracle.ordinary(1).unwrap().report, [1, controls[0], controls[1], 0]);

    format!("C064 independent raw-u32 IncomingBody oracle\nsource_sha256={SOURCE_SHA256}\n\
        literal_frames=4 ordered_events=7 first_flags=1 later_flags=3\n\
        public_quiet_words=0,1,2,80000000,ffffffff first_flags=1,3,3,3,3\n\
        modeled_partitions=single,mixed,64,4096; actual_host_or_DSP_executions=0\n\
        raw_tokens_not_floats=true; private_canonical_and_public_nonzero_boundaries_separate=true\n")
}
