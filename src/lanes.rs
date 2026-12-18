//! CL01 lane plan: an exact schedule of the scalar Plan for the `llvm-lanes` backend.
//!
//! Transformations selected through [`Options`]:
//! - **lanes**: isomorphic voices are packed four to an SSE2 vector, or eight to an AVX2 vector when
//!   `wide` is set (CL03, experimental). Candidates come from the
//!   Plan alone: an ordered left fold from +0.0, optionally gated by a rest select. A candidate is
//!   accepted only when every class of corresponding values has the same operation, every operand
//!   position names the same class or one shared scalar value, and every state commit routes
//!   lane k's value to lane k's slot. That check is the legality proof; nothing else is trusted.
//! - **resident**: state is read once per segment, carried across frames and stored at its end.
//! - **hoist**: values that depend only on constants, parameters, the sample rate or state that is
//!   never written are computed once per segment.
//! - **skip** (CL02): a vector whose real lanes are all at rest skips its per-frame work. Allowed only
//!   when the plan proves every effect of that work is gated by the rest condition: each skipped state
//!   commit is `select(rest, old, new)` on its own lane state, the only value leaving the vector is the
//!   voice output, and each output feeds only its fold addition, whose only user is the rest gate.
//!
//! The mix stays the scalar left fold, in voice order. Lanes past a group's last voice repeat that
//! voice's sources; their results are never committed, mixed or returned.
use crate::plan::{Instruction, Plan, ScalarType};
use crate::Result;
use std::collections::{HashMap, HashSet};

/// `wide` (CL03, experimental) packs eight voices per AVX2 vector instead of four per SSE2 vector. Only
/// `mq_process_v1` uses AVX2; the module's descriptor still says SSE2, so a wide module must not be
/// loaded on a CPU without AVX2. That host/ABI decision is Codex's; until it is made, wide stays an
/// option of the Rust API, unreachable from the command line.
///
/// `probe_depth` (CL03) is set by the build, not by callers: when a kernel's frame passes one page, LLVM would
/// call `__chkstk`, which the build refuses. The build then retries with the stack down to this many bytes below
/// the entry touched one page at a time by inline `test` reads at the function's entry, and LLVM's own probe call
/// turned off.
///
/// `blocks` (CL04) runs per-frame work only on frames whose select needs it. A select that holds a state,
/// `state <- select(c, new, state)`, nested or not, is how the language's `when` blocks lower (D024); work whose every
/// use is the true arm of such selects on one condition goes behind a branch on that condition. `selects` extends
/// that to the true arm of any select (experimental: a data-dependent condition branches unpredictably). `guard_min`
/// is the fewest values a guard must cover to be worth its branch; tests lower it to 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub lanes: bool, pub resident: bool, pub hoist: bool, pub skip: bool, pub wide: bool,
    pub probe_depth: u32, pub blocks: bool, pub selects: bool, pub guard_min: u16,
    /// C163: require a single SSE2 group rooted at the four public output channels.
    pub pack_outputs: bool,
    /// Emit an internal SSE2 dispatcher and both widths in the same module.
    pub guarded_avx2: bool,
}

impl Options {
    pub const ALL: Self = Self { lanes: true, resident: true, hoist: true, skip: true, wide: false, probe_depth: 0, blocks: true, selects: false, guard_min: 12, pack_outputs: false, guarded_avx2: false };
    pub const WIDE: Self = Self { wide: true, ..Self::ALL };
    pub const GUARDED_WIDE: Self = Self { guarded_avx2: true, ..Self::WIDE };
    /// The four CL01/CL02 switches, everything else as in `ALL`.
    pub const fn with(lanes: bool, resident: bool, hoist: bool, skip: bool) -> Self { Self { lanes, resident, hoist, skip, ..Self::ALL } }
    pub fn name(self) -> String {
        let probe = if self.probe_depth > 0 { format!(" probe_depth={}", self.probe_depth) } else { String::new() };
        let blocks = match (self.blocks, self.guard_min) { (false, _) => " blocks=false".to_owned(), (true, 12) => String::new(), (true, n) => format!(" guard_min={n}") };
        let blocks = if self.blocks && self.selects { blocks + " selects=true" } else { blocks };
        let outputs = if self.pack_outputs { " pack_outputs=true" } else { "" };
        let dispatch = if self.guarded_avx2 { " guarded_avx2=true" } else { "" };
        format!("lanes={} resident={} hoist={} skip={} wide={}{probe}{blocks}{outputs}{dispatch}", self.lanes, self.resident, self.hoist, self.skip, self.wide)
    }
    /// Voices per vector.
    pub fn width(self) -> usize { if self.wide { 8 } else { 4 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place { Scalar, Lane { class: usize, lane: usize } }

/// One vector value: lane k computes Plan value `members[k]`; there is one member per lane of the width.
#[derive(Clone, Debug)]
pub struct Class { pub members: Vec<usize>, pub real: usize, pub ty: ScalarType, pub invariant: bool }

/// Operand of a lane class: another class, one scalar value broadcast to every lane, or (CL05) one scalar value per
/// lane, `LanePlan::gathers[g]`: the parent's values a voice group hands its voices one by one (D021).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand { Class(usize), Uniform(usize), Gather(usize) }

/// Value of a skipped class after its vector rests: the lane state's old vector, or zero for the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge { Hold(usize), Zero }

/// A vector whose per-frame classes are skipped when every real lane of `rest` is true.
#[derive(Clone, Debug)]
pub struct Skip { pub rest: usize, pub real: usize, pub classes: Vec<usize>, pub merges: Vec<(usize, Merge)> }

/// What a lane state is written back from: a lane class, or (CL05) one parent value per lane, `LanePlan::gathers[g]`
/// (a voice without a rest clause committing an input it was handed, `heard <- on`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commit { Class(usize), Gather(usize) }

/// State carried in a vector: lane k holds `slots[k]`; `commit` is what it is written back from.
#[derive(Clone, Debug)]
pub struct LaneState { pub slots: Vec<usize>, pub real: usize, pub ty: ScalarType, pub commit: Option<Commit> }

/// A per-frame unit of work in the lane plan: a scalar Plan value or a lane class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item { Scalar(usize), Class(usize) }

/// A guard's condition: a scalar bool (reaching lanes as a broadcast) or a bool lane class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cond { Scalar(usize), Class(usize) }

impl Cond {
    /// The item that computes the condition.
    pub fn item(self) -> Item { match self { Cond::Scalar(s) => Item::Scalar(s), Cond::Class(c) => Item::Class(c) } }
}

/// Where per-frame work is emitted: the frame body, a vector's rest skip (CL02) or a guard (CL04).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Region { Top, Rest(usize), Guard(usize) }

/// CL04: per-frame work that runs only when `cond` is true; for a class condition, when any real lane is.
/// Every use of every item is the true arm of a select on `cond`, or another item of the same condition's work,
/// so on a frame where the condition is false (in every real lane) the work cannot be observed: each select takes
/// its other arm. A condition's work is split into one guard per region it lies in (the frame body, or a vector's
/// rest skip); guards nest when one condition's work contains another's.
#[derive(Clone, Debug)]
pub struct Guard {
    pub cond: Cond,
    pub parent: Region,
    /// Items whose innermost region is this guard.
    pub items: Vec<Item>,
    /// Items of this guard or a guard inside it that are used outside it; their values merge at its end.
    pub boundary: Vec<Item>,
}

#[derive(Clone, Debug)]
pub struct LanePlan {
    pub options: Options,
    pub types: Vec<ScalarType>,
    pub place: Vec<Place>,
    pub invariant: Vec<bool>,
    /// Values the output or a state commit reads, directly or not, and every real lane of a class any of whose lanes
    /// is live. The rest (an unused output of a processor with several, a voice group whose mix nothing reads) cannot
    /// be observed: no word of theirs is stored, and the full MXCSR restore discards their flags. CL05 computes
    /// neither the dead scalars nor the dead classes.
    pub live: Vec<bool>,
    pub classes: Vec<Class>,
    /// Per class, the operands of lane 0's member, as classes or broadcast scalars.
    pub operands: Vec<Vec<Operand>>,
    pub states: Vec<LaneState>,
    /// Slot -> (lane state, lane) for every slot carried in a vector.
    pub lane_slot: HashMap<usize, (usize, usize)>,
    /// Scalar values broadcast into lane classes.
    pub uniforms: HashSet<usize>,
    /// Per `Operand::Gather`, the scalar Plan value lane k reads, one per lane of the width (padding lanes repeat the
    /// last real voice's).
    pub gathers: Vec<Vec<usize>>,
    /// Lane members whose scalar value is needed (mix, scalar users, scalar commits, output).
    pub extracts: HashSet<usize>,
    pub written: Vec<bool>,
    /// Lanes per vector: 4 (SSE2) or 8 (AVX2).
    pub width: usize,
    /// Vectors per tick: each holds up to `width` voices of one group.
    pub vectors: usize,
    pub skips: Vec<Skip>,
    /// Class -> its skip, for every skipped class.
    pub skip_of: HashMap<usize, usize>,
    pub guards: Vec<Guard>,
    /// Innermost region of every per-frame item in a rest skip or a guard; the rest are in the frame body.
    pub region: HashMap<Item, Region>,
    pub remarks: Vec<String>,
}

pub fn operands(instruction: &Instruction) -> Vec<usize> {
    match *instruction {
        Instruction::Neg(a) | Instruction::Not(a) | Instruction::IntNeg(a) | Instruction::ToF32(a) | Instruction::Unary(_, a)
        | Instruction::TableRead { index: a, .. } | Instruction::TableReadWrap { index: a, .. } | Instruction::TableCycle { phase: a, .. } | Instruction::Tap { distance: a, .. } => vec![a],
        Instruction::Binary(_, a, b) | Instruction::Compare(_, a, b) | Instruction::Boolean(_, a, b) | Instruction::Pair(_, a, b)
        | Instruction::IntBinary(_, a, b) | Instruction::IntCompare(_, a, b) | Instruction::TableLerpWrap { index: a, fraction: b, .. } => vec![a, b],
        Instruction::Select(c, a, b) => vec![c, a, b],
        Instruction::Constant(_) | Instruction::BoolConstant(_) | Instruction::IntConstant(_) | Instruction::Input
        | Instruction::InputChannel(_) | Instruction::SampleRate | Instruction::Parameter(_) | Instruction::State(_) => vec![],
    }
}

/// The operation without its operands, constant payloads or storage indices. A table read keeps its table: lanes of
/// one class read the same table (Plan::verify bounds tables to 256, so the id fits).
fn shape(instruction: &Instruction) -> (u8, u8) {
    use Instruction::*;
    match *instruction {
        Constant(_) => (0, 0), Input => (1, 0), SampleRate => (2, 0), Parameter(_) => (3, 0), State(_) => (4, 0),
        Neg(_) => (5, 0), Binary(op, ..) => (6, op as u8), BoolConstant(_) => (7, 0), Compare(op, ..) => (8, op as u8),
        Not(_) => (9, 0), Boolean(op, ..) => (10, op as u8), Select(..) => (11, 0), IntConstant(_) => (12, 0),
        IntNeg(_) => (13, 0), IntBinary(op, ..) => (14, op as u8), IntCompare(op, ..) => (15, op as u8), ToF32(_) => (16, 0),
        TableRead { resource, .. } => (17, resource as u8),
        // CL16: the periodic table operations keep their table too. No lanes route emits a table yet.
        TableReadWrap { resource, .. } => (20, resource as u8),
        TableLerpWrap { resource, .. } => (21, resource as u8),
        TableCycle { resource, .. } => (22, resource as u8),
        // CL13: a ring tap never enters a class (`verify_group` refuses it); input channels do, each lane with the
        // channel its own voice reads.
        Tap { .. } => (18, 0),
        InputChannel(_) => (19, 0),
        // CL18: lanes of one class apply the same operator.
        Unary(op, _) => (23, op as u8),
        Pair(op, ..) => (24, op as u8),
    }
}

/// The dependency cone of `roots`, without the values numbered below `floor` (which it does not enter).
fn closure(plan: &Plan, roots: &[usize], floor: usize) -> HashSet<usize> {
    let mut seen = HashSet::new();
    let mut pending: Vec<usize> = roots.iter().copied().filter(|r| *r >= floor).collect();
    while let Some(value) = pending.pop() {
        if seen.insert(value) { pending.extend(operands(&plan.values[value].instruction).into_iter().filter(|o| *o >= floor)); }
    }
    seen
}

/// One step of an ordered fold: `add = prior + output`, optionally `gate = select(rest, prior, add)`.
#[derive(Clone, Copy, Debug)]
struct Link { output: usize, rest: Option<usize>, add: usize }

/// Candidate voice groups from ordered folds, each with the +0.0 it starts from.
fn folds(plan: &Plan, types: &[ScalarType]) -> Vec<(usize, Vec<Link>)> {
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); plan.values.len()];
    for (i, value) in plan.values.iter().enumerate() {
        for operand in operands(&value.instruction) { users[operand].push(i); }
    }
    let mut groups = Vec::new();
    for (start, value) in plan.values.iter().enumerate() {
        if !matches!(value.instruction, Instruction::Constant(0)) { continue; }
        let mut chain = Vec::new();
        let mut prior = start;
        loop {
            let step = users[prior].iter().copied().filter(|&a| matches!(plan.values[a].instruction,
                Instruction::Binary(crate::plan::Arithmetic::Add, p, o) if p == prior && o != prior && types[o] == ScalarType::F32))
                .find_map(|a| {
                    let Instruction::Binary(_, _, output) = plan.values[a].instruction else { unreachable!() };
                    let gate = users[a].iter().copied().find(|&g| matches!(plan.values[g].instruction,
                        Instruction::Select(c, p, added) if p == prior && added == a && types[c] == ScalarType::Bool));
                    Some(match gate {
                        Some(g) => { let Instruction::Select(c, ..) = plan.values[g].instruction else { unreachable!() }; (g, Link { output, rest: Some(c), add: a }) }
                        None => (a, Link { output, rest: None, add: a }),
                    })
                });
            let Some((next, link)) = step else { break };
            chain.push(link);
            prior = next;
        }
        if chain.len() >= 2 { groups.push((start, chain)); }
    }
    groups
}

/// A verified group before it is merged: classes, their operands, gathers and lane states.
struct Group { classes: Vec<Class>, operands: Vec<Vec<Operand>>, gathers: Vec<Vec<usize>>, states: Vec<LaneState>, voices: usize, length: usize,
    /// Per vector: first class, real lanes, first voice, first lane state, lane states.
    chunks: Vec<(usize, usize, usize, usize, usize)> }

/// Prove one candidate group isomorphic; Err carries the reason it stays scalar.
///
/// A voice is the cone of its output and rest condition, grown by the state commits only it touches. With `floor`
/// above 0 (CL05), values numbered below it belong to the parent and are not entered: the frontend computes every
/// value a voice group hands its voices before the fold's +0.0 start (D021). Any parent value a voice reads is then
/// an operand from outside the lanes: one broadcast value, or one value per lane, gathered. Values outside the cones
/// are scalar code either way, so the floor changes only what is proved isomorphic, never what is computed.
fn verify_group(plan: &Plan, types: &[ScalarType], invariant: &[bool], mut roots: Vec<Vec<usize>>, width: usize, floor: usize) -> std::result::Result<Group, String> {
    let voices = roots.len();
    let mut readers: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, value) in plan.values.iter().enumerate() {
        if let Instruction::State(slot) = value.instruction { readers.entry(slot).or_default().push(i); }
    }
    // Grow each voice by the commits only it touches, until nothing changes.
    let (slices, uniform) = loop {
        let slices: Vec<HashSet<usize>> = roots.iter().map(|r| closure(plan, r, floor)).collect();
        let mut count: HashMap<usize, usize> = HashMap::new();
        for slice in &slices { for value in slice { *count.entry(*value).or_default() += 1; } }
        if let Some((value, n)) = count.iter().filter(|(_, n)| **n > 1 && **n < voices).min() {
            return Err(format!("v{value} is shared by {n} of {voices} voices"));
        }
        let uniform: HashSet<usize> = count.into_iter().filter(|(_, n)| *n == voices).map(|(v, _)| v).collect();
        let mut changed = false;
        for (slot, value) in &plan.writes {
            if roots.iter().any(|r| r.contains(value)) { continue; }
            let cone = closure(plan, &[*value], floor);
            let touched: Vec<usize> = (0..voices).filter(|&k| {
                let own = |v: &usize| slices[k].contains(v) && !uniform.contains(v);
                readers.get(slot).is_some_and(|r| r.iter().any(own)) || cone.iter().any(own)
            }).collect();
            if touched.len() == 1 { roots[touched[0]].push(*value); changed = true; }
        }
        if !changed { break (slices, uniform); }
    };
    let lists: Vec<Vec<usize>> = slices.iter().map(|s| {
        let mut list: Vec<usize> = s.iter().copied().filter(|v| !uniform.contains(v)).collect();
        list.sort_unstable(); list
    }).collect();
    let length = lists[0].len();
    if lists.iter().all(Vec::is_empty) { return Err("the voices share every value; nothing to pack".into()); }
    if length == 0 || lists.iter().any(|l| l.len() != length) {
        return Err(format!("voice slices differ in size: {:?}", lists.iter().map(Vec::len).collect::<Vec<_>>()));
    }
    let position: Vec<HashMap<usize, usize>> = lists.iter().map(|l| l.iter().enumerate().map(|(j, v)| (*v, j)).collect()).collect();
    // Per position: each operand is the same position in every voice, or a scalar value from outside the voices:
    // one shared by every voice, or one per voice (gathered; `voice_gathers` holds it per voice of the candidate).
    let outside = |o: &usize| *o < floor || uniform.contains(o);
    let mut voice_gathers: Vec<Vec<usize>> = Vec::new();
    let mut kinds: Vec<Vec<Operand>> = Vec::with_capacity(length);
    for j in 0..length {
        let members: Vec<usize> = lists.iter().map(|l| l[j]).collect();
        let first = &plan.values[members[0]].instruction;
        // CL13: a ring tap reads memory at an index computed per frame; SSE2 has no gather, so it stays scalar.
        if matches!(first, Instruction::Tap { .. }) { return Err(format!("v{} is a ring delay tap, which stays scalar", members[0])); }
        // Voices may differ in rate (CL05): a voice handed a constant beside one handed a per-frame value. Such a class
        // runs per frame; `settle` then makes every value that reads it per frame too.
        for &m in &members[1..] {
            if shape(&plan.values[m].instruction) != shape(first) || types[m] != types[members[0]] {
                return Err(format!("v{} and v{m} differ in operation or type", members[0]));
            }
        }
        let mut row = Vec::new();
        for p in 0..operands(first).len() {
            let at: Vec<usize> = members.iter().map(|&m| operands(&plan.values[m].instruction)[p]).collect();
            if at.iter().all(outside) {
                if at.iter().all(|o| *o == at[0]) { row.push(Operand::Uniform(at[0])); }
                // Per-segment setup runs in Plan order with a class at its first member, so every gathered value must
                // come before all of them. Values below the fold's start always do; a hand-written sum may not.
                else if at.iter().all(|o| members.iter().all(|m| o < m)) { row.push(Operand::Gather(voice_gathers.len())); voice_gathers.push(at); }
                else { return Err(format!("v{} operand {p} gathers a value computed after the class begins", members[0])); }
            } else {
                let positions: Vec<Option<usize>> = at.iter().enumerate().map(|(k, o)| position[k].get(o).copied()).collect();
                match positions[0] {
                    Some(q) if positions.iter().all(|x| *x == Some(q)) => row.push(Operand::Class(q)),
                    _ => return Err(format!("v{} operand {p} is not lane-aligned", members[0])),
                }
            }
        }
        kinds.push(row);
    }
    let state_types = plan.persistent_types()?;
    let mut classes = Vec::new();
    let mut operand_rows = Vec::new();
    let mut gathers: Vec<Vec<usize>> = Vec::new();
    let mut states: Vec<LaneState> = Vec::new();
    let mut chunks = Vec::new();
    // Chunk into vectors; a lone last voice stays scalar.
    let mut chunk = 0;
    while chunk * width + 1 < voices {
        let base = chunk * width;
        let real = (voices - base).min(width);
        let first = classes.len();
        let first_state = states.len();
        for j in 0..length {
            let members: Vec<usize> = (0..width).map(|lane| lists[base + lane.min(real - 1)][j]).collect();
            let (ty, rate) = (types[members[0]], members.iter().all(|m| invariant[*m]));
            classes.push(Class { members, real, ty, invariant: rate });
            let mut row = Vec::with_capacity(kinds[j].len());
            for o in &kinds[j] {
                row.push(match *o {
                    Operand::Class(q) => Operand::Class(first + q),
                    Operand::Gather(g) => {
                        gathers.push((0..width).map(|lane| voice_gathers[g][base + lane.min(real - 1)]).collect());
                        Operand::Gather(gathers.len() - 1)
                    }
                    u => u,
                });
            }
            operand_rows.push(row);
        }
        // Lane state: tuples read by state classes, then write-only slots ranked per lane.
        let mut tuples: Vec<Vec<usize>> = Vec::new();
        for j in 0..length {
            let slots: Vec<usize> = (0..real).filter_map(|lane| match plan.values[lists[base + lane][j]].instruction {
                Instruction::State(s) => Some(s), _ => None }).collect();
            if !slots.is_empty() && !tuples.contains(&slots) { tuples.push(slots); }
        }
        let mut write_only: Vec<Vec<Vec<usize>>> = vec![vec![Vec::new(); real]; length];
        for (slot, value) in &plan.writes {
            if tuples.iter().any(|t| t.contains(slot)) { continue; }
            if let Some(lane) = (0..real).find(|&lane| position[base + lane].contains_key(value)) {
                write_only[position[base + lane][value]][lane].push(*slot);
            }
        }
        for lanes in write_only.iter_mut().filter(|w| w.iter().any(|s| !s.is_empty())) {
            if lanes.iter().any(|w| w.len() != lanes[0].len()) { return Err("write-only lane state differs across voices".into()); }
            for w in lanes.iter_mut() { w.sort_unstable(); }
            for rank in 0..lanes[0].len() { tuples.push(lanes.iter().map(|w| w[rank]).collect()); }
        }
        for slots in &tuples {
            let mut seen = HashSet::new();
            if !slots.iter().all(|s| seen.insert(*s)) { return Err(format!("lane state reads one slot twice: {slots:?}")); }
            let commits: Vec<Option<usize>> = slots.iter().map(|s| plan.writes.iter().find(|(w, _)| w == s).map(|(_, v)| *v)).collect();
            let commit = if commits.iter().all(Option::is_none) { None }
                else if commits.iter().all(|c| c.is_some_and(|v| outside(&v))) {
                    // Every lane writes back a value from outside the voices: one per lane, gathered (CL05).
                    gathers.push((0..width).map(|lane| commits[lane.min(real - 1)].unwrap()).collect());
                    Some(Commit::Gather(gathers.len() - 1))
                } else {
                    let found: Vec<Option<usize>> = commits.iter().enumerate()
                        .map(|(lane, c)| c.and_then(|v| position[base + lane].get(&v).map(|j| first + j))).collect();
                    match found[0] {
                        Some(c) if found.iter().all(|f| *f == Some(c)) => Some(Commit::Class(c)),
                        _ => return Err(format!("lane state {slots:?} is not committed from one lane class")),
                    }
                };
            if slots.iter().any(|s| state_types[*s] != state_types[slots[0]]) { return Err(format!("lane state {slots:?} mixes types")); }
            let padded: Vec<usize> = (0..width).map(|lane| slots[lane.min(real - 1)]).collect();
            states.push(LaneState { slots: padded, real, ty: state_types[slots[0]], commit });
        }
        chunks.push((first, real, base, first_state, states.len() - first_state));
        chunk += 1;
    }
    Ok(Group { classes, operands: operand_rows, gathers, states, voices, length, chunks })
}

/// Whether a value may run once per segment, given its operands' rates. Literals always; the rest only when hoisting,
/// and held state only when resident.
fn rate(instruction: &Instruction, options: Options, written: &[bool], invariant: &[bool]) -> bool {
    match *instruction {
        Instruction::Constant(_) | Instruction::BoolConstant(_) | Instruction::IntConstant(_) => true,
        Instruction::Parameter(_) | Instruction::SampleRate => options.hoist,
        Instruction::Input | Instruction::InputChannel(_) => false,
        // CL13: a tap reads its ring as the ring stands this frame, whatever its distance depends on.
        Instruction::Tap { .. } => false,
        Instruction::State(slot) => options.hoist && options.resident && !written[slot],
        ref other => options.hoist && operands(other).iter().all(|&a| invariant[a]),
    }
}

/// CL05: a class runs per segment only when every member may. A class of voices that differ in rate runs per frame,
/// so its members do, and so does every value that reads one. Rates only fall, so this ends.
fn settle(plan: &Plan, lane: &mut LanePlan) {
    loop {
        let mut changed = false;
        for (i, value) in plan.values.iter().enumerate() {
            if lane.invariant[i] && !rate(&value.instruction, lane.options, &lane.written, &lane.invariant) { lane.invariant[i] = false; changed = true; }
        }
        let (classes, invariant) = (&mut lane.classes, &mut lane.invariant);
        for class in classes.iter_mut() {
            if class.invariant && !class.members.iter().all(|m| invariant[*m]) { class.invariant = false; changed = true; }
            if class.invariant { continue; }
            for m in &class.members { if invariant[*m] { invariant[*m] = false; changed = true; } }
        }
        if !changed { break; }
    }
}

/// Every value a frame hands to its output buffers: the Plan's one output, or each channel's (CL13).
pub fn outputs(plan: &Plan) -> Vec<usize> {
    plan.channels.as_ref().map_or_else(|| vec![plan.output], |channels| channels.outputs.clone())
}

/// Every value a frame stores into a ring delay (CL13).
pub fn ring_writes(plan: &Plan) -> Vec<usize> { plan.delays.iter().filter_map(|delay| delay.write).collect() }

fn pack_public_outputs(plan: &Plan, result: &mut LanePlan) -> Result<()> {
    let channels = plan.channels.as_ref().filter(|channels| channels.inputs == 4 && channels.outputs.len() == 4)
        .ok_or("packed output lanes require four inputs and four outputs")?;
    if result.width != 4 || !result.options.lanes || result.options.probe_depth != 0 {
        return Err("packed output lanes require SSE2 lanes without a stack probe".into());
    }
    if !plan.state_initial.is_empty() || !plan.writes.is_empty() || !plan.parameter_initial.is_empty()
        || !plan.delays.is_empty() || !plan.tables.is_empty()
    {
        return Err("packed output lanes require stateless, parameter-free arithmetic without delays or tables".into());
    }
    if plan.values.iter().enumerate().any(|(i, value)| result.live[i] && !matches!(value.instruction,
        Instruction::InputChannel(_) | Instruction::Constant(_) | Instruction::Neg(_) |
        Instruction::Binary(..) | Instruction::Compare(..) | Instruction::Select(..)))
    {
        return Err("packed output lanes require float constants, channel reads, arithmetic, comparisons and selects".into());
    }
    // Output order defines lane order. The existing shape and operand proof checks each
    // dependency position without introducing a fold or changing the output roots.
    let roots = channels.outputs.iter().map(|root| vec![*root]).collect();
    let group = verify_group(plan, &result.types, &result.invariant, roots, 4, 0)
        .map_err(|reason| format!("cannot pack four output lanes: {reason}"))?;
    if !group.classes.iter().any(|class| !class.invariant
        && matches!(plan.values[class.members[0]].instruction, Instruction::Binary(..)))
    {
        return Err("packed output lanes require per-frame float arithmetic".into());
    }
    for (class, item) in group.classes.iter().enumerate() {
        for (lane, &value) in item.members.iter().enumerate() {
            result.place[value] = Place::Lane { class, lane };
        }
    }
    result.remarks.push(format!("packed outputs: four channels, {} classes", group.classes.len()));
    result.vectors = 1;
    result.classes = group.classes;
    result.operands = group.operands;
    result.gathers = group.gathers;
    Ok(())
}

pub fn plan(plan: &Plan, options: Options) -> Result<LanePlan> {
    // CL08 refused ring delays and CL10 multichannel Plans here. CL13 plans both: every output channel and every
    // ring write is a root, a use no guard may skip, and a scalar the kernel needs; a tap is a per-frame scalar. A
    // completion observation reads values the planner may otherwise find dead, and is still refused.
    crate::completion::require_none(plan)?;
    let types = plan.value_types()?;
    let mut written = vec![false; plan.state_initial.len()];
    for (slot, _) in &plan.writes { written[*slot] = true; }
    let mut invariant = vec![false; plan.values.len()];
    for (i, value) in plan.values.iter().enumerate() { invariant[i] = rate(&value.instruction, options, &written, &invariant); }
    let width = options.width();
    let roots: Vec<usize> = outputs(plan).into_iter().chain(plan.writes.iter().map(|(_, v)| *v)).chain(ring_writes(plan)).collect();
    let observed = closure(plan, &roots, 0);
    let live = (0..plan.values.len()).map(|i| observed.contains(&i)).collect();
    let mut result = LanePlan { options, types, place: vec![Place::Scalar; plan.values.len()], invariant, live,
        classes: Vec::new(), operands: Vec::new(), states: Vec::new(), lane_slot: HashMap::new(),
        uniforms: HashSet::new(), gathers: Vec::new(), extracts: HashSet::new(), written, width, vectors: 0, skips: Vec::new(), skip_of: HashMap::new(),
        guards: Vec::new(), region: HashMap::new(), remarks: Vec::new() };
    // Per vector, for the skip check: its fold links, first class, real lanes and lane-state range.
    let mut vectors: Vec<(Vec<Link>, std::ops::Range<usize>, usize, std::ops::Range<usize>)> = Vec::new();
    if options.pack_outputs {
        pack_public_outputs(plan, &mut result)?;
    } else if options.lanes {
        for (start, full) in folds(plan, &result.types) {
            let head = format!("fold of {} voices ending at v{}", full.len(), full[full.len() - 1].output);
            // Parent code can extend a fold (`v() + x`): try the whole fold, then the gated prefix, then shorter prefixes.
            let gated = full.iter().take_while(|l| l.rest.is_some()).count();
            let mut lengths = vec![full.len()];
            if gated >= 2 && gated < full.len() { lengths.push(gated); }
            lengths.extend((2..full.len()).rev().filter(|n| *n != gated));
            // Each length first with the parent's values below the fold's start (a voice group's numbering, D021),
            // then with whole cones (sums written by hand, whose voices may come before their +0.0).
            let attempt = |n: usize| {
                let roots = || full[..n].iter().map(|link| std::iter::once(link.output).chain(link.rest).collect()).collect();
                verify_group(plan, &result.types, &result.invariant, roots(), width, start)
                .or_else(|parent| if start == 0 { Err(parent) } else {
                    verify_group(plan, &result.types, &result.invariant, roots(), width, 0)
                        .map_err(|whole| format!("{parent} (above v{start}); {whole} (whole cones)"))
                })
            };
            let mut first_reason = None;
            let Some((candidate, group)) = lengths.into_iter().find_map(|n| match attempt(n) {
                Ok(group) => Some((full[..n].to_vec(), group)),
                Err(reason) => { first_reason.get_or_insert(reason); None }
            }) else {
                result.remarks.push(format!("scalar: {head}: {}", first_reason.unwrap_or_default()));
                continue;
            };
            let head = if candidate.len() == full.len() { head } else {
                format!("first {} links of a {head} ({})", candidate.len(), first_reason.unwrap_or_default())
            };
            let taken = group.classes.iter().any(|c| c.members[..c.real].iter().any(|m| result.place[*m] != Place::Scalar))
                || group.states.iter().any(|s| s.slots[..s.real].iter().any(|slot| result.lane_slot.contains_key(slot)));
            let mut slots = HashSet::new();
            let overlapping = group.states.iter().any(|s| s.slots[..s.real].iter().any(|slot| !slots.insert(*slot)));
            if taken || overlapping { result.remarks.push(format!("scalar: {head}: values or slots already in another lane state")); continue; }
            let (offset, state_offset, gather_offset) = (result.classes.len(), result.states.len(), result.gathers.len());
            for (first, real, base, first_state, count) in &group.chunks {
                vectors.push((candidate[*base..*base + *real].to_vec(), offset + first..offset + first + group.length, *real,
                    state_offset + first_state..state_offset + first_state + count));
            }
            for (c, class) in group.classes.iter().enumerate() {
                for (lane, member) in class.members[..class.real].iter().enumerate() {
                    result.place[*member] = Place::Lane { class: offset + c, lane };
                }
            }
            for state in &group.states {
                let id = result.states.len();
                for (lane, slot) in state.slots[..state.real].iter().enumerate() { result.lane_slot.insert(*slot, (id, lane)); }
                let commit = state.commit.map(|c| match c { Commit::Class(c) => Commit::Class(c + offset), Commit::Gather(g) => Commit::Gather(g + gather_offset) });
                result.states.push(LaneState { commit, ..state.clone() });
            }
            result.operands.extend(group.operands.into_iter().map(|row| row.into_iter().map(|o| match o {
                Operand::Class(c) => Operand::Class(c + offset), Operand::Gather(g) => Operand::Gather(g + gather_offset),
                u => u }).collect::<Vec<_>>()));
            result.gathers.extend(group.gathers);
            let vectors = group.classes.len() / group.length;
            result.vectors += vectors;
            result.remarks.push(format!("lanes: {head}: {} voices in {vectors} vector(s) of {width}, {} classes per vector, {} lane states",
                group.voices, group.length, group.states.len()));
            result.classes.extend(group.classes);
        }
    } else {
        result.remarks.push("lanes disabled".into());
    }
    // A class is computed whole: it is live when any real lane is, and then every real lane is, with all it reads.
    // A class with no live lane (a voice group whose mix nothing reads) is not computed (CL05 review, M1).
    loop {
        let grow: Vec<usize> = result.classes.iter().map(|class| &class.members[..class.real])
            .filter(|real| real.iter().any(|m| result.live[*m]))
            .flat_map(|real| real.iter().copied().filter(|m| !result.live[*m])).collect();
        if grow.is_empty() { break; }
        for v in closure(plan, &grow, 0) { result.live[v] = true; }
    }
    settle(plan, &mut result);
    // Broadcasts and gathered values that a computed class reads, or a lane state is written back from.
    let (mut uniforms, mut gathered) = (HashSet::new(), Vec::new());
    for (_, row) in result.operands.iter().enumerate().filter(|(c, _)| result.class_live(*c)) {
        for operand in row {
            match *operand { Operand::Uniform(u) => { uniforms.insert(u); } Operand::Gather(g) => gathered.push(g), Operand::Class(_) => {} }
        }
    }
    result.uniforms = uniforms;
    gathered.extend(result.states.iter().filter_map(|s| match s.commit { Some(Commit::Gather(g)) => Some(g), _ => None }));
    let lane = |v: usize, place: &[Place]| place[v] != Place::Scalar;
    for (i, value) in plan.values.iter().enumerate() {
        if lane(i, &result.place) || !result.live[i] { continue; }
        for operand in operands(&value.instruction) { if lane(operand, &result.place) { result.extracts.insert(operand); } }
    }
    for (slot, value) in &plan.writes {
        if !result.lane_slot.contains_key(slot) && lane(*value, &result.place) { result.extracts.insert(*value); }
    }
    for u in result.uniforms.clone() { if lane(u, &result.place) { result.extracts.insert(u); } }
    for g in gathered { for v in result.gathers[g].clone() { if lane(v, &result.place) { result.extracts.insert(v); } } }
    for v in outputs(plan).into_iter().chain(ring_writes(plan)) { if lane(v, &result.place) { result.extracts.insert(v); } }
    if options.lanes && options.skip && options.resident {
        // Dead values are not computed, so they use nothing.
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); plan.values.len()];
        for (i, value) in plan.values.iter().enumerate().filter(|(i, _)| result.live[*i]) { for o in operands(&value.instruction) { users[o].push(i); } }
        for (links, range, real, states) in vectors {
            let first = range.start;
            match skip(plan, &result, &users, &links, range, real, states) {
                Ok(skip) => {
                    let id = result.skips.len();
                    for c in &skip.classes { result.skip_of.insert(*c, id); }
                    result.remarks.push(format!("skip: vector of classes {first}.. rests on class {}; {} classes skipped, {} merged", skip.rest, skip.classes.len(), skip.merges.len()));
                    result.skips.push(skip);
                }
                Err(reason) => result.remarks.push(format!("no skip: vector of classes {first}..: {reason}")),
            }
        }
    } else if options.lanes {
        result.remarks.push("skip disabled (needs skip and resident)".into());
    }
    for (c, class) in result.classes.iter().enumerate() {
        if class.members[..class.real].iter().any(|m| result.place[*m] != (Place::Lane { class: c, lane: class.members[..class.real].iter().position(|x| x == m).unwrap() })) {
            return Err(format!("internal lane plan error: class {c} placement"));
        }
    }
    for (c, k) in &result.skip_of { result.region.insert(Item::Class(*c), Region::Rest(*k)); }
    if options.blocks { crate::guards::plan(plan, &mut result); } else { result.remarks.push("blocks disabled".into()); }
    let scalar = |v: usize| result.place[v] == Place::Scalar && result.live[v];
    let setup = (0..plan.values.len()).filter(|v| scalar(*v) && result.invariant[*v]).count();
    let looped = (0..plan.values.len()).filter(|v| scalar(*v) && !result.invariant[*v]).count();
    let dead = (0..result.classes.len()).filter(|c| !result.class_live(*c)).count();
    result.remarks.push(format!("{}: {} scalar values per segment, {} scalar values per frame, {} lane classes ({} per segment, {dead} not computed), {} lane states, {} extracts, {} broadcasts, {} gathers",
        options.name(), setup, looped, result.classes.len(), result.classes.iter().filter(|c| c.invariant).count(),
        result.states.len(), result.extracts.len(), result.uniforms.len(), result.gathers.len()));
    Ok(result)
}

/// Prove that skipping one vector's non-rest work changes nothing when every real lane rests.
fn skip(plan: &Plan, lane: &LanePlan, users: &[Vec<usize>], links: &[Link], range: std::ops::Range<usize>, real: usize, states: std::ops::Range<usize>) -> std::result::Result<Skip, String> {
    let class_at = |v: usize, k: usize| match lane.place[v] { Place::Lane { class, lane: l } if l == k && range.contains(&class) => Some(class), _ => None };
    let same = |values: Vec<Option<usize>>| match values[0] { Some(c) if values.iter().all(|v| *v == Some(c)) => Some(c), _ => None };
    if links.len() != real || links.iter().any(|l| l.rest.is_none()) { return Err("no rest gate".into()); }
    let rest = same(links.iter().enumerate().map(|(k, l)| class_at(l.rest.unwrap(), k)).collect()).ok_or("rest is not one class of this vector")?;
    let output = same(links.iter().enumerate().map(|(k, l)| class_at(l.output, k)).collect()).ok_or("output is not one class of this vector")?;
    for link in links {
        let gate = users[link.add].as_slice();
        if gate.len() != 1 || !matches!(plan.values[gate[0]].instruction, Instruction::Select(c, _, a) if Some(c) == link.rest && a == link.add) {
            return Err(format!("fold addition v{} has users besides its rest gate", link.add));
        }
        let outside: Vec<usize> = users[link.output].iter().copied()
            .filter(|u| !matches!(lane.place[*u], Place::Lane { class, .. } if range.contains(&class))).collect();
        if outside != [link.add] || outputs(plan).contains(&link.output) || lane.uniforms.contains(&link.output)
            || plan.writes.iter().any(|(_, v)| *v == link.output) || ring_writes(plan).contains(&link.output) {
            return Err(format!("voice output v{} is used besides its fold addition", link.output));
        }
    }
    // The rest cone is computed before the test; everything else per frame may be skipped.
    let mut cone = HashSet::new();
    let mut pending = vec![rest];
    while let Some(c) = pending.pop() {
        if cone.insert(c) { pending.extend(lane.operands[c].iter().filter_map(|o| match o { Operand::Class(q) => Some(*q), _ => None })); }
    }
    let skipped: Vec<usize> = range.clone().filter(|c| !cone.contains(c) && !lane.classes[*c].invariant).collect();
    let skipped_set: HashSet<usize> = skipped.iter().copied().collect();
    for c in &skipped {
        let class = &lane.classes[*c];
        if *c != output && class.members[..class.real].iter().any(|m| lane.extracts.contains(m)) {
            return Err(format!("class {c} is used outside its vector"));
        }
    }
    let mut merges = Vec::new();
    for id in states {
        let commit = match lane.states[id].commit {
            None => continue,
            Some(Commit::Class(c)) => c,
            // A state written from outside the vector is written whether or not its lanes rest.
            Some(Commit::Gather(_)) => return Err(format!("lane state {id} is committed from outside the vector")),
        };
        if !skipped_set.contains(&commit) { continue; }
        let held = matches!(plan.values[lane.classes[commit].members[0]].instruction, Instruction::Select(..))
            && lane.operands[commit][0] == Operand::Class(rest)
            && matches!(lane.operands[commit][1], Operand::Class(s) if matches!(plan.values[lane.classes[s].members[0]].instruction,
                Instruction::State(slot) if lane.lane_slot.get(&slot).map(|x| x.0) == Some(id)));
        if !held { return Err(format!("lane state {id} is not committed as select(rest, old, new)")); }
        if commit == output { return Err("the output class is also a state commit".into()); }
        merges.push((commit, Merge::Hold(id)));
    }
    if skipped_set.contains(&output) { merges.push((output, Merge::Zero)); }
    Ok(Skip { rest, real, classes: skipped, merges })
}

impl LanePlan {
    pub fn dump(&self) -> String {
        let mut text = String::new();
        for remark in &self.remarks { text.push_str(remark); text.push('\n'); }
        for (c, class) in self.classes.iter().enumerate() {
            text.push_str(&format!("class {c}: {:?} real={} {:?} {} operands {:?}\n", class.members, class.real, class.ty,
                if class.invariant { "segment" } else { "frame" }, self.operands[c]));
        }
        for (g, values) in self.gathers.iter().enumerate() {
            text.push_str(&format!("gather {g}: {values:?}\n"));
        }
        for (s, state) in self.states.iter().enumerate() {
            text.push_str(&format!("lane state {s}: slots {:?} real={} {:?} commit {:?}\n", state.slots, state.real, state.ty, state.commit));
        }
        for (g, guard) in self.guards.iter().enumerate() {
            text.push_str(&format!("guard {g}: on {:?} in {:?}, items {:?}, merged {:?}\n", guard.cond, guard.parent, guard.items, guard.boundary));
        }
        text
    }

    /// The region enclosing `region`; the frame body has none.
    pub fn parent(&self, region: Region) -> Option<Region> {
        match region { Region::Top => None, Region::Rest(_) => Some(Region::Top), Region::Guard(g) => Some(self.guards[g].parent) }
    }

    /// Innermost region of a per-frame item.
    pub fn region_of(&self, item: Item) -> Region { self.region.get(&item).copied().unwrap_or(Region::Top) }

    /// Guards anywhere inside `region`, not counting `region` itself.
    pub fn nested_guards(&self, region: Region) -> Vec<usize> {
        (0..self.guards.len()).filter(|h| {
            let mut r = Region::Guard(*h);
            loop { match self.parent(r) { Some(p) if p == region => return true, Some(p) => r = p, None => return false } }
        }).collect()
    }

    /// The conditions of the guards inside `region`. Each guard branches on its condition inside the region, so a
    /// region reads them as it reads its own items' operands: at every enclosing level the condition is scheduled
    /// first, wherever it lies in Plan order (CL04 review, B1).
    pub fn nested_conditions(&self, region: Region) -> Vec<Item> {
        self.nested_guards(region).into_iter().map(|h| self.guards[h].cond.item()).collect()
    }

    /// The unit at `level` that holds `item`: the item itself, or the child region of `level` it lies in.
    /// None when `item` lies outside `level` (it is computed before `level` begins).
    pub fn lift(&self, item: Item, level: Region) -> Option<Unit> {
        let mut region = self.region_of(item);
        if region == level { return Some(Unit::Item(item)); }
        loop {
            let parent = self.parent(region)?;
            if parent == level { return Some(Unit::Region(region)); }
            region = parent;
        }
    }

    /// The per-frame item computing Plan value `v`; None for per-segment values.
    pub fn item_of(&self, v: usize) -> Option<Item> {
        match self.place[v] {
            Place::Scalar => (!self.invariant[v]).then_some(Item::Scalar(v)),
            Place::Lane { class, .. } => (!self.classes[class].invariant).then_some(Item::Class(class)),
        }
    }

    /// Whether class `c` is computed: its lanes are all live or all dead (see `live`).
    pub fn class_live(&self, c: usize) -> bool { self.live[self.classes[c].members[0]] }

    /// The per-frame items a class operand reads: the class, the broadcast value, or every lane's gathered value.
    pub fn operand_items(&self, o: Operand) -> Vec<Item> {
        match o {
            Operand::Class(q) => (!self.classes[q].invariant).then_some(Item::Class(q)).into_iter().collect(),
            Operand::Uniform(u) => self.item_of(u).into_iter().collect(),
            Operand::Gather(g) => {
                let mut items: Vec<Item> = self.gathers[g].iter().filter_map(|v| self.item_of(*v)).collect();
                items.sort_unstable();
                items.dedup();
                items
            }
        }
    }

    /// Per-frame items an item reads: its operands', class operands and broadcasts included.
    pub fn item_operands(&self, plan: &Plan, item: Item) -> Vec<Item> {
        match item {
            Item::Scalar(i) => operands(&plan.values[i].instruction).into_iter().filter_map(|o| self.item_of(o)).collect(),
            Item::Class(c) => self.operands[c].iter().flat_map(|o| self.operand_items(*o)).collect(),
        }
    }

    /// Units scheduled directly at `level`, with each one's priority key (its earliest Plan value) and the units at
    /// the same level it depends on. At the frame body and in rest skips without guards the order matches CL02's.
    pub fn level_units(&self, plan: &Plan, level: Region) -> Vec<(usize, Unit, Vec<usize>)> {
        let first = |c: usize| *self.classes[c].members[..self.classes[c].real].iter().min().unwrap();
        let key_of = |item: Item| match item { Item::Scalar(i) => i, Item::Class(c) => first(c) };
        let mut units: Vec<(usize, Unit)> = Vec::new();
        let mut members: Vec<Vec<Item>> = Vec::new();
        let subtree = |region: Region| -> Vec<Item> {
            let mut items: Vec<Item> = self.region.iter().filter(|(_, r)| {
                let mut r = **r;
                loop { if r == region { return true; } match self.parent(r) { Some(p) => r = p, None => return false } }
            }).map(|(i, _)| *i).collect();
            items.sort_unstable();
            items
        };
        if level == Region::Top {
            for (k, skip) in self.skips.iter().enumerate() {
                let key = skip.classes.iter().map(|c| first(*c)).min().unwrap_or(usize::MAX).min(first(skip.rest));
                let mut inside = subtree(Region::Rest(k));
                inside.push(Item::Class(skip.rest));
                inside.extend(self.nested_conditions(Region::Rest(k)));
                units.push((key, Unit::Region(Region::Rest(k)))); members.push(inside);
            }
        }
        for (g, guard) in self.guards.iter().enumerate().filter(|(_, g)| g.parent == level) {
            let inside = subtree(Region::Guard(g));
            let key = inside.iter().map(|i| key_of(*i)).min().unwrap_or(usize::MAX);
            let mut reads = inside.clone();
            reads.push(guard.cond.item());
            reads.extend(self.nested_conditions(Region::Guard(g)));
            units.push((key, Unit::Region(Region::Guard(g)))); members.push(reads);
        }
        for c in 0..self.classes.len() {
            if !self.classes[c].invariant && self.class_live(c) && self.region_of(Item::Class(c)) == level { units.push((first(c), Unit::Item(Item::Class(c)))); members.push(vec![Item::Class(c)]); }
        }
        for i in 0..plan.values.len() {
            if self.place[i] == Place::Scalar && !self.invariant[i] && self.live[i] && self.region_of(Item::Scalar(i)) == level {
                units.push((i, Unit::Item(Item::Scalar(i)))); members.push(vec![Item::Scalar(i)]);
            }
        }
        let index: HashMap<Unit, usize> = units.iter().enumerate().map(|(u, (_, unit))| (*unit, u)).collect();
        units.iter().enumerate().map(|(u, (key, unit))| {
            let mut deps = Vec::new();
            for item in &members[u] {
                // A region's own items are its reads too (a guard's condition, a skip's rest test); lift each one.
                let reads = match (unit, item) {
                    (Unit::Region(_), i) if self.lift(*i, level) != Some(*unit) => vec![*i],
                    _ => self.item_operands(plan, *item),
                };
                for read in reads {
                    if let Some(d) = self.lift(read, level).and_then(|d| index.get(&d)) { if *d != u { deps.push(*d); } }
                }
            }
            deps.sort_unstable(); deps.dedup();
            (*key, *unit, deps)
        }).collect()
    }
}

/// A unit of scheduling at one level: an item, or a region nested in that level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit { Item(Item), Region(Region) }
