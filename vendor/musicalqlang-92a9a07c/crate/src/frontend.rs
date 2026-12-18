use crate::ir::{
    binary_type, collapsed_step, fold_node, range_problem, step_constants, steps_problem,
    unary_type, CompletionObservation, Delay, Node, Op, Output, ParamInfo, Program, Rate, Slot,
    SampleAddress, SampleBankShape, ScratchSlot, ScratchWrite, TableResource, Type, Value, Voice,
    VoiceGroup, Write, MAX_CHANNELS, MAX_DELAYS, MAX_EXACT_STATE_BYTES, MAX_NODES, ROUNDING,
};
use crate::syntax::{
    parse_builtins, Ast, Count, Expr, ExprKind, Field, Function, Given, Processor, Statement,
    StatementKind, BUILTINS, COUNT_HOLDS, INTRINSICS, MAX_ARRAY, MAX_PORTS, SELECTORS,
};
use crate::{Error, Result, Span};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

const MATH: &str = concat!(include_str!("math.aud"), "\n", include_str!("log2.aud"));

#[cfg(test)]
#[path = "frontend_guards_tests.rs"]
mod guards_tests;

fn builtins() -> Result<&'static Ast> {
    static AST: OnceLock<Result<Ast>> = OnceLock::new();
    AST.get_or_init(|| {
        parse_builtins(MATH).map_err(|e| {
            Error::new(
                Span::default(),
                format!(
                    "internal error: the built-in math source does not parse: {}",
                    e.message
                ),
            )
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

#[derive(Default, Clone)]
struct Scope {
    values: HashMap<String, usize>,
    states: HashMap<String, usize>,
    delays: HashMap<String, usize>,
    sample_lanes: HashMap<String, u32>,
    scratch: HashMap<String, usize>,
    children: HashMap<String, String>,
    arrays: HashMap<String, (String, u32)>,
    indices: HashMap<String, i32>,
    locals: HashMap<String, Option<usize>>,
    groups: HashMap<String, (String, u32)>,
    called: HashSet<String>,
    reserved: HashSet<String>,
    gone: HashSet<String>,
    bound: Vec<String>,
    owner: String,
    when: usize,
}

struct Definitions<'a> {
    constants: HashMap<String, Value>,
    tables: Vec<TableResource>,
    none: HashMap<String, Value>,
    functions: HashMap<&'a str, &'a Function>,
    processors: HashMap<&'a str, &'a Processor>,
    collapsed: RefCell<HashMap<(u32, u32, u32), Option<(u32, f32)>>>,
}

enum Rest<'a> {
    Pending(Box<Scope>, &'a Expr),
    Lowered(usize),
}

struct VoiceContext {
    group: String,
    member: String,
    position: (u32, u32),
    index: Option<usize>,
    shared: HashMap<String, usize>,
    notes: Vec<usize>,
    root: bool,
    rest: Option<usize>,
    completion: Option<CompletionObservation>,
}

struct Lower<'a> {
    voice: Option<VoiceContext>,
    site: Option<Span>,
    defs: &'a Definitions<'a>,
    program: Program,
    constants: &'a HashMap<String, Value>,
    functions: Vec<String>,
    in_function_loop: bool,
    processors: Vec<String>,
    depth: usize,
    work: usize,
    placeholders: usize,
    known: Vec<Option<Value>>,
    resting: bool,
    rests: HashMap<String, Rest<'a>>,
    clocks: HashMap<u32, usize>,
    elements: Vec<String>,
}

struct Body<'p> {
    owner: String,
    outputs: Vec<&'p Field>,
    results: Vec<Option<usize>>,
    written: HashSet<usize>,
    scratch_written: HashSet<usize>,
}

const BOUND: &str = "a for bound must be a constant i32 expression (literals, constants, for indices, operators)";
const MAX_PERIOD: i32 = 1 << 20;
const MAX_WORK: usize = 64 * MAX_NODES;
const CONSTANT_SEES: &str = "; a constant's initializer sees only the constants and tables declared before it, and so does a function it calls";
const TABLE_SEES: &str = "; a table's function sees only the constants and tables declared before the table, and so does a function it calls";
const CONSTANT_OPERATIONS: [&str; 8] = ["select", "to_f32", "to_i32", "sqrt", "abs", "min", "max", "clamp"];

fn charge_step(work: &mut usize, span: Span, name: &str) -> Result<()> {
    *work += 1;
    if *work > MAX_WORK {
        return Err(Error::new(
            span,
            format!(
                "expansion exceeds {MAX_WORK} steps (expression visits and function/processor instantiations) while checking '{name}'; the budget is summed over the standalone check of every function and processor"
            ),
        ));
    }
    Ok(())
}

struct Counted {
    what: &'static str,
    most: u32,
    unit: &'static str,
}

const CAPACITY: Counted = Counted {
    what: "delay capacity",
    most: crate::ir::MAX_DELAY_CAPACITY,
    unit: " samples",
};
const SCRATCH_CAPACITY: Counted = Counted {
    what: "scratch capacity",
    most: MAX_EXACT_STATE_BYTES as u32 / 4,
    unit: " words",
};
const VOICES: Counted = Counted {
    what: "voice count",
    most: crate::ir::MAX_VOICES,
    unit: "",
};
const LENGTH: Counted = Counted {
    what: "table length",
    most: crate::table_resource::MAX_ELEMENTS as u32,
    unit: "",
};
const ARRAY: Counted = Counted {
    what: "node array count",
    most: MAX_ARRAY,
    unit: "",
};
const CALLEES: [&str; 10] = [
    "changed",
    "rising",
    "resting",
    "voice_index",
    "voice_count",
    "table_read",
    "table_read_wrap",
    "table_lerp_wrap",
    "table_cycle",
    "tap_lerp",
];

fn indexed<'e>(e: &'e Expr, indices: &HashMap<String, i32>) -> Option<(&'e str, Span)> {
    let again = |a: &'e Expr| indexed(a, indices);
    match &e.kind {
        ExprKind::Literal(_) => None,
        ExprKind::Name(n) => indices.contains_key(n).then_some((n.as_str(), e.span)),
        ExprKind::Unary(_, a) => again(a),
        ExprKind::Binary(_, a, b) => again(a).or_else(|| again(b)),
        ExprKind::Call(_, args, _) | ExprKind::List(args) => args.iter().find_map(again),
        ExprKind::Element(_, index, call) => {
            again(index).or_else(|| call.iter().flat_map(|(args, _)| args).find_map(again))
        }
    }
}

fn identified<'a>(root: &'a Processor, defs: &Definitions<'a>) -> Option<(&'a str, &'a str, u32)> {
    let mut seen = HashSet::new();
    let mut pending = vec![root];
    while let Some(p) = pending.pop() {
        if !seen.insert(p.name.as_str()) {
            continue;
        }
        let own = p
            .fields
            .iter()
            .filter(|f| f.kind == "param")
            .find_map(|f| f.attributes.id.map(|(id, _)| (f.name.as_str(), id)));
        if let Some((param, id)) = own {
            return Some((p.name.as_str(), param, id));
        }
        let mut inner: Vec<(usize, &str)> = p
            .children
            .iter()
            .map(|(_, c, s)| (s.start, c.as_str()))
            .chain(p.arrays.iter().map(|(_, c, _, s)| (s.start, c.as_str())))
            .collect();
        inner.sort_unstable();
        pending.extend(inner.into_iter().rev().filter_map(|(_, c)| defs.processors.get(c).copied()));
    }
    None
}

fn counted(
    count: &Count,
    kind: &Counted,
    constants: &HashMap<String, Value>,
    defs: &Definitions,
    work: &Cell<usize>,
    earlier_only: bool,
    depth: usize,
) -> Result<u32> {
    let e = match count {
        Count::Literal(v) => return Ok(*v),
        Count::Computed(e) => e,
    };
    let Counted { what, most, unit } = kind;
    let rule = format!("{what} must be {COUNT_HOLDS} from 1 to {most}{unit}");
    let calls = Calls {
        defs,
        work,
        depth: Cell::new(depth),
        earlier_only,
        voice: None,
        count: Some(&rule),
    };
    match constant_expression(e, constants, &calls)? {
        Value::I32(v) if v >= 1 && v as u32 <= *most => Ok(v as u32),
        Value::I32(v) => Err(Error::new(
            e.span,
            format!("{what} is {v}; it must be from 1 to {most}{unit}"),
        )),
        other => Err(Error::new(
            e.span,
            format!("{rule}; this one is {}", spell(other.ty())),
        )),
    }
}

fn period(
    args: &[Expr],
    span: Span,
    constants: &HashMap<String, Value>,
    defs: &Definitions,
    work: &Cell<usize>,
    depth: usize,
) -> Result<u32> {
    let bad = |at: Span| {
        Error::new(
            at,
            format!("every expects one period: an integer literal or i32 constant from 1 to {MAX_PERIOD}"),
        )
    };
    let [arg] = args else {
        return Err(bad(span));
    };
    let v = match &arg.kind {
        ExprKind::Literal(Value::I32(v)) => {
            if (1..=MAX_PERIOD).contains(v) {
                let rule = format!("every expects one period: {COUNT_HOLDS} from 1 to {MAX_PERIOD}");
                let calls = Calls {
                    defs,
                    work,
                    depth: Cell::new(depth),
                    earlier_only: false,
                    voice: None,
                    count: Some(&rule),
                };
                constant_expression(arg, constants, &calls)?;
            }
            *v
        }
        ExprKind::Literal(_) => return Err(bad(arg.span)),
        ExprKind::Unary(_, a) if matches!(a.kind, ExprKind::Literal(_)) => {
            return Err(bad(arg.span))
        }
        _ => {
            let rule = format!("every expects one period: {COUNT_HOLDS} from 1 to {MAX_PERIOD}");
            let calls = Calls {
                defs,
                work,
                depth: Cell::new(depth),
                earlier_only: false,
                voice: None,
                count: Some(&rule),
            };
            match constant_expression(arg, constants, &calls)? {
                Value::I32(v) => v,
                other => {
                    return Err(Error::new(
                        arg.span,
                        format!("{rule}; this one is {}", spell(other.ty())),
                    ))
                }
            }
        }
    };
    if !(1..=MAX_PERIOD).contains(&v) {
        return Err(Error::new(
            arg.span,
            format!("every({v}): the period must be from 1 to {MAX_PERIOD} ticks"),
        ));
    }
    Ok(v as u32)
}

fn periods(defs: &Definitions, root: &Processor, work: &Cell<usize>) -> BTreeMap<u32, Span> {
    let mut found: BTreeMap<u32, Span> = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut processors = vec![root];
    while let Some(p) = processors.pop() {
        if !seen.insert(p.name.as_str()) {
            continue;
        }
        let children = p
            .children
            .iter()
            .map(|(_, c, _)| c)
            .chain(p.arrays.iter().map(|(_, c, _, _)| c))
            .chain(p.groups.iter().map(|(_, c, _, _)| c));
        processors.extend(children.filter_map(|c| defs.processors.get(c.as_str()).copied()));
        let mut pending: Vec<&Expr> = p.rest.iter().collect();
        let mut statements: Vec<&Statement> = p.body.iter().collect();
        while let Some(stmt) = statements.pop() {
            match &stmt.kind {
                StatementKind::Let(_, _, e, _)
                | StatementKind::Var(_, _, e, _)
                | StatementKind::Bind(_, e)
                | StatementKind::Assign(_, _, e, _)
                | StatementKind::Return(e) => pending.push(e),
                StatementKind::ScratchStore(_, _, values) => pending.extend(values.iter()),
                StatementKind::When(c, inner) => {
                    pending.push(c);
                    statements.extend(inner);
                }
                StatementKind::For(_, _, _, _, inner) => statements.extend(inner),
                StatementKind::Completion(c) => pending.extend(&c.expressions),
            }
        }
        while let Some(e) = pending.pop() {
            match &e.kind {
                ExprKind::Call(n, args, _) if n == "every" => {
                    if let Ok(v) = period(args, e.span, &defs.constants, defs, work, 0) {
                        let first = found.entry(v).or_insert(e.span);
                        if e.span.start < first.start {
                            *first = e.span;
                        }
                    }
                }
                ExprKind::Call(_, args, _) | ExprKind::List(args) => pending.extend(args),
                ExprKind::Unary(_, a) => pending.push(a),
                ExprKind::Binary(_, a, b) => {
                    pending.push(a);
                    pending.push(b);
                }
                ExprKind::Element(_, _, call) => pending.extend(call.iter().flat_map(|(args, _)| args)),
                ExprKind::Literal(_) | ExprKind::Name(_) => {}
            }
        }
    }
    found
}

fn position_call(name: &str, defs: &Definitions) -> bool {
    matches!(name, "voice_index" | "voice_count") && !defs.functions.contains_key(name)
}

fn calls_position(e: &Expr, defs: &Definitions, p: &Processor, only_index: bool) -> bool {
    let again = |a: &Expr| calls_position(a, defs, p, only_index);
    match &e.kind {
        ExprKind::Call(n, args, _) => {
            (position_call(n, defs)
                && (!only_index || n == "voice_index")
                && !p.children.iter().any(|c| &c.0 == n)
                && !p.groups.iter().any(|g| &g.0 == n))
                || args.iter().any(again)
        }
        ExprKind::List(items) => items.iter().any(again),
        ExprKind::Unary(_, a) => again(a),
        ExprKind::Binary(_, a, b) => again(a) || again(b),
        ExprKind::Element(_, _, call) => call.iter().flat_map(|(args, _)| args).any(again),
        ExprKind::Literal(_) | ExprKind::Name(_) => false,
    }
}

fn uses_position(p: &Processor, defs: &Definitions) -> (bool, bool) {
    let mut pending: Vec<&Expr> = p.rest.iter().collect();
    let mut statements: Vec<&Statement> = p.body.iter().collect();
    while let Some(stmt) = statements.pop() {
        match &stmt.kind {
            StatementKind::Let(_, _, e, _)
            | StatementKind::Var(_, _, e, _)
            | StatementKind::Bind(_, e)
            | StatementKind::Assign(_, _, e, _)
            | StatementKind::Return(e) => pending.push(e),
            StatementKind::ScratchStore(_, _, values) => pending.extend(values.iter()),
            StatementKind::When(c, inner) => {
                pending.push(c);
                statements.extend(inner);
            }
            StatementKind::For(_, _, _, _, inner) => statements.extend(inner),
            StatementKind::Completion(c) => pending.extend(&c.expressions),
        }
    }
    let index = pending.iter().any(|e| calls_position(e, defs, p, true));
    let any = pending.iter().any(|e| calls_position(e, defs, p, false))
        || p.fields.iter().any(|f| {
            f.init.as_ref().is_some_and(|e| calls_position(e, defs, p, false))
                || f.attributes.range.as_ref().is_some_and(|(l, h, _)| calls_position(l, defs, p, false) || calls_position(h, defs, p, false))
        });
    (index, any)
}

fn asks_resting(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call(n, args, _) => n == "resting" || args.iter().any(asks_resting),
        ExprKind::List(items) => items.iter().any(asks_resting),
        ExprKind::Unary(_, a) => asks_resting(a),
        ExprKind::Binary(_, a, b) => asks_resting(a) || asks_resting(b),
        ExprKind::Element(_, _, call) => call.iter().flat_map(|(args, _)| args).any(asks_resting),
        ExprKind::Literal(_) | ExprKind::Name(_) => false,
    }
}

fn immutable_local_assignment(name: &str) -> String {
    format!("'{name}' is declared with let and cannot be given a new value; only a local declared with let mut can be assigned")
}

fn bind(
    scope: &mut Scope,
    constants: &HashMap<String, Value>,
    name: &str,
    id: usize,
    span: Span,
) -> Result<()> {
    if name == "sample_rate"
        || constants.contains_key(name)
        || scope.values.contains_key(name)
        || scope.reserved.contains(name)
        || scope.indices.contains_key(name)
    {
        return Err(Error::new(
            span,
            format!("duplicate or reserved name '{name}'"),
        ));
    }
    scope.gone.remove(name);
    scope.values.insert(name.into(), id);
    scope.bound.push(name.into());
    Ok(())
}

fn spell(ty: Type) -> &'static str {
    match ty {
        Type::F32 => "f32",
        Type::I32 => "i32",
        Type::Bool => "bool",
    }
}

fn ports<'p>(p: &'p Processor, kind: &str) -> Vec<&'p Field> {
    p.fields.iter().filter(|f| f.kind == kind).collect()
}

fn summable(name: &str, p: &Processor) -> Result<()> {
    match ports(p, "output").into_iter().find(|o| o.ty != Type::F32) {
        Some(o) => Err(Error::new(
            o.span,
            format!("voice processor '{name}': its output '{}' is {}; a group sums every output of its voices, so each must be sample/f32", o.name, spell(o.ty)),
        )),
        None => Ok(()),
    }
}

fn listed(names: &[&str]) -> String {
    names.join(", ")
}

#[derive(Clone)]
enum Arg {
    One(usize),
    Each(Vec<usize>),
}

impl Arg {
    fn voice(&self, k: usize) -> usize {
        match self {
            Arg::One(id) => *id,
            Arg::Each(ids) => ids[k],
        }
    }
}

fn arrange<T: Clone>(
    callee: &str,
    what: &str,
    declared: &[&str],
    ids: Vec<T>,
    names: &[(String, Span)],
    span: Span,
) -> Result<Vec<T>> {
    if names.is_empty() {
        return Ok(ids);
    }
    let mut slots = vec![None; declared.len()];
    for ((name, at), id) in names.iter().zip(ids) {
        let k = declared.iter().position(|d| d == name).ok_or_else(|| {
            Error::new(
                *at,
                if declared.is_empty() {
                    format!("'{callee}' has no {what}s")
                } else {
                    format!(
                        "'{callee}' has no {what} named '{name}'; its {what}s are {}",
                        listed(declared)
                    )
                },
            )
        })?;
        if slots[k].replace(id).is_some() {
            return Err(Error::new(
                *at,
                format!("{what} '{name}' is given more than once"),
            ));
        }
    }
    slots
        .into_iter()
        .zip(declared)
        .map(|(id, d)| {
            id.ok_or_else(|| {
                Error::new(
                    span,
                    format!("the call of '{callee}' does not give its {what} '{d}'"),
                )
            })
        })
        .collect()
}

impl<'a> Lower<'a> {
    fn new(defs: &'a Definitions<'a>, name: &str, work: usize) -> Self {
        Self {
            voice: None,
            site: None,
            defs,
            constants: &defs.constants,
            functions: vec![],
            in_function_loop: false,
            processors: vec![],
            depth: 0,
            work,
            placeholders: 0,
            known: vec![],
            resting: false,
            rests: HashMap::new(),
            clocks: HashMap::new(),
            elements: vec![],
            program: Program {
                name: name.into(),
                inputs: vec![],
                nodes: vec![],
                states: vec![],
                params: vec![],
                writes: vec![],
                outputs: vec![],
                delays: vec![],
                delay_writes: vec![],
                voices: vec![],
                param_info: BTreeMap::new(),
                tables: Vec::new(),
                sample_bank: None,
                sample_lanes: Vec::new(),
                scratch: Vec::new(),
                scratch_writes: Vec::new(),
                completion: None,
                host_time: Default::default(),
            },
        }
    }

    fn initial(&mut self, f: &Field, voice: Option<(u32, u32)>) -> Result<Value> {
        let work = Cell::new(self.work);
        let value = initializer(
            f,
            self.constants,
            &Calls {
                defs: self.defs,
                work: &work,
                depth: Cell::new(self.depth),
                earlier_only: false,
                voice,
                count: None,
            },
        );
        self.work = work.get();
        value
    }

    fn count(&mut self, count: &Count, kind: &Counted) -> Result<u32> {
        let work = Cell::new(self.work);
        let value = counted(count, kind, self.constants, self.defs, &work, false, self.depth);
        self.work = work.get();
        value
    }

    fn from_placeholder(&self, id: usize) -> bool {
        if self.placeholders == 0 {
            return false;
        }
        let mut pending = vec![id];
        let mut seen = HashSet::new();
        while let Some(i) = pending.pop() {
            if i < self.placeholders {
                return true;
            }
            if seen.insert(i) {
                pending.extend(self.program.nodes[i].op.deps());
            }
        }
        false
    }

    fn constant_value(&mut self, id: usize) -> Option<Value> {
        while self.known.len() <= id {
            let i = self.known.len();
            let value = if self.program.nodes[i].rate == Rate::Constant {
                match &self.program.nodes[i].op {
                    Op::TableRead { resource, index } => match self.known[*index] {
                        Some(Value::I32(v)) => {
                            Some(Value::F32(f32::from_bits(crate::table_resource::read(
                                &self.defs.tables[*resource as usize].elements,
                                v,
                            ))))
                        }
                        _ => None,
                    },
                    Op::TableReadWrap { resource, index } => match self.known[*index] {
                        Some(Value::I32(v)) => Some(Value::F32(f32::from_bits(
                            crate::table_resource::read_wrap(&self.defs.tables[*resource as usize].elements, v),
                        ))),
                        _ => None,
                    },
                    Op::TableLerpWrap { resource, index, fraction } => match (self.known[*index], self.known[*fraction]) {
                        (Some(Value::I32(index)), Some(Value::F32(fraction))) => Some(Value::F32(f32::from_bits(
                            crate::table_resource::lerp_wrap(&self.defs.tables[*resource as usize].elements, index, fraction),
                        ))),
                        _ => None,
                    },
                    Op::TableCycle { resource, phase } => match self.known[*phase] {
                        Some(Value::F32(phase)) => Some(Value::F32(f32::from_bits(
                            crate::table_resource::cycle(&self.defs.tables[*resource as usize].elements, phase),
                        ))),
                        _ => None,
                    },
                    op => fold_node(op, &self.known),
                }
            } else {
                None
            };
            self.known.push(value);
        }
        self.known[id]
    }

    fn tap(&mut self, args: &[Expr], span: Span, scope: &mut Scope) -> Result<usize> {
        if args.len() != 2 {
            return Err(Error::new(span, "tap expects (delay, delay in samples)"));
        }
        let delay = match &args[0].kind {
            ExprKind::Name(z) => scope.delays.get(z).copied(),
            _ => None,
        }
        .ok_or_else(|| {
            Error::new(
                args[0].span,
                "tap expects a delay declared in this processor",
            )
        })?;
        let d = self.expr(&args[1], scope)?;
        let node = &self.program.nodes[d];
        if !matches!(node.ty, Type::I32 | Type::F32) {
            return Err(Error::new(args[1].span, "tap delay must be i32 or f32"));
        }
        if node.rate == Rate::Constant {
            let capacity = self.program.delays[delay].capacity;
            let inside = match self.constant_value(d) {
                Some(Value::I32(v)) => (1..=capacity as i64)
                    .contains(&i64::from(v))
                    .then_some(())
                    .ok_or(v.to_string()),
                Some(Value::F32(v)) => (v >= 1.0 && v <= capacity as f32)
                    .then_some(())
                    .ok_or(v.to_string()),
                _ => Ok(()),
            };
            if let Err(shown) = inside {
                return Err(Error::new(
                    args[1].span,
                    format!("constant tap delay {shown} is outside [1, {capacity}]"),
                ));
            }
        }
        self.node(Op::Tap(delay, d), Type::F32, Rate::Sample, span)
    }

    fn tap_lerp(&mut self, args: &[Expr], span: Span, scope: &mut Scope) -> Result<usize> {
        if args.len() != 2 {
            return Err(Error::new(span, "tap_lerp expects (delay, f32 delay in samples)"));
        }
        let delay = match &args[0].kind {
            ExprKind::Name(z) => scope.delays.get(z).copied(),
            _ => None,
        }
        .ok_or_else(|| {
            Error::new(
                args[0].span,
                "tap_lerp expects a delay declared in this processor",
            )
        })?;
        let d = self.expr(&args[1], scope)?;
        let rate = self.program.nodes[d].rate;
        match self.program.nodes[d].ty {
            Type::F32 => {}
            Type::I32 => {
                return Err(Error::new(
                    args[1].span,
                    "tap_lerp delay must be f32; an i32 delay is a whole number of samples, so read it with tap",
                ))
            }
            Type::Bool => return Err(Error::new(args[1].span, "tap_lerp delay must be f32")),
        }
        let capacity = self.program.delays[delay].capacity;
        if rate == Rate::Constant {
            if let Some(Value::F32(v)) = self.constant_value(d) {
                if !(v >= 1.0 && v <= capacity as f32) {
                    return Err(Error::new(
                        args[1].span,
                        format!("constant tap_lerp delay {v} is outside [1, {capacity}]"),
                    ));
                }
            }
        }
        let low = self.node(Op::Constant(Value::F32(1.0)), Type::F32, Rate::Constant, span)?;
        let high = self.node(Op::Constant(Value::F32(capacity as f32)), Type::F32, Rate::Constant, span)?;
        let raised = self.node(Op::Binary("max".into(), d, low), Type::F32, rate, span)?;
        let place = self.node(Op::Binary("min".into(), raised, high), Type::F32, rate, span)?;
        let whole = self.node(Op::Unary("to_i32".into(), place), Type::I32, rate, span)?;
        let floor = self.node(Op::ToF32(whole), Type::F32, rate, span)?;
        let fraction = self.node(Op::Binary("-".into(), place, floor), Type::F32, rate, span)?;
        let near = self.node(Op::Tap(delay, whole), Type::F32, Rate::Sample, span)?;
        let step = self.node(Op::Constant(Value::I32(1)), Type::I32, Rate::Constant, span)?;
        let next = self.node(Op::Binary("+".into(), whole, step), Type::I32, rate, span)?;
        let far = self.node(Op::Tap(delay, next), Type::F32, Rate::Sample, span)?;
        let rise = self.node(Op::Binary("-".into(), far, near), Type::F32, Rate::Sample, span)?;
        let part = self.node(Op::Binary("*".into(), rise, fraction), Type::F32, Rate::Sample, span)?;
        self.node(Op::Binary("+".into(), near, part), Type::F32, Rate::Sample, span)
    }

    fn clocks(&mut self, owner: &str, periods: &BTreeMap<u32, Span>) -> Result<()> {
        for (&period, &span) in periods {
            let tick = if period == 1 {
                self.node(
                    Op::Constant(Value::Bool(true)),
                    Type::Bool,
                    Rate::Constant,
                    span,
                )?
            } else {
                if self.program.states.len() >= 1024 {
                    return Err(Error::new(span, self.state_bound()));
                }
                let slot = self.program.states.len();
                self.program.states.push(Slot {
                    name: format!("{owner}.every({period})"),
                    owner: owner.into(),
                    initial: Value::I32(0),
                    span,
                });
                let count = self.node(Op::State(slot), Type::I32, Rate::Sample, span)?;
                let zero =
                    self.node(Op::Constant(Value::I32(0)), Type::I32, Rate::Constant, span)?;
                let tick = self.node(
                    Op::Binary("==".into(), count, zero),
                    Type::Bool,
                    Rate::Sample,
                    span,
                )?;
                let last = self.node(
                    Op::Constant(Value::I32(period as i32 - 1)),
                    Type::I32,
                    Rate::Constant,
                    span,
                )?;
                let one =
                    self.node(Op::Constant(Value::I32(1)), Type::I32, Rate::Constant, span)?;
                let down = self.node(
                    Op::Binary("-".into(), count, one),
                    Type::I32,
                    Rate::Sample,
                    span,
                )?;
                let next =
                    self.node(Op::Select(tick, last, down), Type::I32, Rate::Sample, span)?;
                self.program.writes.push(Write {
                    slot,
                    value: next,
                    span,
                    owner: owner.into(),
                });
                tick
            };
            self.clocks.insert(period, tick);
        }
        Ok(())
    }

    fn param_info(&mut self, f: &Field, default: Value, voice: Option<(u32, u32)>) -> Result<Option<ParamInfo>> {
        let a = &f.attributes;
        let declared = a.range.is_some()
            || a.log.is_some()
            || a.steps.is_some()
            || a.labels.is_some()
            || a.unit.is_some()
            || a.title.is_some()
            || a.id.is_some();
        if !declared {
            return Ok(None);
        }
        let Value::F32(default) = default else {
            return Err(Error::new(
                f.span,
                "parameter attributes describe an f32 parameter",
            ));
        };
        let work = Cell::new(self.work);
        let calls = Calls {
            defs: self.defs,
            work: &work,
            depth: Cell::new(self.depth),
            earlier_only: false,
            voice,
            count: None,
        };
        let range = (|| match &a.range {
            Some((low, high, at)) => {
                let bound = |e: &Expr| -> Result<f32> {
                    match constant_expression(e, self.constants, &calls)? {
                        Value::F32(v) if v.is_subnormal() || !v.is_finite() => Err(Error::new(
                            e.span,
                            "range bounds must be finite and not subnormal",
                        )),
                        Value::F32(v) => Ok(v),
                        _ => Err(Error::new(
                            e.span,
                            "a range bound is an f32 literal or constant",
                        )),
                    }
                };
                let (low, high) = (bound(low)?, bound(high)?);
                if let Some(problem) = range_problem(low, high, default) {
                    return Err(Error::new(*at, problem));
                }
                Ok(Some((low, high)))
            }
            None => Ok(None),
        })();
        self.work = work.get();
        let range = range?;
        if let Some(at) = a.log {
            match range {
                Some((low, _)) if low > 0.0 => {}
                Some((low, _)) => {
                    return Err(Error::new(
                        at,
                        format!("a log parameter's range must start above zero, not at {low}"),
                    ))
                }
                None => return Err(Error::new(at, "log needs a range: from ... to ...")),
            }
        }
        let steps = match a.steps {
            Some((n, at)) => {
                let Some((low, high)) = range else {
                    return Err(Error::new(at, "steps needs a range: from ... to ..."));
                };
                if let Some(problem) = steps_problem(low, high, n, default) {
                    return Err(Error::new(at, problem));
                }
                let collapsed = *self
                    .defs
                    .collapsed
                    .borrow_mut()
                    .entry((low.to_bits(), high.to_bits(), n))
                    .or_insert_with(|| collapsed_step(low, high, n));
                if let Some((k, point)) = collapsed {
                    return Err(Error::new(
                        at,
                        format!("{n} steps between {low} and {high} are too fine for f32: points {k} and {} are both {point}", k + 1),
                    ));
                }
                Some(n)
            }
            None => None,
        };
        if let Some((labels, at)) = &a.labels {
            match steps {
                Some(n) if n as usize + 1 == labels.len() => {}
                Some(n) => {
                    return Err(Error::new(
                        *at,
                        format!(
                            "steps {n} has {} step points, so it needs {} labels; this gives {}",
                            n + 1,
                            n + 1,
                            labels.len()
                        ),
                    ))
                }
                None => {
                    return Err(Error::new(
                        *at,
                        "labels name the step points, so they need steps",
                    ))
                }
            }
        }
        if let Some((id, at)) = a.id {
            if let Some((other, _)) = self
                .program
                .param_info
                .iter()
                .find(|(_, info)| info.id == Some(id))
            {
                return Err(Error::new(
                    at,
                    format!(
                        "parameter id {id} is already used by '{}'",
                        self.program.params[*other].name
                    ),
                ));
            }
        }
        Ok(Some(ParamInfo {
            range,
            log: a.log.is_some(),
            steps,
            labels: a.labels.as_ref().map_or_else(Vec::new, |(l, _)| l.clone()),
            unit: a.unit.as_ref().map(|(u, _)| u.clone()),
            title: a.title.as_ref().map(|(t, _)| t.clone()),
            id: a.id.map(|(id, _)| id),
        }))
    }

    fn read_param(&mut self, index: usize, span: Span) -> Result<usize> {
        let raw = self.node(Op::Parameter(index), Type::F32, Rate::Parameter, span)?;
        let Some(info) = self.program.param_info.get(&index).cloned() else {
            return Ok(raw);
        };
        let (Some((low, high)), Value::F32(default)) =
            (info.range, self.program.params[index].initial)
        else {
            return Ok(raw);
        };
        let constant = |l: &mut Self, v: f32| {
            l.node(Op::Constant(Value::F32(v)), Type::F32, Rate::Constant, span)
        };
        let binary = |l: &mut Self, op: &str, a: usize, b: usize, ty: Type| {
            l.node(Op::Binary(op.into(), a, b), ty, Rate::Parameter, span)
        };
        let select = |l: &mut Self, c: usize, a: usize, b: usize| {
            l.node(Op::Select(c, a, b), Type::F32, Rate::Parameter, span)
        };
        let one = constant(self, 1.0)?;
        let flushed = binary(self, "*", raw, one, Type::F32)?;
        let fallback = constant(self, default)?;
        let number = binary(self, "==", flushed, flushed, Type::Bool)?;
        let value = select(self, number, flushed, fallback)?;
        let floor = constant(self, low)?;
        let below = binary(self, "<", value, floor, Type::Bool)?;
        let value = select(self, below, floor, value)?;
        let ceiling = constant(self, high)?;
        let above = binary(self, ">", value, ceiling, Type::Bool)?;
        let mut value = select(self, above, ceiling, value)?;
        if let Some(n) = info.steps {
            let (scale, step) = step_constants(low, high, n);
            let offset = binary(self, "-", value, floor, Type::F32)?;
            let scale = constant(self, scale)?;
            let position = binary(self, "*", offset, scale, Type::F32)?;
            let rounding = constant(self, ROUNDING)?;
            let raised = binary(self, "+", position, rounding, Type::F32)?;
            let index = binary(self, "-", raised, rounding, Type::F32)?;
            let step = constant(self, step)?;
            let rise = binary(self, "*", index, step, Type::F32)?;
            let snapped = binary(self, "+", floor, rise, Type::F32)?;
            let over = binary(self, ">", snapped, ceiling, Type::Bool)?;
            let below_top = select(self, over, ceiling, snapped)?;
            let last = constant(self, n as f32)?;
            let top = binary(self, ">=", index, last, Type::Bool)?;
            value = select(self, top, ceiling, below_top)?;
        }
        Ok(value)
    }

    fn state_bound(&self) -> String {
        let counters = self
            .program
            .states
            .iter()
            .filter(|s| s.name.ends_with(')'))
            .count();
        match counters {
            0 => "state count exceeds 1024".into(),
            1 => "state count exceeds 1024; one of them is an every(N) counter".into(),
            k => format!("state count exceeds 1024; {k} of them are every(N) counters"),
        }
    }

    fn every(&mut self, args: &[Expr], span: Span, scope: &Scope) -> Result<usize> {
        if scope.owner.is_empty() {
            return Err(Error::new(
                span,
                "every(N) reads the module's tick count, which a function cannot read; pass the value in as an argument",
            ));
        }
        if let Some((index, at)) = args.iter().find_map(|a| indexed(a, &scope.indices)) {
            return Err(Error::new(
                at,
                format!("the period of every cannot use the for index '{index}': each period has one tick counter for the whole module"),
            ));
        }
        let work = Cell::new(self.work);
        let period = period(args, span, self.constants, self.defs, &work, self.depth);
        self.work = work.get();
        let period = period?;
        self.clocks.get(&period).copied().ok_or_else(|| {
            Error::new(
                span,
                format!("internal error: every({period}) has no clock"),
            )
        })
    }

    fn remembered(&mut self, name: &str, args: &[Expr], span: Span, scope: &mut Scope) -> Result<usize> {
        if scope.owner.is_empty() {
            return Err(Error::new(
                span,
                format!("{name}(x) keeps the value x had on the tick before, which a function cannot; call it in a process block and pass the result in as an argument"),
            ));
        }
        if self.resting {
            return Err(Error::new(
                span,
                format!("a rest clause cannot call {name}(x), which keeps a value of its own; call it in the process block, store the result in a state and read that"),
            ));
        }
        let [x] = args else {
            return Err(Error::new(span, format!("'{name}' expects one argument; this gives {}", args.len())));
        };
        let value = self.expr(x, scope)?;
        let ty = self.program.nodes[value].ty;
        if name == "rising" && ty != Type::Bool {
            return Err(Error::new(x.span, format!("rising expects one bool; this is {}", spell(ty))));
        }
        if self.program.states.len() >= 1024 {
            return Err(Error::new(span, self.state_bound()));
        }
        let start = format!("{}.{name}(", scope.owner);
        let call = 1 + self.program.states.iter().filter(|s| s.owner == scope.owner && s.name.starts_with(&start)).count();
        let slot = self.program.states.len();
        self.program.states.push(Slot {
            name: format!("{start}{call})"),
            owner: scope.owner.clone(),
            initial: match ty {
                Type::F32 => Value::F32(0.0),
                Type::I32 => Value::I32(0),
                Type::Bool => Value::Bool(false),
            },
            span,
        });
        let before = self.node(Op::State(slot), ty, Rate::Sample, span)?;
        let result = if name == "rising" {
            let low = self.node(Op::Unary("!".into(), before), Type::Bool, Rate::Sample, span)?;
            self.node(Op::Binary("&&".into(), value, low), Type::Bool, Rate::Sample, span)?
        } else {
            self.node(Op::Binary("!=".into(), value, before), Type::Bool, Rate::Sample, span)?
        };
        self.program.writes.push(Write {
            slot,
            value,
            span,
            owner: scope.owner.clone(),
        });
        Ok(result)
    }

    fn room(&self, span: Span) -> Result<()> {
        if self.program.nodes.len() - self.placeholders >= MAX_NODES {
            return Err(Error::new(
                span,
                format!("expanded graph exceeds {MAX_NODES} operations"),
            ));
        }
        Ok(())
    }

    fn node(&mut self, op: Op, ty: Type, rate: Rate, span: Span) -> Result<usize> {
        let span = self.site.unwrap_or(span);
        self.room(span)?;
        let id = self.program.nodes.len();
        let owner = match &op {
            Op::State(i) => Some(self.program.states[*i].owner.clone()),
            Op::Parameter(i) => Some(self.program.params[*i].owner.clone()),
            Op::Tap(i, _) => Some(self.program.delays[*i].owner.clone()),
            Op::ScratchRead { slot, .. } => Some(self.program.scratch[*slot].owner.clone()),
            _ => None,
        };
        self.program.nodes.push(Node {
            op,
            ty,
            rate,
            span,
            owner,
        });
        Ok(id)
    }

    fn charge(&mut self, span: Span) -> Result<()> {
        charge_step(&mut self.work, span, &self.program.name).map_err(|mut error| {
            if let Some(name) = self.functions.last().filter(|_| self.in_function_loop) {
                error.message.push_str(&format!(" (in function '{name}')"));
            }
            error
        })
    }

    fn scope(&mut self, owner: &str, body: &[Statement], extra: Option<&Expr>) -> Result<Scope> {
        let mut scope = Scope {
            owner: owner.into(),
            ..Default::default()
        };
        for (name, first) in references(body, extra, self.constants) {
            let value = self.constants[&name];
            self.room(first)?;
            let id = self.node(
                Op::Constant(value),
                value.ty(),
                Rate::Constant,
                Span::default(),
            )?;
            scope.values.insert(name, id);
        }
        Ok(scope)
    }

    fn expr(&mut self, e: &Expr, scope: &mut Scope) -> Result<usize> {
        self.charge(e.span)?;
        self.depth += 1;
        if self.depth > 1024 {
            return Err(Error::new(
                e.span,
                "expression depth including inlined calls exceeds 1024",
            ));
        }
        let id = match &e.kind {
            ExprKind::Literal(v) => self.node(Op::Constant(*v), v.ty(), Rate::Constant, e.span)?,
            ExprKind::Name(n) if n == "sample_rate" && !scope.owner.is_empty() => {
                self.node(Op::SampleRate, Type::F32, Rate::Prepare, e.span)?
            }
            ExprKind::Name(n) if scope.delays.contains_key(n) => {
                return Err(Error::new(
                    e.span,
                    format!("delay '{n}' is not a value; read it with tap({n}, delay)"),
                ))
            }
            ExprKind::Name(n) if scope.indices.contains_key(n) => self.node(
                Op::Constant(Value::I32(scope.indices[n])),
                Type::I32,
                Rate::Constant,
                e.span,
            )?,
            ExprKind::Name(n) => match scope.values.get(n) {
                Some(id) => *id,
                None => return Err(Error::new(e.span, self.undefined(n, scope))),
            },
            ExprKind::Unary(op, a) => {
                let a = self.expr(a, scope)?;
                let n = &self.program.nodes[a];
                self.node(
                    Op::Unary(op.clone(), a),
                    unary_type(op, n.ty, e.span)?,
                    n.rate,
                    e.span,
                )?
            }
            ExprKind::Binary(op, a, b) => {
                let a = self.expr(a, scope)?;
                let b = self.expr(b, scope)?;
                let na = &self.program.nodes[a];
                let nb = &self.program.nodes[b];
                self.node(
                    Op::Binary(op.clone(), a, b),
                    binary_type(op, na.ty, nb.ty, e.span)?,
                    na.rate.max(nb.rate),
                    e.span,
                )?
            }
            ExprKind::Call(..) | ExprKind::Element(_, _, Some(_)) => self.call(e, scope, None)?[0],
            ExprKind::List(_) => return Err(Error::new(
                e.span,
                "a per-voice list [...] is not a value; it is an argument of a voice group call",
            )),
            ExprKind::Element(a, _, None) => {
                return Err(Error::new(
                    e.span,
                    if scope.arrays.contains_key(a) {
                        format!("an element of node array '{a}' is not a value; call it: {a}[k](...)")
                    } else {
                        self.unindexed(a, scope)
                    },
                ))
            }
        };
        self.depth -= 1;
        Ok(id)
    }

    fn undefined(&self, n: &str, scope: &Scope) -> String {
        let hint = if scope.gone.contains(n) {
            format!("'{n}' was declared in a for body, which has ended; carry a value out with a let mut declared before the loop")
        } else if scope.arrays.contains_key(n) {
            format!("'{n}' is a node array, so call an element: {n}[k](...)")
        } else if scope.children.contains_key(n) {
            format!("'{n}' is a node, so call it: {n}(...)")
        } else if scope.groups.contains_key(n) {
            format!("'{n}' is a voice group, so call it: {n}(...)")
        } else if scope.reserved.contains(n) {
            format!("'{n}' is an output, which cannot be read back; bind the value with let and use that name")
        } else if self.defs.tables.iter().any(|t| t.name == n) {
            format!("'{n}' is a table, so read it with table_read({n}, index), table_read_wrap, table_lerp_wrap or table_cycle")
        } else if n == "sample_rate" {
            "a function cannot read sample_rate; pass it in as an argument".to_string()
        } else if self.defs.functions.contains_key(n) || INTRINSICS.contains(&n) || SELECTORS.contains(&n) {
            format!("'{n}' is a function, so call it: {n}(...)")
        } else {
            "forward/zero-delay dependencies are forbidden".to_string()
        };
        format!("undefined value '{n}'; {hint}")
    }

    fn unindexed(&self, name: &str, scope: &Scope) -> String {
        let what = if let Some(processor) = scope.children.get(name) {
            format!("'{name}' is one node; declare node {name}: {processor}[N]; to index it")
        } else if scope.groups.contains_key(name) {
            format!("'{name}' is a voice group, which is called once, as {name}(...), and runs every voice")
        } else if !scope.values.contains_key(name)
            && !scope.indices.contains_key(name)
            && self.defs.tables.iter().any(|t| t.name == name)
        {
            format!("'{name}' is a table, so read it with table_read({name}, index)")
        } else {
            format!("'{name}' is not one")
        };
        format!("only a node array is indexed; {what}")
    }

    fn arithmetic(
        &mut self,
        e: &Expr,
        indices: &HashMap<String, i32>,
        rule: &str,
    ) -> Result<Value> {
        self.charge(e.span)?;
        self.depth += 1;
        if self.depth > 1024 {
            return Err(Error::new(
                e.span,
                "expression depth including inlined calls exceeds 1024",
            ));
        }
        let result = self.arithmetic_inner(e, indices, rule);
        self.depth -= 1;
        result
    }

    fn arithmetic_inner(
        &mut self,
        e: &Expr,
        indices: &HashMap<String, i32>,
        rule: &str,
    ) -> Result<Value> {
        let fold = |op: Op, operands: &[Value]| {
            let known: Vec<Option<Value>> = operands.iter().map(|v| Some(*v)).collect();
            fold_node(&op, &known).expect("every operand is known")
        };
        let defs = self.defs;
        let arguments = self
            .functions
            .last()
            .and_then(|name| defs.functions.get(name.as_str()))
            .map_or(&[][..], |f| &f.args[..]);
        let unknown = |n: &str| {
            Error::new(
                e.span,
                if n == "sample_rate" {
                    format!("{rule}; sample_rate is not known when compiling")
                } else if arguments.iter().any(|(argument, _, _)| argument == n) {
                    format!("{rule}; '{n}' is an argument of the function, and an argument is not a constant")
                } else {
                    format!("{rule}; '{n}' is not a constant or a for index")
                },
            )
        };
        match &e.kind {
            ExprKind::Literal(v) => Ok(*v),
            ExprKind::Name(n) => indices
                .get(n)
                .map(|v| Value::I32(*v))
                .or_else(|| self.constants.get(n).copied())
                .ok_or_else(|| unknown(n)),
            ExprKind::Unary(op, a) => {
                let x = self.arithmetic(a, indices, rule)?;
                unary_type(op, x.ty(), e.span)?;
                Ok(fold(Op::Unary(op.clone(), 0), &[x]))
            }
            ExprKind::Binary(op, a, b) => {
                let x = fold(Op::Constant(self.arithmetic(a, indices, rule)?), &[]);
                let y = fold(Op::Constant(self.arithmetic(b, indices, rule)?), &[]);
                binary_type(op, x.ty(), y.ty(), e.span)?;
                Ok(fold(Op::Binary(op.clone(), 0, 1), &[x, y]))
            }
            ExprKind::Call(name, _, _) | ExprKind::Element(name, _, Some(_)) => {
                Err(Error::new(e.span, format!("{rule}; it cannot call '{name}'")))
            }
            ExprKind::Element(name, _, None) => Err(unknown(name)),
            ExprKind::List(_) => Err(Error::new(e.span, format!("{rule}; a per-voice list is not a value"))),
        }
    }

    fn element(&mut self, name: &str, index: &Expr, span: Span, scope: &Scope) -> Result<i32> {
        let Some((_, count)) = scope.arrays.get(name) else {
            return Err(Error::new(span, self.unindexed(name, scope)));
        };
        let last = count - 1;
        let rule = format!("the index of node array '{name}' must be a constant i32 expression (literals, constants, for indices, operators) from 0 to {last}");
        match self.arithmetic(index, &scope.indices, &rule)? {
            Value::I32(k) if k >= 0 && (k as u32) < *count => Ok(k),
            Value::I32(k) => Err(Error::new(
                index.span,
                format!("the index of node array '{name}' is {k}; it must be from 0 to {last}"),
            )),
            other => Err(Error::new(
                index.span,
                format!("{rule}; this one is {}", spell(other.ty())),
            )),
        }
    }

    fn bound(&mut self, e: &Expr, binders: usize, scope: &mut Scope) -> Result<Vec<usize>> {
        self.charge(e.span)?;
        self.depth += 1;
        if self.depth > 1024 {
            return Err(Error::new(
                e.span,
                "expression depth including inlined calls exceeds 1024",
            ));
        }
        let ids = self.call(e, scope, Some(binders))?;
        self.depth -= 1;
        Ok(ids)
    }

    fn call(&mut self, e: &Expr, scope: &mut Scope, binders: Option<usize>) -> Result<Vec<usize>> {
        let element;
        let (n, args, names, place) = match &e.kind {
            ExprKind::Call(n, args, names) => {
                if let Some((_, count)) = scope.arrays.get(n) {
                    return Err(Error::new(
                        e.span,
                        format!("'{n}' is an array of {count} nodes; call one element: {n}[k](...)"),
                    ));
                }
                (n, args, names, None)
            }
            ExprKind::Element(a, index, Some((args, names))) => {
                let k = self.element(a, index, e.span, scope)?;
                element = format!("{a}[{k}]");
                (&element, args, names, Some(format!("{}.{a}.{k}", scope.owner)))
            }
            _ => {
                return Err(Error::new(
                    e.span,
                    "let (...) binds the outputs of a call to a node or voice group",
                ))
            }
        };
        if matches!(n.as_str(), "sample_read_clamp" | "sample_read_wrap" | "scratch_read")
            && (!scope.sample_lanes.is_empty() || !scope.scratch.is_empty())
            && !self.defs.functions.contains_key(n.as_str())
            && !scope.children.contains_key(n)
            && !scope.groups.contains_key(n)
        {
            if binders.is_some() || !names.is_empty() || args.len() != 2 {
                return Err(Error::new(e.span, format!("{n} requires positional (local-resource, i32-index)")));
            }
            let ExprKind::Name(resource) = &args[0].kind else {
                return Err(Error::new(args[0].span, format!("{n} requires a bare local resource name")));
            };
            let index = self.resource_index(&args[1], scope)?;
            let op = if n == "scratch_read" {
                let slot = *scope.scratch.get(resource).ok_or_else(|| Error::new(args[0].span, format!("unknown local scratch slot '{resource}'")))?;
                Op::ScratchRead { slot, index }
            } else {
                let lane = *scope.sample_lanes.get(resource).ok_or_else(|| Error::new(args[0].span, format!("unknown local sample lane '{resource}'")))?;
                let address = if n == "sample_read_wrap" { SampleAddress::Wrap } else { SampleAddress::Clamp };
                Op::SampleRead { lane, index, address }
            };
            return Ok(vec![self.node(op, Type::F32, Rate::Sample, e.span)?]);
        }
        let wrapped = matches!(n.as_str(), "table_read_wrap" | "table_lerp_wrap" | "table_cycle")
            && !self.defs.functions.contains_key(n.as_str())
            && !scope.children.contains_key(n)
            && !scope.groups.contains_key(n);
        if (n == "table_read" || wrapped) && !self.defs.tables.is_empty() {
            let interpolation = n == "table_lerp_wrap";
            let cycle = n == "table_cycle";
            if binders.is_some() || !names.is_empty() || args.len() != (if interpolation { 3 } else { 2 }) {
                return Err(Error::new(
                    e.span,
                    if interpolation { format!("{n} requires positional (table-name, i32-index, f32-fraction)") } else if cycle { format!("{n} requires positional (table-name, f32-phase)") } else { format!("{n} requires positional (table-name, i32-index)") },
                ));
            }
            let ExprKind::Name(name) = &args[0].kind else {
                return Err(Error::new(
                    args[0].span,
                    format!("{n} first argument must be a static table name"),
                ));
            };
            let resource = self
                .defs
                .tables
                .iter()
                .position(|t| &t.name == name)
                .ok_or_else(|| Error::new(args[0].span, format!("unknown table '{name}'")))?
                as u32;
            let index = self.expr(&args[1], scope)?;
            if self.program.nodes[index].ty != if cycle { Type::F32 } else { Type::I32 } {
                return Err(Error::new(args[1].span, if cycle { "table_cycle phase must be f32".into() } else { format!("{n} index must be i32") }));
            }
            let mut rate = self.program.nodes[index].rate;
            let op = if cycle { Op::TableCycle { resource, phase: index } } else if interpolation {
                let fraction = self.expr(&args[2], scope)?;
                if self.program.nodes[fraction].ty != Type::F32 {
                    return Err(Error::new(args[2].span, "table_lerp_wrap fraction must be f32"));
                }
                rate = rate.max(self.program.nodes[fraction].rate);
                Op::TableLerpWrap { resource, index, fraction }
            } else if wrapped { Op::TableReadWrap { resource, index } } else { Op::TableRead { resource, index } };
            return Ok(vec![self.node(
                op,
                Type::F32,
                rate,
                e.span,
            )?]);
        }
        if position_call(n, self.defs) && !scope.children.contains_key(n) && !scope.groups.contains_key(n) {
            if binders.is_some() {
                return Err(Error::new(
                    e.span,
                    format!("let (...) binds the outputs of a node or voice group; '{n}' is not one"),
                ));
            }
            if !args.is_empty() || !names.is_empty() {
                return Err(Error::new(e.span, format!("{n}() takes no arguments")));
            }
            let Some(context) = self.voice.as_ref().filter(|v| v.member == scope.owner) else {
                return Err(Error::new(
                    e.span,
                    format!("{n}() can be called in the processor a voice group instantiates; pass it to a node or function as an argument"),
                ));
            };
            let (count, index) = (context.position.1, context.index);
            if n == "voice_count" {
                return Ok(vec![self.node(Op::Constant(Value::I32(count as i32)), Type::I32, Rate::Constant, e.span)?]);
            }
            return Ok(vec![index.expect("a voice that calls voice_index() has its index made before the group's sum")]);
        }
        let asked = n == "resting"
            && !self.defs.functions.contains_key("resting")
            && !scope.children.contains_key("resting")
            && !scope.groups.contains_key("resting");
        if asked {
            if binders.is_some() {
                return Err(Error::new(
                    e.span,
                    "let (...) binds the outputs of a node or voice group; 'resting' is not one",
                ));
            }
            return Ok(vec![self.asked(args, names, e.span, scope)?]);
        }
        let defs = self.defs;
        let declared = scope
            .children
            .get(n)
            .or_else(|| scope.groups.get(n).map(|(p, _)| p))
            .cloned();
        if declared.is_some() && self.resting {
            return Err(Error::new(
                e.span,
                "rest condition cannot call nodes or voice groups",
            ));
        }
        let instance = declared
            .as_deref()
            .and_then(|p| defs.processors.get(p).copied());
        match (instance, binders) {
            (None, Some(_)) if declared.is_none() => {
                return Err(Error::new(
                    e.span,
                    format!(
                        "let (...) binds the outputs of a node or voice group; '{n}' is not one"
                    ),
                ))
            }
            (None, _) => {}
            (Some(p), wanted) => {
                if !scope.children.contains_key(n) {
                    summable(declared.as_deref().unwrap_or(n), p)?;
                }
                let outputs: Vec<&str> =
                    ports(p, "output").iter().map(|f| f.name.as_str()).collect();
                if outputs.len() > 1 && wanted != Some(outputs.len()) {
                    return Err(Error::new(
                        e.span,
                        match wanted {
                            None => format!(
                                "'{n}' has {} outputs; bind them with let ({}) = {n}(...);",
                                outputs.len(),
                                listed(&outputs)
                            ),
                            Some(k) => format!(
                                "'{n}' has {} outputs ({}); this binds {k}",
                                outputs.len(),
                                listed(&outputs)
                            ),
                        },
                    ));
                }
                if outputs.len() == 1 && wanted.is_some_and(|k| k != 1) {
                    return Err(Error::new(
                        e.span,
                        format!("'{n}' has one output; this binds {}", wanted.unwrap_or(1)),
                    ));
                }
            }
        }
        let positional = |what: &str| -> Result<()> {
            match names.first() {
                None => Ok(()),
                Some((_, at)) => Err(Error::new(
                    *at,
                    format!("{what} takes positional arguments"),
                )),
            }
        };
        if n == "tap" {
            positional("'tap'")?;
            return Ok(vec![self.tap(args, e.span, scope)?]);
        }
        if n == "tap_lerp" && declared.is_none() && !defs.functions.contains_key("tap_lerp") {
            positional("'tap_lerp'")?;
            return Ok(vec![self.tap_lerp(args, e.span, scope)?]);
        }
        if matches!(n.as_str(), "changed" | "rising") && declared.is_none() && !defs.functions.contains_key(n.as_str()) {
            positional(&format!("'{n}'"))?;
            return Ok(vec![self.remembered(n, args, e.span, scope)?]);
        }
        if n == "every" {
            positional("'every'")?;
            return Ok(vec![self.every(args, e.span, scope)?]);
        }
        if scope.when > 0 && scope.groups.contains_key(n) {
            return Err(Error::new(
                e.span,
                format!("voice group '{n}' runs on every tick; call it outside the when block"),
            ));
        }
        let voices = scope.groups.get(n).map(|(_, count)| *count as usize);
        let mut values = Vec::new();
        for arg in args {
            values.push(match &arg.kind {
                ExprKind::List(items) => {
                    let Some(count) = voices else {
                        return Err(Error::new(
                            arg.span,
                            format!("a per-voice list is an argument of a voice group call; '{n}' is not a voice group"),
                        ));
                    };
                    if items.len() != count {
                        return Err(Error::new(
                            arg.span,
                            format!("voice group '{n}' has {count} voices; this list gives {} values", items.len()),
                        ));
                    }
                    let mut each = Vec::new();
                    for item in items {
                        each.push(self.expr(item, scope)?);
                    }
                    Arg::Each(each)
                }
                _ => Arg::One(self.expr(arg, scope)?),
            });
        }
        let ids: Vec<usize> = values.iter().map(|v| v.voice(0)).collect();
        if let Some(p) = instance {
            let inputs = ports(p, "input");
            let declared: Vec<&str> = inputs.iter().map(|f| f.name.as_str()).collect();
            let at = arrange(
                &p.name,
                "input",
                &declared,
                (0..args.len()).collect(),
                names,
                e.span,
            )?;
            if at.len() != inputs.len() {
                return Err(Error::new(
                    e.span,
                    match inputs.len() {
                        0 => format!("processor '{}' has no inputs; call it as {n}()", p.name),
                        k => format!(
                            "processor '{}' takes {k} input{} ({}); this call gives {}",
                            p.name,
                            if k == 1 { "" } else { "s" },
                            listed(&declared),
                            at.len()
                        ),
                    },
                ));
            }
            for (f, k) in inputs.iter().zip(at) {
                let each = match &values[k] {
                    Arg::One(id) => vec![*id],
                    Arg::Each(list) => list.clone(),
                };
                for (j, id) in each.into_iter().enumerate() {
                    let given = self.program.nodes[id].ty;
                    if given != f.ty {
                        let (at, which) = match &args[k].kind {
                            ExprKind::List(items) => (items[j].span, format!(" for voice {j}")),
                            _ => (
                                names.get(k).map_or(args[k].span, |(_, s)| *s),
                                String::new(),
                            ),
                        };
                        return Err(Error::new(
                            at,
                            format!(
                                "input '{}' of '{}' is {}; the argument{which} is {}",
                                f.name,
                                p.name,
                                spell(f.ty),
                                spell(given)
                            ),
                        ));
                    }
                }
            }
        }
        let id = {
            if n == "select" {
                positional("'select'")?;
                if ids.len() != 3
                    || self.program.nodes[ids[0]].ty != Type::Bool
                    || self.program.nodes[ids[1]].ty != self.program.nodes[ids[2]].ty
                {
                    return Err(Error::new(e.span, "select expects (bool, T, T)"));
                }
                let rate = ids
                    .iter()
                    .map(|id| self.program.nodes[*id].rate)
                    .max()
                    .unwrap();
                self.node(
                    Op::Select(ids[0], ids[1], ids[2]),
                    self.program.nodes[ids[1]].ty,
                    rate,
                    e.span,
                )?
            } else if n == "to_f32" {
                positional("'to_f32'")?;
                if ids.len() != 1 || self.program.nodes[ids[0]].ty != Type::I32 {
                    return Err(Error::new(e.span, "to_f32 expects one i32"));
                }
                self.node(
                    Op::ToF32(ids[0]),
                    Type::F32,
                    self.program.nodes[ids[0]].rate,
                    e.span,
                )?
            } else if n == "to_i32" {
                positional("'to_i32'")?;
                if ids.len() != 1 || self.program.nodes[ids[0]].ty != Type::F32 {
                    return Err(Error::new(e.span, "to_i32 expects one f32"));
                }
                self.node(
                    Op::Unary("to_i32".into(), ids[0]),
                    Type::I32,
                    self.program.nodes[ids[0]].rate,
                    e.span,
                )?
            } else if INTRINSICS.contains(&n.as_str()) {
                positional(&format!("built-in function '{n}'"))?;
                let ty = ids.first().map(|id| self.program.nodes[*id].ty);
                let whole = n == "abs" && ty == Some(Type::I32);
                if ids.len() != 1 || !(ty == Some(Type::F32) || whole) {
                    return Err(Error::new(
                        e.span,
                        if n == "abs" {
                            "built-in function 'abs' expects one argument, an f32 or an i32".to_string()
                        } else {
                            format!("built-in function '{n}' expects one f32 argument")
                        },
                    ));
                }
                self.node(
                    Op::Unary(n.clone(), ids[0]),
                    if whole { Type::I32 } else { Type::F32 },
                    self.program.nodes[ids[0]].rate,
                    e.span,
                )?
            } else if SELECTORS.contains(&n.as_str()) {
                positional(&format!("built-in function '{n}'"))?;
                let count = if n == "clamp" { 3 } else { 2 };
                let ty = ids.first().map(|id| self.program.nodes[*id].ty);
                if ids.len() != count
                    || !matches!(ty, Some(Type::F32 | Type::I32))
                    || ids.iter().any(|id| Some(self.program.nodes[*id].ty) != ty)
                {
                    return Err(Error::new(
                        e.span,
                        format!(
                            "built-in function '{n}' expects {} arguments of one type, all f32 or all i32; conversions are explicit",
                            if count == 3 { "three" } else { "two" }
                        ),
                    ));
                }
                let ty = ty.expect("the arguments were counted");
                let later = |l: &Self, a: usize, b: usize| {
                    l.program.nodes[a].rate.max(l.program.nodes[b].rate)
                };
                if n == "clamp" {
                    let (x, low, high) = (ids[0], ids[1], ids[2]);
                    if later(self, low, high) == Rate::Constant && !self.from_placeholder(low) && !self.from_placeholder(high) {
                        let shown = match (self.constant_value(low), self.constant_value(high)) {
                            (Some(Value::F32(l)), Some(Value::F32(h))) if !(l <= h) => {
                                Some(format!("{l} and {h}"))
                            }
                            (Some(Value::I32(l)), Some(Value::I32(h))) if l > h => {
                                Some(format!("{l} and {h}"))
                            }
                            _ => None,
                        };
                        if let Some(shown) = shown {
                            return Err(Error::new(
                                e.span,
                                format!("constant clamp bounds must satisfy lo <= hi; these are {shown}"),
                            ));
                        }
                    }
                    let rate = later(self, x, low);
                    let raised = self.node(Op::Binary("max".into(), x, low), ty, rate, e.span)?;
                    let rate = later(self, raised, high);
                    self.node(Op::Binary("min".into(), raised, high), ty, rate, e.span)?
                } else {
                    let rate = later(self, ids[0], ids[1]);
                    self.node(Op::Binary(n.clone(), ids[0], ids[1]), ty, rate, e.span)?
                }
            } else if let Some((processor, count)) = scope.groups.get(n).cloned() {
                if !scope.called.insert(n.clone()) {
                    return Err(Error::new(
                        e.span,
                        format!("voice group '{n}' is called more than once in one tick"),
                    ));
                }
                return self.group(
                    &processor,
                    &format!("{}.{}", scope.owner, n),
                    count,
                    values,
                    names,
                    e.span,
                );
            } else if let Some(processor) = scope.children.get(n).cloned() {
                if !scope.called.insert(n.clone()) {
                    return Err(Error::new(
                        e.span,
                        format!("stateful instance '{n}' is called more than once in one tick"),
                    ));
                }
                let (delays, groups) = (self.program.delay_writes.len(), self.program.voices.len());
                let inside = self.elements.len();
                let owner = match place {
                    Some(owner) => {
                        self.elements.push(n.clone());
                        owner
                    }
                    None => format!("{}.{}", scope.owner, n),
                };
                let outputs = self.processor(&processor, &owner, ids, names, e.span);
                self.elements.truncate(inside);
                let outputs = outputs?;
                if scope.when > 0 && self.program.delay_writes.len() > delays {
                    let held = &self.program.delays[self.program.delay_writes[delays].slot].name;
                    return Err(Error::new(
                            e.span,
                            format!("node '{n}' writes delay '{held}' on every tick, so it cannot run inside a when block"),
                        ));
                }
                if scope.when > 0 && self.program.voices.len() > groups {
                    return Err(Error::new(
                            e.span,
                            format!(
                                "node '{n}' contains voice group '{}', which runs on every tick, so it cannot run inside a when block",
                                self.program.voices[groups].name
                            ),
                        ));
                }
                return Ok(outputs);
            } else {
                if BUILTINS.contains(&n.as_str()) {
                    positional(&format!("built-in function '{n}'"))?;
                }
                let ids = match defs.functions.get(n.as_str()) {
                    Some(f) => {
                        let declared: Vec<&str> =
                            f.args.iter().map(|(a, _, _)| a.as_str()).collect();
                        arrange(n, "argument", &declared, ids, names, e.span)?
                    }
                    None => ids,
                };
                self.function(n, ids, e.span)?
            }
        };
        Ok(vec![id])
    }

    fn local(
        &mut self,
        name: &str,
        ty: Option<Type>,
        e: &Expr,
        span: Span,
        scope: &mut Scope,
    ) -> Result<()> {
        let id = self.expr(e, scope)?;
        if ty.is_some_and(|t| t != self.program.nodes[id].ty) {
            return Err(Error::new(span, "local type does not match expression"));
        }
        bind(scope, self.constants, name, id, span)
    }

    fn function(&mut self, name: &str, args: Vec<usize>, span: Span) -> Result<usize> {
        self.charge(span)?;
        if self.functions.iter().any(|n| n == name) {
            return Err(Error::new(
                span,
                format!("recursive function '{name}' is outside the realtime subset"),
            ));
        }
        if self.functions.len() >= 32 {
            return Err(Error::new(span, "function expansion depth exceeds 32"));
        }
        let defs = self.defs;
        let f = *defs.functions.get(name).ok_or_else(|| {
            Error::new(
                span,
                format!("unknown call '{name}'; external calls are forbidden"),
            )
        })?;
        let builtin = BUILTINS.contains(&name);
        let typed = f.args.len() == args.len()
            && f.args
                .iter()
                .zip(&args)
                .all(|((_, ty, _), arg)| self.program.nodes[*arg].ty == *ty);
        if builtin && !typed {
            return Err(Error::new(
                span,
                format!("built-in function '{name}' expects one f32 argument"),
            ));
        }
        if f.args.len() != args.len() {
            return Err(Error::new(
                span,
                format!("'{name}' expects {} arguments", f.args.len()),
            ));
        }
        self.functions.push(name.into());
        let (site, constants) = (self.site, self.constants);
        if builtin {
            self.site = Some(span);
            self.constants = &defs.none;
        }
        let result = self.inline(f, args, span);
        self.site = site;
        self.constants = constants;
        self.functions.pop();
        if builtin {
            return result.map_err(|e| {
                Error::new(
                    span,
                    format!("{} (in built-in function '{name}')", e.message),
                )
            });
        }
        result
    }

    fn inline(&mut self, f: &Function, args: Vec<usize>, span: Span) -> Result<usize> {
        let mut scope = self.scope("", &f.body, None)?;
        for ((n, ty, s), arg) in f.args.iter().zip(args) {
            if self.program.nodes[arg].ty != *ty {
                return Err(Error::new(span, format!("argument '{n}' requires {ty:?}")));
            }
            bind(&mut scope, self.constants, n, arg, *s)?;
        }
        self.pure(f, &f.body, &mut scope, false)?
            .ok_or_else(|| Error::new(f.span, "function needs a return value"))
    }

    fn pure(
        &mut self,
        f: &Function,
        body: &[Statement],
        scope: &mut Scope,
        looped: bool,
    ) -> Result<Option<usize>> {
        let mut result = None;
        for stmt in body {
            if result.is_some() {
                return Err(Error::new(
                    stmt.span,
                    "return must be the final function statement",
                ));
            }
            match &stmt.kind {
                StatementKind::Let(n, ty, e, s) => self.local(n, *ty, e, *s, scope)?,
                StatementKind::Var(n, ty, e, s) => {
                    self.local(n, *ty, e, *s, scope)?;
                    scope.locals.insert(n.clone(), Some(scope.when));
                }
                StatementKind::Return(_) if looped => return Err(Error::new(
                    Span {
                        start: stmt.span.start,
                        end: stmt.span.start + 6,
                    },
                    "a function returns once, after its loops; carry the value out with a let mut declared before the loop and return that",
                )),
                StatementKind::Return(e) => {
                    let id = self.expr(e, scope)?;
                    if self.program.nodes[id].ty != f.ty {
                        return Err(Error::new(e.span, "function return type mismatch"));
                    }
                    result = Some(id);
                }
                StatementKind::Assign(n, next, e, s) => {
                    if !*next && f.args.iter().any(|(argument, _, _)| argument == n) {
                        return Err(Error::new(
                            *s,
                            format!("'{n}' is an argument of the function and cannot be given a new value; copy it into a local declared with let mut and assign that"),
                        ));
                    }
                    if *next || !matches!(scope.locals.get(n), Some(Some(_))) {
                        let message = if !*next && scope.values.contains_key(n) {
                            immutable_local_assignment(n)
                        } else {
                            "functions are pure; assignment is forbidden".into()
                        };
                        return Err(Error::new(*s, message));
                    }
                    let value = self.expr(e, scope)?;
                    let held = self.program.nodes[scope.values[n]].ty;
                    let ty = self.program.nodes[value].ty;
                    if held != ty {
                        return Err(Error::new(
                            *s,
                            format!("mutable local '{n}' is {}; the value is {}", spell(held), spell(ty)),
                        ));
                    }
                    scope.values.insert(n.clone(), value);
                }
                StatementKind::Bind(_, _) => {
                    return Err(Error::new(
                        stmt.span,
                        "let (...) binds the outputs of a node or voice group; functions have none",
                    ))
                }
                StatementKind::When(..) => return Err(Error::new(
                    Span {
                        start: stmt.span.start,
                        end: stmt.span.start + 4,
                    },
                    "a when block updates state, so it belongs in a processor; functions are pure",
                )),
                StatementKind::Completion(_) => {
                    return Err(Error::new(
                        stmt.span,
                        "completion belongs in the selected root processor, not a function",
                    ))
                }
                StatementKind::ScratchStore(..) => return Err(Error::new(stmt.span, "scratch stores belong in a processor's process block")),
                StatementKind::For(index, named, low, high, inner) => {
                    let previous = self.in_function_loop;
                    self.in_function_loop = true;
                    let result = self.repeat(
                        (index, *named, low, high),
                        inner,
                        stmt.span,
                        scope,
                        &mut |l, inner, scope| l.pure(f, inner, scope, true).map(|_| ()),
                    );
                    self.in_function_loop = previous;
                    result?;
                }
            }
        }
        Ok(result)
    }

    fn resource_index(&mut self, e: &Expr, scope: &mut Scope) -> Result<usize> {
        let index = self.expr(e, scope)?;
        if self.program.nodes[index].ty != Type::I32 {
            return Err(Error::new(e.span, "resource index must be i32"));
        }
        Ok(index)
    }

    fn statements(
        &mut self,
        body: &[Statement],
        scope: &mut Scope,
        at: &mut Body<'_>,
    ) -> Result<()> {
        for stmt in body {
            match &stmt.kind {
                StatementKind::Let(n, ty, e, s) => {
                    self.local(n, *ty, e, *s, scope)?;
                    scope.locals.insert(n.clone(), None);
                }
                StatementKind::Var(n, ty, e, s) => {
                    self.local(n, *ty, e, *s, scope)?;
                    scope.locals.insert(n.clone(), Some(scope.when));
                }
                StatementKind::Bind(binders, e) => {
                    let values = self.bound(e, binders.len(), scope)?;
                    for (b, id) in binders.iter().zip(values) {
                        if let Some(n) = &b.name {
                            if b.ty.is_some_and(|t| t != self.program.nodes[id].ty) {
                                return Err(Error::new(
                                    b.span,
                                    "local type does not match expression",
                                ));
                            }
                            bind(scope, self.constants, n, id, b.span)?;
                            scope.locals.insert(n.clone(), None);
                        }
                    }
                }
                StatementKind::Assign(n, next, e, s) => {
                    if scope.when > 0 && *next && scope.delays.contains_key(n) {
                        return Err(Error::new(
                            *s,
                            format!("delay '{n}' is written on every tick; write it outside the when block"),
                        ));
                    }
                    if scope.when > 0 && !*next && at.outputs.iter().any(|o| &o.name == n) {
                        return Err(Error::new(
                            *s,
                            format!("output '{n}' is assigned on every tick; assign it outside the when block"),
                        ));
                    }
                    let value = self.expr(e, scope)?;
                    if let (true, Some(&delay)) = (*next, scope.delays.get(n)) {
                        if self.program.delay_writes.iter().any(|w| w.slot == delay) {
                            return Err(Error::new(
                                *s,
                                format!("delay '{n}' is written more than once in one tick"),
                            ));
                        }
                        if self.program.nodes[value].ty != Type::F32 {
                            return Err(Error::new(*s, "delay write must be sample/f32"));
                        }
                        self.program.delay_writes.push(Write {
                            slot: delay,
                            value,
                            span: *s,
                            owner: at.owner.clone(),
                        });
                    } else if *next {
                        let slot = *scope.states.get(n).ok_or_else(|| {
                            Error::new(*s, "next-state assignment requires owned state")
                        })?;
                        if !at.written.insert(slot) {
                            return Err(Error::new(
                                *s,
                                "multiple next-state assignments are ambiguous",
                            ));
                        }
                        if self.program.states[slot].initial.ty() != self.program.nodes[value].ty {
                            return Err(Error::new(*s, "next-state type mismatch"));
                        }
                        self.program.writes.push(Write {
                            slot,
                            value,
                            span: *s,
                            owner: at.owner.clone(),
                        });
                    } else if let Some(k) = at.outputs.iter().position(|o| &o.name == n) {
                        if at.results[k].is_some() {
                            return Err(Error::new(*s, "output assigned more than once"));
                        }
                        let ty = self.program.nodes[value].ty;
                        if ty != at.outputs[k].ty {
                            return Err(Error::new(
                                *s,
                                match at.outputs[k].ty {
                                    Type::F32 => "output must be f32".to_string(),
                                    want => format!(
                                        "output '{n}' is {}; the value is {}",
                                        spell(want),
                                        spell(ty)
                                    ),
                                },
                            ));
                        }
                        at.results[k] = Some(value);
                    } else {
                        let ty = self.program.nodes[value].ty;
                        let problem = match scope.locals.get(n) {
                            None => Some("only output uses '='; state uses '<-' and locals are immutable".to_string()),
                            Some(None) => Some(immutable_local_assignment(n)),
                            Some(Some(depth)) if *depth != scope.when => Some(format!("mutable local '{n}' is declared outside this when block and cannot be assigned inside it; a value kept on some ticks is a state, written with '<-'")),
                            Some(Some(_)) => {
                                let held = self.program.nodes[scope.values[n]].ty;
                                (held != ty).then(|| format!("mutable local '{n}' is {}; the value is {}", spell(held), spell(ty)))
                            }
                        };
                        if let Some(problem) = problem {
                            return Err(Error::new(*s, problem));
                        }
                        scope.values.insert(n.clone(), value);
                    }
                }
                StatementKind::Return(e) => {
                    return Err(Error::new(
                        e.span,
                        "processor uses named output, not return",
                    ))
                }
                StatementKind::ScratchStore(name, span, values) => {
                    let slot = *scope.scratch.get(name).ok_or_else(|| Error::new(*span, format!("scratch store requires a local scratch slot, found '{name}'")))?;
                    if !at.scratch_written.insert(slot) {
                        return Err(Error::new(*span, format!("scratch slot '{name}' is written more than once in one tick")));
                    }
                    let [index, value] = values.as_ref();
                    let index = self.resource_index(index, scope)?;
                    let value_node = self.expr(value, scope)?;
                    if self.program.nodes[value_node].ty != Type::F32 {
                        return Err(Error::new(value.span, "scratch store value must be sample/f32"));
                    }
                    self.program.scratch_writes.push(ScratchWrite {
                        slot, index, value: value_node, when: None, span: *span, owner: at.owner.clone(),
                    });
                }
                StatementKind::When(condition, inner) => self.when(condition, inner, scope, at)?,
                StatementKind::For(index, named, low, high, inner) => self.repeat(
                    (index, *named, low, high),
                    inner,
                    stmt.span,
                    scope,
                    &mut |l, inner, scope| l.statements(inner, scope, at),
                )?,
                StatementKind::Completion(c) => {
                    let member = self.voice.as_ref().filter(|voice| voice.member == at.owner);
                    let correct_scope = if c.voice {
                        member.is_some()
                    } else {
                        self.processors.len() == 1 && self.voice.is_none()
                    };
                    if scope.when != 0 || !correct_scope {
                        return Err(Error::new(
                            stmt.span,
                            if c.voice {
                                "voice_completion must be unconditional in a direct voice member"
                            } else {
                                "completion must be unconditional in the selected root"
                            },
                        ));
                    }
                    let mut controls = [0; 2];
                    for ((name, span), index) in c.controls.iter().zip(&mut controls) {
                        *index = self.program.params.iter().position(|p| {
                            p.owner == at.owner && p.name == format!("{}.{}", at.owner, name)
                        }).filter(|index| !c.voice || member.is_some_and(|v| v.notes.contains(index)))
                            .ok_or_else(|| Error::new(*span, if c.voice {
                                format!("voice_completion control '{name}' must be a bare f32 note of this member")
                            } else {
                                format!("completion control '{name}' must be a bare f32 root parameter")
                            }))?;
                    }
                    if controls[0] == controls[1] {
                        return Err(Error::new(
                            c.controls[1].1,
                            "completion controls must be distinct",
                        ));
                    }
                    for ((_, span), index) in c.controls.iter().zip(controls) {
                        if self
                            .program
                            .param_info
                            .get(&index)
                            .is_some_and(|i| i.range.is_some() || i.steps.is_some())
                        {
                            return Err(Error::new(
                                *span,
                                "completion controls cannot have a range or steps",
                            ));
                        }
                    }
                    let mut roots = [0; 3];
                    for ((e, ty), root) in c
                        .expressions
                        .iter()
                        .zip([Type::Bool, Type::F32, Type::F32])
                        .zip(&mut roots)
                    {
                        *root = self.expr(e, scope)?;
                        if self.program.nodes[*root].ty != ty {
                            return Err(Error::new(
                                e.span,
                                "completion expressions must have types BOOL/F32/F32",
                            ));
                        }
                    }
                    let observation = CompletionObservation {
                        complete: roots[0],
                        on_token: roots[1],
                        off_token: roots[2],
                        on_parameter: controls[0],
                        off_parameter: controls[1],
                        span: stmt.span,
                    };
                    if c.voice {
                        self.voice.as_mut().expect("admitted voice member").completion = Some(observation);
                    } else {
                        self.program.completion = Some(observation);
                    }
                }
            }
        }
        Ok(())
    }

    fn repeat(
        &mut self,
        header: (&str, Span, &Expr, &Expr),
        inner: &[Statement],
        span: Span,
        scope: &mut Scope,
        copy: &mut dyn FnMut(&mut Self, &[Statement], &mut Scope) -> Result<()>,
    ) -> Result<()> {
        let (index, named, low, high) = header;
        if index == "sample_rate"
            || self.constants.contains_key(index)
            || scope.values.contains_key(index)
            || scope.reserved.contains(index)
            || scope.indices.contains_key(index)
        {
            return Err(Error::new(
                named,
                format!("duplicate or reserved name '{index}'"),
            ));
        }
        let mut bound = |e: &Expr| -> Result<i32> {
            match self.arithmetic(e, &scope.indices, BOUND)? {
                Value::I32(v) => Ok(v),
                other => Err(Error::new(
                    e.span,
                    format!("{BOUND}; this one is {}", spell(other.ty())),
                )),
            }
        };
        let (first, end) = (bound(low)?, bound(high)?);
        if first < 0 {
            return Err(Error::new(
                low.span,
                format!("the range of a for starts at 0 or above; this one starts at {first}"),
            ));
        }
        if end <= first {
            return Err(Error::new(
                high.span,
                format!("the range of a for holds at least one value; {first}..{end} holds none"),
            ));
        }
        let values = i64::from(end) - i64::from(first);
        if values > i64::from(MAX_ARRAY) {
            return Err(Error::new(
                high.span,
                format!("a for is unrolled when compiling, so its range holds at most {MAX_ARRAY} values; {first}..{end} holds {values}"),
            ));
        }
        let mark = scope.bound.len();
        for value in first..end {
            scope.indices.insert(index.to_string(), value);
            let lowered = self
                .charge(span)
                .and_then(|()| copy(self, inner, scope));
            scope.indices.remove(index);
            if let Err(mut e) = lowered {
                let plain = e
                    .message
                    .strip_prefix("stateful instance '")
                    .and_then(|rest| rest.strip_suffix("' is called more than once in one tick"))
                    .filter(|f| value > first && !f.contains('['))
                    .and_then(|f| scope.children.get(f).map(|processor| (f, processor)));
                e.message = match plain {
                    Some((f, processor)) => format!(
                        "{} (in the for body with {index} = {value}; to run one node per copy, declare node {f}: {processor}[{values}]; and call one element in each copy)",
                        e.message
                    ),
                    None => format!("{} (in the for body with {index} = {value})", e.message),
                };
                return Err(e);
            }
            for name in scope.bound.split_off(mark) {
                scope.values.remove(&name);
                scope.locals.remove(&name);
                scope.gone.insert(name);
            }
        }
        Ok(())
    }

    fn when(
        &mut self,
        condition: &Expr,
        inner: &[Statement],
        scope: &mut Scope,
        at: &mut Body<'_>,
    ) -> Result<()> {
        let c = self.expr(condition, scope)?;
        let ty = self.program.nodes[c].ty;
        if ty != Type::Bool {
            return Err(Error::new(
                condition.span,
                format!("a when condition must be bool; this one is {}", spell(ty)),
            ));
        }
        let mark = scope.bound.len();
        let writes = self.program.writes.len();
        let scratch = self.program.scratch_writes.len();
        scope.when += 1;
        let lowered = self.statements(inner, scope, at);
        scope.when -= 1;
        lowered?;
        for name in scope.bound.split_off(mark) {
            scope.values.remove(&name);
            scope.locals.remove(&name);
        }
        for w in writes..self.program.writes.len() {
            let (slot, value, span) = (
                self.program.writes[w].slot,
                self.program.writes[w].value,
                self.program.writes[w].span,
            );
            let ty = self.program.states[slot].initial.ty();
            let held = self.node(Op::State(slot), ty, Rate::Sample, span)?;
            let rate = [c, value, held]
                .iter()
                .map(|i| self.program.nodes[*i].rate)
                .max()
                .unwrap_or(Rate::Sample);
            self.program.writes[w].value = self.node(Op::Select(c, value, held), ty, rate, span)?;
        }
        for w in scratch..self.program.scratch_writes.len() {
            let guard = if let Some(inner) = self.program.scratch_writes[w].when {
                let rate = self.program.nodes[c].rate.max(self.program.nodes[inner].rate);
                self.node(Op::Binary("&&".into(), c, inner), Type::Bool, rate, condition.span)?
            } else {
                c
            };
            self.program.scratch_writes[w].when = Some(guard);
        }
        Ok(())
    }

    fn processor(
        &mut self,
        name: &str,
        owner: &str,
        args: Vec<usize>,
        names: &[(String, Span)],
        span: Span,
    ) -> Result<Vec<usize>> {
        self.expanded(name, owner, args, names, span).map_err(|mut e| {
            if name.ends_with(')') && !e.message.contains(" (in the instance ") {
                e.message.push_str(&format!(" (in the instance {name})"));
            }
            e
        })
    }

    fn expanded(
        &mut self,
        name: &str,
        owner: &str,
        args: Vec<usize>,
        names: &[(String, Span)],
        span: Span,
    ) -> Result<Vec<usize>> {
        self.charge(span)?;
        if self.processors.iter().any(|n| n == name) {
            return Err(Error::new(
                span,
                format!("recursive processor '{name}' creates an invalid composition cycle"),
            ));
        }
        if self.processors.len() >= 32 {
            return Err(Error::new(span, "processor expansion depth exceeds 32"));
        }
        let defs = self.defs;
        let p = *defs
            .processors
            .get(name)
            .ok_or_else(|| Error::new(span, format!("unknown processor '{name}'")))?;
        if let Some(declaration) = completion_statement(p)? {
            let StatementKind::Completion(completion) = &declaration.kind else {
                unreachable!("completion_statement returns a completion declaration");
            };
            if completion.voice {
                if !self.voice.as_ref().is_some_and(|v| v.root && v.member == owner) {
                    return Err(Error::new(
                        declaration.span,
                        "voice_completion belongs only to a direct voice member",
                    ));
                }
            } else if !self.processors.is_empty() || self.voice.is_some() {
                return Err(Error::new(span, format!(
                    "reachable child/voice '{name}' declares completion at bytes {}..{}; completion belongs only to the selected root",
                    declaration.span.start, declaration.span.end
                )));
            } else {
                self.check_completion_graph(p, declaration.span)?;
            }
        }
        let inputs = ports(p, "input");
        let outputs = ports(p, "output");
        if inputs.len() > MAX_PORTS || outputs.len() > MAX_PORTS {
            return Err(Error::new(
                p.span,
                format!("a processor has at most {MAX_PORTS} inputs and {MAX_PORTS} outputs"),
            ));
        }
        if outputs.is_empty() {
            return Err(Error::new(p.span, "processor requires at least one output"));
        }
        let declared: Vec<&str> = inputs.iter().map(|f| f.name.as_str()).collect();
        let args = arrange(name, "input", &declared, args, names, span)?;
        if inputs.len() != args.len() {
            return Err(Error::new(
                span,
                match inputs.len() {
                    0 => format!(
                        "processor '{name}' has no inputs; call it as {}()",
                        owner.rsplit('.').next().unwrap_or(name)
                    ),
                    k => format!(
                        "processor '{name}' takes {k} input{} ({}); this call gives {}",
                        if k == 1 { "" } else { "s" },
                        listed(&declared),
                        args.len()
                    ),
                },
            ));
        }
        let voice_root = self
            .voice
            .as_mut()
            .is_some_and(|v| std::mem::replace(&mut v.root, false));
        if !voice_root && p.fields.iter().any(|f| f.kind == "note") {
            return Err(Error::new(
                span,
                format!("processor '{name}' declares notes; instantiate it with voices"),
            ));
        }
        if !voice_root && uses_position(p, self.defs).1 {
            return Err(Error::new(
                span,
                format!("processor '{name}' calls voice_index() or voice_count(); instantiate it with voices, or pass the value to it as an input"),
            ));
        }
        let position = if voice_root { self.voice.as_ref().map(|v| v.position) } else { None };
        if self.voice.is_some() {
            if let Some((_, _, _, s)) = p.groups.first() {
                return Err(Error::new(
                    *s,
                    format!("voice groups do not nest: '{name}' declares voices inside a voice"),
                ));
            }
        }
        if let (Some(element), Some((_, _, _, s))) = (self.elements.last(), p.groups.first()) {
            return Err(Error::new(
                *s,
                format!("a node array cannot hold voice groups: '{name}' declares voices inside '{element}'"),
            ));
        }
        self.processors.push(name.into());
        let mut scope = self.scope(owner, &p.body, p.rest.as_ref())?;
        let mut note = 0;
        let mut input = 0;
        let results: Vec<Option<usize>> = vec![None; outputs.len()];
        for f in &p.fields {
            if scope.values.contains_key(&f.name)
                || scope.reserved.contains(&f.name)
                || self.constants.contains_key(&f.name)
                || f.name == "sample_rate"
            {
                return Err(Error::new(f.span, "duplicate/reserved field name"));
            }
            match f.kind.as_str() {
                "input" | "output" => {
                    if f.init.is_some() {
                        return Err(Error::new(f.span, "ports cannot have initializers"));
                    }
                    if f.kind == "input" {
                        let given = self.program.nodes[args[input]].ty;
                        if given != f.ty {
                            return Err(Error::new(
                                span,
                                format!(
                                    "input '{}' of '{name}' is {}; the argument is {}",
                                    f.name,
                                    spell(f.ty),
                                    spell(given)
                                ),
                            ));
                        }
                        bind(&mut scope, self.constants, &f.name, args[input], f.span)?;
                        input += 1;
                    } else {
                        scope.reserved.insert(f.name.clone());
                    }
                }
                "note" => {
                    if f.ty != Type::F32 {
                        return Err(Error::new(f.span, "notes are f32"));
                    }
                    self.initial(f, position)?;
                    let index = self
                        .voice
                        .as_ref()
                        .expect("a voice root has a voice context")
                        .notes[note];
                    note += 1;
                    let id = self.node(Op::Parameter(index), Type::F32, Rate::Parameter, f.span)?;
                    bind(&mut scope, self.constants, &f.name, id, f.span)?;
                }
                "param" if self.voice.is_some() => {
                    if f.ty != Type::F32 {
                        return Err(Error::new(f.span, "initial parameters support only f32"));
                    }
                    let v = self.initial(f, position)?;
                    let context = self.voice.as_ref().expect("checked above");
                    let relative = owner
                        .strip_prefix(context.member.as_str())
                        .unwrap_or(owner)
                        .to_string();
                    let key = format!("{relative}.{}", f.name);
                    let index = match context.shared.get(&key) {
                        Some(&index) => index,
                        None => {
                            if self.program.params.len() >= 1024 {
                                return Err(Error::new(f.span, "parameter count exceeds 1024"));
                            }
                            let group_owner = format!("{}{relative}", context.group);
                            let index = self.program.params.len();
                            let info = self.param_info(f, v, position)?;
                            self.program.params.push(Slot {
                                name: format!("{group_owner}.{}", f.name),
                                owner: group_owner,
                                initial: v,
                                span: f.span,
                            });
                            if let Some(info) = info {
                                self.program.param_info.insert(index, info);
                            }
                            self.voice
                                .as_mut()
                                .expect("checked above")
                                .shared
                                .insert(key, index);
                            index
                        }
                    };
                    let id = self.read_param(index, f.span)?;
                    bind(&mut scope, self.constants, &f.name, id, f.span)?;
                }
                "state" | "param" => {
                    let v = self.initial(f, position)?;
                    let slot = Slot {
                        name: format!("{owner}.{}", f.name),
                        owner: owner.into(),
                        initial: v,
                        span: f.span,
                    };
                    let (op, rate) = if f.kind == "state" {
                        if self.program.states.len() >= 1024 {
                            return Err(Error::new(f.span, self.state_bound()));
                        }
                        let index = self.program.states.len();
                        self.program.states.push(slot);
                        scope.states.insert(f.name.clone(), index);
                        (Op::State(index), Rate::Sample)
                    } else {
                        if f.ty != Type::F32 {
                            return Err(Error::new(f.span, "initial parameters support only f32"));
                        }
                        if self.program.params.len() >= 1024 {
                            return Err(Error::new(f.span, "parameter count exceeds 1024"));
                        }
                        let index = self.program.params.len();
                        let info = self.param_info(f, v, position)?;
                        self.program.params.push(slot);
                        if let Some(info) = info {
                            self.program.param_info.insert(index, info);
                        }
                        (Op::Parameter(index), Rate::Parameter)
                    };
                    let id = match op {
                        Op::Parameter(index) => self.read_param(index, f.span)?,
                        op => self.node(op, f.ty, rate, f.span)?,
                    };
                    bind(&mut scope, self.constants, &f.name, id, f.span)?;
                }
                "delay" => {
                    if f.ty != Type::F32 {
                        return Err(Error::new(f.span, "delay state holds sample/f32 values"));
                    }
                    if self.program.delays.len() >= MAX_DELAYS {
                        return Err(Error::new(
                            f.span,
                            format!("delay count exceeds {MAX_DELAYS}"),
                        ));
                    }
                    scope
                        .delays
                        .insert(f.name.clone(), self.program.delays.len());
                    scope.reserved.insert(f.name.clone());
                    let capacity = self.count(
                        f.capacity.as_ref().expect("the parser gives every delay a capacity"),
                        &CAPACITY,
                    )?;
                    self.program.delays.push(Delay {
                        name: format!("{owner}.{}", f.name),
                        owner: owner.into(),
                        capacity,
                        span: f.span,
                    });
                }
                "sample_lane" => {
                    let lane = self.program.sample_lanes.len() as u32;
                    scope.sample_lanes.insert(f.name.clone(), lane);
                    scope.reserved.insert(f.name.clone());
                    self.program.sample_lanes.push(format!("{owner}.{}", f.name));
                    self.program.sample_bank = SampleBankShape::new(lane + 1, 3);
                }
                "scratch" => {
                    if f.ty != Type::F32 {
                        return Err(Error::new(f.span, "scratch holds sample/f32 values"));
                    }
                    let capacity = self.count(f.capacity.as_ref().expect("scratch has a capacity"), &SCRATCH_CAPACITY)?;
                    scope.scratch.insert(f.name.clone(), self.program.scratch.len());
                    scope.reserved.insert(f.name.clone());
                    self.program.scratch.push(ScratchSlot {
                        name: format!("{owner}.{}", f.name), owner: owner.into(), capacity, span: f.span,
                    });
                }
                _ => unreachable!(),
            }
        }
        for (n, child, s) in &p.children {
            if scope.values.contains_key(n)
                || scope.reserved.contains(n)
                || self.constants.contains_key(n)
                || n == "sample_rate"
                || self.defs.functions.contains_key(n.as_str())
                || matches!(n.as_str(), "select" | "to_f32")
            {
                return Err(Error::new(*s, "duplicate/reserved node name"));
            }
            scope.reserved.insert(n.clone());
            scope.children.insert(n.clone(), child.clone());
        }
        for (n, element, count, s) in &p.arrays {
            if scope.values.contains_key(n)
                || scope.reserved.contains(n)
                || self.constants.contains_key(n)
                || n == "sample_rate"
                || self.defs.functions.contains_key(n.as_str())
                || matches!(n.as_str(), "select" | "to_f32")
                || CALLEES.contains(&n.as_str())
            {
                return Err(Error::new(*s, "duplicate/reserved node name"));
            }
            let count = self.count(count, &ARRAY)?;
            let found = defs
                .processors
                .get(element.as_str())
                .filter(|_| count >= 2)
                .and_then(|inner| identified(inner, defs));
            if let Some((declaring, param, id)) = found {
                return Err(Error::new(
                    *s,
                    format!("node array '{n}' has {count} elements and '{declaring}' declares parameter '{param}' with id {id}; an id names one parameter, so declare the knob in the processor that owns the array and pass it to each element"),
                ));
            }
            scope.reserved.insert(n.clone());
            scope.arrays.insert(n.clone(), (element.clone(), count));
            for k in 0..count {
                scope.children.insert(format!("{n}[{k}]"), element.clone());
            }
        }
        for (n, group, count, s) in &p.groups {
            if scope.values.contains_key(n)
                || scope.reserved.contains(n)
                || self.constants.contains_key(n)
                || n == "sample_rate"
                || self.defs.functions.contains_key(n.as_str())
                || matches!(n.as_str(), "select" | "to_f32")
            {
                return Err(Error::new(*s, "duplicate/reserved node name"));
            }
            scope.reserved.insert(n.clone());
            let count = self.count(count, &VOICES)?;
            scope.groups.insert(n.clone(), (group.clone(), count));
        }
        let asks = !self.defs.functions.contains_key("resting") && p.rest.as_ref().is_some_and(asks_resting);
        let at_start = (p.rest.is_some() && (asks || !voice_root)).then(|| scope.clone());
        if let (true, false, Some(condition)) = (voice_root, asks, &p.rest) {
            let rest = self.rest_condition(condition, &mut scope, false)?;
            self.voice
                .as_mut()
                .expect("a voice root has a voice context")
                .rest = Some(rest);
        }
        let mut body = Body {
            owner: owner.into(),
            outputs,
            results,
            written: HashSet::new(),
            scratch_written: HashSet::new(),
        };
        self.statements(&p.body, &mut scope, &mut body)?;
        let Body {
            outputs, results, ..
        } = body;
        for (n, _, s) in &p.children {
            if !scope.called.contains(n) {
                return Err(Error::new(
                    *s,
                    format!("node '{n}' must execute exactly once per tick"),
                ));
            }
        }
        for (n, _, _, s) in &p.arrays {
            let count = scope.arrays[n].1;
            if let Some(k) = (0..count).find(|k| !scope.called.contains(&format!("{n}[{k}]"))) {
                return Err(Error::new(
                    *s,
                    format!("node '{n}[{k}]' must execute exactly once per tick"),
                ));
            }
        }
        for (n, _, _, s) in &p.groups {
            if !scope.called.contains(n) {
                return Err(Error::new(
                    *s,
                    format!("voice group '{n}' must execute exactly once per tick"),
                ));
            }
        }
        for f in p.fields.iter().filter(|f| f.kind == "delay") {
            let delay = scope.delays[&f.name];
            if !self.program.delay_writes.iter().any(|w| w.slot == delay) {
                return Err(Error::new(
                    f.span,
                    format!(
                        "delay '{}' must be written exactly once per tick with '{} <- value;'",
                        f.name, f.name
                    ),
                ));
            }
        }
        if let (Some(mut at_start), Some(condition)) = (at_start, &p.rest) {
            if voice_root {
                let rest = self.rest_condition(condition, &mut at_start, false)?;
                self.voice
                    .as_mut()
                    .expect("a voice root has a voice context")
                    .rest = Some(rest);
            } else {
                for f in p.fields.iter().filter(|f| f.kind == "input") {
                    at_start.values.remove(&f.name);
                }
                self.rests.insert(
                    owner.to_string(),
                    Rest::Pending(Box::new(at_start), condition),
                );
            }
        }
        self.processors.pop();
        results
            .into_iter()
            .zip(&outputs)
            .map(|(value, o)| {
                value.ok_or_else(|| match outputs.len() {
                    1 => Error::new(p.span, "output is uninitialized"),
                    _ => Error::new(o.span, format!("output '{}' is uninitialized", o.name)),
                })
            })
            .collect()
    }

    fn rest_condition(&mut self, condition: &Expr, scope: &mut Scope, node: bool) -> Result<usize> {
        let before = self.program.nodes.len();
        let outer = std::mem::replace(&mut self.resting, true);
        let rest = self.expr(condition, scope).map_err(|mut e| {
            let unknown = e
                .message
                .strip_prefix("undefined value '")
                .and_then(|rest| rest.split('\'').next())
                .map(str::to_string);
            if let Some(name) = unknown {
                e.message = if node {
                    format!(
                        "the rest condition of a node can read only the node's state and parameters, constants and sample_rate, and ask resting(...) of its own nodes; '{name}' is not one of them"
                    )
                } else {
                    format!(
                        "rest condition can read only the voice's state, notes, parameters and inputs, constants and sample_rate; '{name}' is not one of them"
                    )
                };
            }
            e
        })?;
        self.resting = outer;
        if self.program.nodes[rest].ty != Type::Bool {
            return Err(Error::new(condition.span, "rest condition must be bool"));
        }
        if !scope.called.is_empty() {
            return Err(Error::new(
                condition.span,
                "rest condition cannot call nodes or voice groups",
            ));
        }
        let mut pending = vec![rest];
        let mut seen = HashSet::new();
        while let Some(id) = pending.pop() {
            if id < before || !seen.insert(id) {
                continue;
            }
            match self.program.nodes[id].op {
                Op::Tap(..) => {
                    return Err(Error::new(
                        condition.span,
                        "rest condition cannot tap a delay",
                    ))
                }
                ref op => pending.extend(op.deps()),
            }
        }
        Ok(rest)
    }

    fn asked(&mut self, args: &[Expr], names: &[(String, Span)], span: Span, scope: &Scope) -> Result<usize> {
        if !self.resting {
            return Err(Error::new(
                span,
                "resting(node) is the rest condition of a node; it can be asked only in a rest clause",
            ));
        }
        let node = match (args, names.is_empty()) {
            ([Expr { kind: ExprKind::Name(node), .. }], true) => node,
            ([Expr { kind: ExprKind::Element(node, _, None), span }], true) => {
                return Err(Error::new(
                    *span,
                    if scope.arrays.contains_key(node) {
                        format!("resting asks a node array as a whole: write resting({node}), which is true when every element rests")
                    } else {
                        self.unindexed(node, scope)
                    },
                ))
            }
            _ => {
                return Err(Error::new(
                    span,
                    "resting takes one argument, the name of a node of this processor",
                ))
            }
        };
        if let Some((processor, count)) = scope.arrays.get(node) {
            let mut all: Option<usize> = None;
            for k in 0..*count {
                let Some(next) = self.answer(format!("{}.{node}.{k}", scope.owner))? else {
                    return Err(Error::new(
                        args[0].span,
                        format!("node array '{node}' holds '{processor}' nodes, and '{processor}' declares no rest clause, so it has no rest condition to ask"),
                    ));
                };
                all = Some(match all {
                    None => next,
                    Some(every) => {
                        let rate = self.program.nodes[every].rate.max(self.program.nodes[next].rate);
                        self.node(Op::Binary("&&".into(), every, next), Type::Bool, rate, span)?
                    }
                });
            }
            return Ok(all.expect("an array holds at least one element"));
        }
        let Some(processor) = scope.children.get(node) else {
            return Err(Error::new(
                args[0].span,
                format!("resting takes the name of a node of this processor; '{node}' is not one"),
            ));
        };
        self.answer(format!("{}.{node}", scope.owner))?.ok_or_else(|| {
            Error::new(
                args[0].span,
                format!("node '{node}' is a '{processor}', which declares no rest clause, so it has no rest condition to ask"),
            )
        })
    }

    fn answer(&mut self, key: String) -> Result<Option<usize>> {
        let id = match self.rests.remove(&key) {
            Some(Rest::Lowered(id)) => id,
            Some(Rest::Pending(mut at_start, condition)) => self.rest_condition(condition, &mut at_start, true)?,
            None => return Ok(None),
        };
        self.rests.insert(key, Rest::Lowered(id));
        Ok(Some(id))
    }

    fn check_completion_graph(&self, root: &Processor, declaration: Span) -> Result<()> {
        let mut pending = vec![root];
        let mut seen = HashSet::new();
        while let Some(p) = pending.pop() {
            if !seen.insert(p.name.as_str()) {
                continue;
            }
            let use_span = p
                .groups
                .first()
                .map(|g| g.3)
                .or_else(|| p.rest.as_ref().map(|e| e.span));
            if let Some(span) = use_span {
                return Err(Error::new(span, format!(
                    "completion root cannot contain voices or rest/skip; completion declared at bytes {}..{}",
                    declaration.start, declaration.end
                )));
            }
            pending.extend(
                p.children
                    .iter()
                    .map(|(_, name, _)| name)
                    .chain(p.arrays.iter().map(|(_, name, _, _)| name))
                    .filter_map(|name| self.defs.processors.get(name.as_str()).copied()),
            );
        }
        Ok(())
    }

    fn group(
        &mut self,
        name: &str,
        owner: &str,
        count: u32,
        args: Vec<Arg>,
        names: &[(String, Span)],
        span: Span,
    ) -> Result<Vec<usize>> {
        self.charge(span)?;
        if self.voice.is_some() {
            return Err(Error::new(span, "voice groups do not nest"));
        }
        let defs = self.defs;
        let p = *defs
            .processors
            .get(name)
            .ok_or_else(|| Error::new(span, format!("unknown processor '{name}'")))?;
        summable(name, p)?;
        let width = ports(p, "output").len();
        let declared: Vec<&str> = ports(p, "input").iter().map(|f| f.name.as_str()).collect();
        let args = arrange(name, "input", &declared, args, names, span)?;
        let mut notes = Vec::new();
        for k in 0..count {
            let member = format!("{owner}[{k}]");
            let mut mine = Vec::new();
            for f in p.fields.iter().filter(|f| f.kind == "note") {
                if f.ty != Type::F32 {
                    return Err(Error::new(f.span, "notes are f32"));
                }
                let initial = self.initial(f, Some((k, count)))?;
                if self.program.params.len() >= 1024 {
                    return Err(Error::new(
                        f.span,
                        format!("parameter count exceeds 1024 (notes of voice group '{owner}')"),
                    ));
                }
                mine.push(self.program.params.len());
                self.program.params.push(Slot {
                    name: format!("{member}.{}", f.name),
                    owner: member.clone(),
                    initial,
                    span: f.span,
                });
            }
            notes.push(mine);
        }
        let indices: Vec<Option<usize>> = if uses_position(p, defs).0 {
            (0..count)
                .map(|k| self.node(Op::Constant(Value::I32(k as i32)), Type::I32, Rate::Constant, span).map(Some))
                .collect::<Result<_>>()?
        } else {
            vec![None; count as usize]
        };
        let zero = self.node(
            Op::Constant(Value::F32(0.0)),
            Type::F32,
            Rate::Constant,
            span,
        )?;
        let mut sums = vec![zero; width];
        let mut shared = HashMap::new();
        let mut voices = Vec::new();
        for (k, mine) in notes.iter().enumerate() {
            let member = format!("{owner}[{k}]");
            self.voice = Some(VoiceContext {
                group: owner.into(),
                member: member.clone(),
                position: (k as u32, count),
                index: indices[k],
                shared: std::mem::take(&mut shared),
                notes: mine.clone(),
                root: true,
                rest: None,
                completion: None,
            });
            let states = self.program.states.len();
            let delays = self.program.delays.len();
            let writes = self.program.writes.len();
            let delay_writes = self.program.delay_writes.len();
            let given: Vec<usize> = args.iter().map(|a| a.voice(k)).collect();
            let outputs = self.processor(name, &member, given, &[], span);
            let context = self
                .voice
                .take()
                .expect("the voice context survives its processor");
            shared = context.shared;
            let tag = |mut e: Error| {
                if owner != name {
                    e.message =
                        format!("{} (in voice {k} of {count} in group '{owner}')", e.message);
                }
                e
            };
            let outputs = outputs.map_err(tag)?;
            let rate = |l: &Self, ids: &[usize]| {
                ids.iter()
                    .map(|i| l.program.nodes[*i].rate)
                    .max()
                    .unwrap_or(Rate::Constant)
            };
            if let Some(rest) = context.rest {
                if self.program.delay_writes.len() > delay_writes {
                    return Err(Error::new(
                        self.program.nodes[rest].span,
                        format!("voice '{name}' has a rest clause and delay state; a resting voice cannot hold a delay ring still"),
                    ));
                }
                for w in writes..self.program.writes.len() {
                    let (slot, value, at) = (
                        self.program.writes[w].slot,
                        self.program.writes[w].value,
                        self.program.writes[w].span,
                    );
                    let ty = self.program.states[slot].initial.ty();
                    let held = self
                        .node(Op::State(slot), ty, Rate::Sample, at)
                        .map_err(tag)?;
                    let r = rate(self, &[rest, held, value]);
                    self.program.writes[w].value = self
                        .node(Op::Select(rest, held, value), ty, r, at)
                        .map_err(tag)?;
                }
                for (sum, &output) in sums.iter_mut().zip(&outputs) {
                    let r = rate(self, &[*sum, output]);
                    let added = self
                        .node(Op::Binary("+".into(), *sum, output), Type::F32, r, span)
                        .map_err(tag)?;
                    let r = rate(self, &[rest, *sum, added]);
                    *sum = self
                        .node(Op::Select(rest, *sum, added), Type::F32, r, span)
                        .map_err(tag)?;
                }
            } else {
                for (sum, &output) in sums.iter_mut().zip(&outputs) {
                    let r = rate(self, &[*sum, output]);
                    *sum = self
                        .node(Op::Binary("+".into(), *sum, output), Type::F32, r, span)
                        .map_err(tag)?;
                }
            }
            voices.push(Voice {
                owner: member,
                states: (states..self.program.states.len()).collect(),
                delays: (delays..self.program.delays.len()).collect(),
                outputs,
                rest: context.rest,
                completion: context.completion,
            });
        }
        let mut shared: Vec<usize> = shared.into_values().collect();
        shared.sort_unstable();
        self.program.voices.push(VoiceGroup {
            name: owner.into(),
            processor: name.split('(').next().unwrap_or(name).into(),
            notes,
            shared,
            voices,
            sums: sums.clone(),
            span,
        });
        Ok(sums)
    }
}

fn references(
    body: &[Statement],
    extra: Option<&Expr>,
    constants: &HashMap<String, Value>,
) -> BTreeMap<String, Span> {
    let mut found = BTreeMap::new();
    let mut ordered = Vec::new();
    let mut statements: Vec<&Statement> = body.iter().rev().collect();
    while let Some(stmt) = statements.pop() {
        match &stmt.kind {
            StatementKind::Let(_, _, e, _)
            | StatementKind::Var(_, _, e, _)
            | StatementKind::Bind(_, e)
            | StatementKind::Assign(_, _, e, _)
            | StatementKind::Return(e) => ordered.push(e),
            StatementKind::ScratchStore(_, _, values) => ordered.extend(values.iter()),
            StatementKind::When(c, inner) => {
                ordered.push(c);
                statements.extend(inner.iter().rev());
            }
            StatementKind::For(_, _, _, _, inner) => statements.extend(inner.iter().rev()),
            StatementKind::Completion(c) => ordered.extend(&c.expressions),
        }
    }
    let mut pending: Vec<&Expr> = ordered.into_iter().rev().collect();
    pending.extend(extra);
    while let Some(e) = pending.pop() {
        match &e.kind {
            ExprKind::Literal(_) => {}
            ExprKind::Element(_, _, call) => pending.extend(call.iter().flat_map(|(args, _)| args).rev()),
            ExprKind::Name(n) => {
                if constants.contains_key(n) && !found.contains_key(n) {
                    found.insert(n.clone(), e.span);
                }
            }
            ExprKind::Unary(_, a) => pending.push(a),
            ExprKind::Binary(_, a, b) => {
                pending.push(b);
                pending.push(a);
            }
            ExprKind::Call(n, args, _)
                if n == "every"
                    && !matches!(args.as_slice(), [Expr { kind: ExprKind::Name(_), .. }]) => {}
            ExprKind::Call(_, args, _) | ExprKind::List(args) => pending.extend(args.iter().rev()),
        }
    }
    found
}

fn completion_statement(p: &Processor) -> Result<Option<&Statement>> {
    let mut found: Option<&Statement> = None;
    let mut pending: Vec<(&Statement, bool)> = p.body.iter().map(|s| (s, false)).rev().collect();
    while let Some((s, conditional)) = pending.pop() {
        match &s.kind {
            StatementKind::Completion(_) => {
                if found.is_some() {
                    return Err(Error::new(
                        s.span,
                        "a processor has at most one completion declaration",
                    ));
                }
                if conditional {
                    return Err(Error::new(
                        s.span,
                        "completion must be unconditional, outside when blocks",
                    ));
                }
                if p.body.last().is_none_or(|last| last.span != s.span) {
                    return Err(Error::new(
                        s.span,
                        "completion must be the final process statement",
                    ));
                }
                found = Some(s);
            }
            StatementKind::When(_, inner) => pending.extend(inner.iter().map(|s| (s, true)).rev()),
            StatementKind::For(_, _, _, _, inner) => {
                pending.extend(inner.iter().map(|s| (s, conditional)).rev())
            }
            _ => {}
        }
    }
    Ok(found)
}

fn constant(e: &Expr, values: &HashMap<String, Value>) -> Result<Value> {
    let bad = || {
        Error::new(e.span, "initializer must be a literal, constant name, or signed literal; sample/rate dependencies are forbidden")
    };
    match &e.kind {
        ExprKind::Literal(v) => Ok(*v),
        ExprKind::Name(n) => values.get(n).copied().ok_or_else(bad),
        ExprKind::Unary(op, a) if op == "-" => match constant(a, values)? {
            Value::F32(v) => Ok(Value::F32(-v)),
            Value::I32(v) => Ok(Value::I32(v.wrapping_neg())),
            _ => Err(bad()),
        },
        ExprKind::Unary(op, a) if op == "!" => match constant(a, values)? {
            Value::Bool(v) => Ok(Value::Bool(!v)),
            _ => Err(bad()),
        },
        _ => Err(bad()),
    }
}

struct Calls<'d, 'a> {
    defs: &'d Definitions<'a>,
    work: &'d Cell<usize>,
    depth: Cell<usize>,
    earlier_only: bool,
    voice: Option<(u32, u32)>,
    count: Option<&'d str>,
}

fn called_value(e: &Expr, name: &str, calls: &Calls) -> Result<Value> {
    let reads = ["table_read", "table_read_wrap", "table_lerp_wrap", "table_cycle"];
    if !calls.defs.functions.contains_key(name) && !reads.contains(&name) {
        return Err(Error::new(
            e.span,
            match calls.count {
                Some(rule) => format!("{rule}; '{name}' is not a function it can call"),
                None => format!("an initializer can call select, to_f32, to_i32, sqrt, abs, min, max, clamp, the math functions, the program's functions and the table reads; '{name}' is not one of them"),
            },
        ));
    }
    let mut l = Lower::new(calls.defs, if calls.count.is_some() { "count" } else { "initializer" }, calls.work.get());
    l.depth = calls.depth.get();
    let value = l.scope("", &[], Some(e)).and_then(|mut scope| {
        let id = l.expr(e, &mut scope)?;
        l.constant_value(id).ok_or_else(|| {
            Error::new(e.span, format!("the call of '{name}' has no value when compiling"))
        })
    });
    calls.work.set(l.work);
    value.map_err(|mut error| {
        if error.message.starts_with("undefined value 'sample_rate'") {
            error.message = match calls.count {
                Some(rule) => format!("{rule}; sample_rate is not known when compiling"),
                None => "an initializer cannot read sample_rate: it is evaluated when compiling, before a sample rate is known".into(),
            };
        } else if error.message.starts_with("undefined value '") {
            error.message.push_str(match (calls.count.is_some(), calls.earlier_only) {
                (true, true) => "; a table's length sees only the constants and tables declared before it, and so does a function it calls",
                (true, false) => "; a count is evaluated when compiling, so it can name only constants",
                (false, true) => CONSTANT_SEES,
                (false, false) => "; an initializer is evaluated when compiling, so it can name only constants",
            });
        }
        error
    })
}

fn constant_expression(e: &Expr, values: &HashMap<String, Value>, calls: &Calls) -> Result<Value> {
    if let ExprKind::Call(name, _, _) = &e.kind {
        if !position_call(name, calls.defs)
            && !CONSTANT_OPERATIONS.contains(&name.as_str())
        {
            return called_value(e, name, calls);
        }
    }
    let mut work = calls.work.get();
    let charged = charge_step(&mut work, e.span, if calls.count.is_some() { "count" } else { "initializer" });
    calls.work.set(work);
    charged?;
    let depth = calls.depth.get();
    if depth >= 1024 {
        return Err(Error::new(e.span, "expression depth including inlined calls exceeds 1024"));
    }
    calls.depth.set(depth + 1);
    let result = constant_expression_inner(e, values, calls);
    calls.depth.set(depth);
    result
}

fn constant_expression_inner(e: &Expr, values: &HashMap<String, Value>, calls: &Calls) -> Result<Value> {
    let fold = |op: Op, operands: &[Value]| {
        let known: Vec<Option<Value>> = operands.iter().map(|v| Some(*v)).collect();
        fold_node(&op, &known).expect("every operand is known")
    };
    let operand = |a: &Expr| -> Result<Value> {
        Ok(fold(Op::Constant(constant_expression(a, values, calls)?), &[]))
    };
    let unknown = |n: &str| {
        Error::new(
            e.span,
            match calls.count {
                Some(rule) if n == "sample_rate" => format!("{rule}; sample_rate is not known when compiling"),
                Some(rule) if calls.earlier_only => format!("{rule}; '{n}' is not a constant declared before the table"),
                Some(rule) => format!("{rule}; '{n}' is not a constant"),
                None => "initializer must be a literal, constant name, or signed literal, or an expression over them; sample/rate dependencies are forbidden".into(),
            },
        )
    };
    match &e.kind {
        ExprKind::Literal(v) => Ok(*v),
        ExprKind::Name(n) => values.get(n).copied().ok_or_else(|| unknown(n)),
        ExprKind::Unary(op, a) => {
            let x = constant_expression(a, values, calls)?;
            unary_type(op, x.ty(), e.span)?;
            Ok(fold(Op::Unary(op.clone(), 0), &[x]))
        }
        ExprKind::Binary(op, a, b) => {
            let (x, y) = (operand(a)?, operand(b)?);
            binary_type(op, x.ty(), y.ty(), e.span)?;
            Ok(fold(Op::Binary(op.clone(), 0, 1), &[x, y]))
        }
        ExprKind::Call(name, args, names) if position_call(name, calls.defs) => {
            if !args.is_empty() || !names.is_empty() {
                return Err(Error::new(e.span, format!("{name}() takes no arguments")));
            }
            match (calls.voice, calls.count) {
                (Some((index, count)), _) => Ok(Value::I32(if name == "voice_index" { index } else { count } as i32)),
                (None, Some(rule)) => Err(Error::new(e.span, format!("{rule}; a count is the same for every voice, so it cannot call {name}()"))),
                (None, None) => Err(Error::new(e.span, format!("{name}() is known only in the initializer of a member of the processor a voice group instantiates"))),
            }
        }
        ExprKind::Call(name, args, names) => {
            if !CONSTANT_OPERATIONS.contains(&name.as_str()) {
                return called_value(e, name, calls);
            }
            if !names.is_empty() {
                return Err(Error::new(e.span, format!("'{name}' takes positional arguments")));
            }
            let given = args.iter().map(operand).collect::<Result<Vec<_>>>()?;
            let count = match name.as_str() {
                "select" | "clamp" => 3,
                "min" | "max" => 2,
                _ => 1,
            };
            if given.len() != count {
                return Err(Error::new(
                    e.span,
                    format!("'{name}' takes {count} argument{} in {}; this gives {}", if count == 1 { "" } else { "s" }, if calls.count.is_some() { "a count" } else { "an initializer" }, given.len()),
                ));
            }
            match name.as_str() {
                "select" => match given[0] {
                    Value::Bool(chosen) if given[1].ty() == given[2].ty() => Ok(given[if chosen { 1 } else { 2 }]),
                    _ => Err(Error::new(e.span, "select expects a bool and two values of one type")),
                },
                "to_f32" => match given[0] {
                    Value::I32(_) => Ok(fold(Op::ToF32(0), &given)),
                    _ => Err(Error::new(e.span, "to_f32 expects one i32")),
                },
                "min" | "max" => {
                    binary_type(name, given[0].ty(), given[1].ty(), e.span)?;
                    Ok(fold(Op::Binary(name.clone(), 0, 1), &given))
                }
                "clamp" => {
                    binary_type("max", given[0].ty(), given[1].ty(), e.span)?;
                    binary_type("min", given[0].ty(), given[2].ty(), e.span)?;
                    let ordered = match (given[1], given[2]) {
                        (Value::F32(l), Value::F32(h)) => l <= h,
                        (Value::I32(l), Value::I32(h)) => l <= h,
                        _ => false,
                    };
                    if !ordered {
                        let shown = |v: Value| match v {
                            Value::F32(x) => x.to_string(),
                            Value::I32(x) => x.to_string(),
                            Value::Bool(x) => x.to_string(),
                        };
                        return Err(Error::new(
                            e.span,
                            format!("constant clamp bounds must satisfy lo <= hi; these are {} and {}", shown(given[1]), shown(given[2])),
                        ));
                    }
                    let raised = fold(Op::Binary("max".into(), 0, 1), &[given[0], given[1]]);
                    Ok(fold(Op::Binary("min".into(), 0, 1), &[raised, given[2]]))
                }
                _ => {
                    unary_type(name, given[0].ty(), e.span)?;
                    Ok(fold(Op::Unary(name.clone(), 0), &given))
                }
            }
        }
        ExprKind::List(_) => Err(Error::new(e.span, if calls.count.is_some() { "a count is one value, not a list" } else { "an initializer is one value, not a list" })),
        ExprKind::Element(n, _, _) => Err(unknown(n)),
    }
}

fn initializer(f: &Field, values: &HashMap<String, Value>, calls: &Calls) -> Result<Value> {
    let e = f.init.as_ref().ok_or_else(|| {
        Error::new(
            f.span,
            "constant, parameter and state declarations require initialization",
        )
    })?;
    let v = constant_expression(e, values, calls)?;
    if v.ty() != f.ty {
        return Err(Error::new(f.span, "initializer type mismatch"));
    }
    if matches!(v, Value::F32(x) if !x.is_finite()) {
        return Err(Error::new(e.span, "an initializer's value must be finite; this expression is not"));
    }
    Ok(v)
}

fn computed_words(
    ast: &Ast,
    f: &Field,
    function: &str,
    at: Span,
    defs: &Definitions,
    work: &Cell<usize>,
) -> Result<Vec<u32>> {
    let declared = |fields: &[Field]| fields.iter().any(|d| d.name == function);
    let Some(g) = ast.functions.iter().find(|g| g.name == function) else {
        let what = if declared(&ast.constants) {
            "is a constant"
        } else if declared(&ast.tables) {
            "is a table"
        } else if ast.processors.iter().any(|p| p.name == function) {
            "is a processor"
        } else {
            "is not a function of the program"
        };
        return Err(Error::new(
            at,
            format!("a table is a literal element list or the name of a function of the position; '{function}' {what}"),
        ));
    };
    if g.args.len() != 1 || g.args[0].1 != Type::I32 || g.ty != Type::F32 {
        let takes = if g.args.is_empty() {
            "nothing".to_string()
        } else {
            g.args.iter().map(|(_, ty, _)| spell(*ty)).collect::<Vec<_>>().join(", ")
        };
        return Err(Error::new(
            at,
            format!(
                "a table's function takes one i32, the position of a word, and returns that word as an f32; '{function}' takes {takes} and returns {}",
                spell(g.ty)
            ),
        ));
    }
    let Some(count) = &f.capacity else {
        return Err(Error::new(
            f.span,
            "table initializer length must match its declared bound",
        ));
    };
    let length = counted(count, &LENGTH, &defs.constants, defs, work, true, 0)? as usize;
    let bytes = defs
        .tables
        .iter()
        .map(|t: &TableResource| t.elements.len() * 4)
        .sum::<usize>();
    if bytes
        .checked_add(length * 4)
        .is_none_or(|total| total > crate::table_resource::MAX_BYTES)
    {
        return Err(Error::new(
            f.span,
            "aggregate table element data exceeds 1048576 bytes",
        ));
    }
    let calls = Calls {
        defs,
        work,
        depth: Cell::new(0),
        earlier_only: true,
        voice: None,
        count: None,
    };
    let mut elements = Vec::with_capacity(length);
    for position in 0..length {
        let call = Expr {
            span: at,
            kind: ExprKind::Call(
                function.to_string(),
                vec![Expr {
                    span: at,
                    kind: ExprKind::Literal(Value::I32(position as i32)),
                }],
                Vec::new(),
            ),
        };
        let word = constant_expression(&call, &defs.constants, &calls).map_err(|mut error| {
            if let Some(head) = error.message.strip_suffix(CONSTANT_SEES) {
                error.message = format!("{head}{TABLE_SEES}");
            }
            error.message.push_str(&format!(
                "; while computing word {position} of table '{}' (length {length}) with '{function}'",
                f.name
            ));
            error
        })?;
        let Value::F32(word) = word else {
            return Err(Error::new(
                at,
                format!("internal error: '{function}' gave table '{}' a word that is not an f32", f.name),
            ));
        };
        if !crate::table_resource::admitted(word.to_bits()) {
            let what = if word.is_nan() {
                "not a number"
            } else if word.is_infinite() {
                "infinite"
            } else {
                "subnormal"
            };
            return Err(Error::new(
                at,
                format!(
                    "word {position} of table '{}' is {what}: '{function}({position})' must be finite and not subnormal, as a table's words are",
                    f.name
                ),
            ));
        }
        elements.push(word.to_bits());
    }
    Ok(elements)
}

const MAX_INSTANCES: usize = 1024;
const MEMBER_COST: usize = 8;

fn argument_value(e: &Expr, name: &str, ty: Type, defs: &Definitions, work: &Cell<usize>) -> Result<Value> {
    let rule = format!("argument '{name}' must be a constant {} expression (literals, constants, operators, function calls)", spell(ty));
    let calls = Calls {
        defs,
        work,
        depth: Cell::new(0),
        earlier_only: false,
        voice: None,
        count: Some(&rule),
    };
    if matches!(e.kind, ExprKind::List(_)) {
        return Err(Error::new(e.span, format!("argument '{name}' is one value, not a list")));
    }
    let v = constant_expression(e, &defs.constants, &calls)?;
    if v.ty() != ty {
        return Err(Error::new(e.span, format!("argument '{name}' is {}; this value is {}", spell(ty), spell(v.ty()))));
    }
    if matches!(v, Value::F32(x) if !x.is_finite()) {
        return Err(Error::new(e.span, format!("argument '{name}' must be finite; this expression is not")));
    }
    Ok(v)
}

fn charge_steps(work: &Cell<usize>, steps: usize, span: Span) -> Result<()> {
    let mut spent = work.get() + steps - 1;
    let charged = charge_step(&mut spent, span, "processor arguments");
    work.set(spent);
    charged
}

struct Renaming<'r> {
    names: &'r [(&'r str, String)],
    work: &'r Cell<usize>,
}

impl Renaming<'_> {
    fn expr(&self, e: &mut Expr) -> Result<()> {
        let mut pending = vec![e];
        while let Some(e) = pending.pop() {
            charge_steps(self.work, 1, e.span)?;
            match &mut e.kind {
                ExprKind::Literal(_) => {}
                ExprKind::Name(n) => {
                    if let Some((_, own)) = self.names.iter().find(|(name, _)| name == n) {
                        *n = own.clone();
                    }
                }
                ExprKind::Unary(_, a) => pending.push(a),
                ExprKind::Binary(_, a, b) => {
                    pending.push(a);
                    pending.push(b);
                }
                ExprKind::Call(_, args, _) | ExprKind::List(args) => pending.extend(args),
                ExprKind::Element(_, index, call) => {
                    pending.push(index);
                    pending.extend(call.iter_mut().flat_map(|(args, _)| args));
                }
            }
        }
        Ok(())
    }

    fn count(&self, count: &mut Count) -> Result<()> {
        count.computed().map_or(Ok(()), |e| self.expr(e))
    }

    fn body(&self, body: &mut [Statement]) -> Result<()> {
        for s in body {
            charge_steps(self.work, MEMBER_COST, s.span)?;
            match &mut s.kind {
                StatementKind::Let(_, _, e, _) | StatementKind::Var(_, _, e, _) | StatementKind::Bind(_, e) | StatementKind::Assign(_, _, e, _) | StatementKind::Return(e) => self.expr(e)?,
                StatementKind::ScratchStore(_, _, values) => {
                    self.expr(&mut values[0])?;
                    self.expr(&mut values[1])?;
                }
                StatementKind::For(_, _, low, high, inner) => {
                    self.expr(low)?;
                    self.expr(high)?;
                    self.body(inner)?;
                }
                StatementKind::When(e, inner) => {
                    self.expr(e)?;
                    self.body(inner)?;
                }
                StatementKind::Completion(declared) => {
                    for e in &mut declared.expressions {
                        self.expr(e)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn processor(&self, p: &mut Processor) -> Result<()> {
        for f in &mut p.fields {
            if let Some(e) = &mut f.init {
                self.expr(e)?;
            }
            if let Some(c) = &mut f.capacity {
                self.count(c)?;
            }
            if let Some((low, high, _)) = &mut f.attributes.range {
                self.expr(low)?;
                self.expr(high)?;
            }
        }
        for (_, _, c, _) in p.arrays.iter_mut().chain(&mut p.groups) {
            self.count(c)?;
        }
        for e in p.given.iter_mut().flat_map(|g| &mut g.args) {
            self.expr(e)?;
        }
        if let Some(e) = &mut p.rest {
            self.expr(e)?;
        }
        self.body(&mut p.body)
    }
}

fn bound_names(body: &[Statement], names: &mut Vec<(String, Span)>) {
    for s in body {
        match &s.kind {
            StatementKind::Let(n, _, _, span) | StatementKind::Var(n, _, _, span) => names.push((n.clone(), *span)),
            StatementKind::Bind(binders, _) => names.extend(binders.iter().filter_map(|b| b.name.clone().map(|n| (n, b.span)))),
            StatementKind::For(n, span, _, _, inner) => {
                names.push((n.clone(), *span));
                bound_names(inner, names);
            }
            StatementKind::When(_, inner) => bound_names(inner, names),
            _ => {}
        }
    }
}

fn inner_types(p: &Processor) -> impl Iterator<Item = (&str, Span)> {
    p.children.iter().map(|(_, ty, s)| (ty.as_str(), *s)).chain(p.arrays.iter().chain(&p.groups).map(|(_, ty, _, s)| (ty.as_str(), *s)))
}

fn check_acyclic(ast: &Ast) -> Result<()> {
    let templates: HashMap<&str, &Processor> = ast.processors.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut done: HashSet<&str> = HashSet::new();
    for root in &ast.processors {
        let mut open: Vec<(&str, Vec<(&str, Span)>)> = Vec::new();
        let mut on: HashSet<&str> = HashSet::new();
        if !done.contains(root.name.as_str()) {
            on.insert(&root.name);
            open.push((&root.name, inner_types(root).collect()));
        }
        while let Some((name, inner)) = open.last_mut() {
            let name: &str = name;
            match inner.pop() {
                None => {
                    on.remove(name);
                    done.insert(name);
                    open.pop();
                }
                Some((ty, span)) => {
                    if on.contains(ty) {
                        return Err(Error::new(span, format!("recursive processor '{ty}' creates an invalid composition cycle")));
                    }
                    if let Some(p) = templates.get(ty).filter(|_| !done.contains(ty)) {
                        on.insert(&p.name);
                        open.push((&p.name, inner_types(p).collect()));
                    }
                }
            }
        }
    }
    Ok(())
}

fn value_bits(v: &Value) -> u32 {
    match v {
        Value::F32(x) => x.to_bits(),
        Value::I32(x) => *x as u32,
        Value::Bool(x) => u32::from(*x),
    }
}

fn instantiated(
    ast: &Ast,
    defs: &mut Definitions,
    work: &Cell<usize>,
    source_names_checked: bool,
) -> Result<Vec<Processor>> {
    check_acyclic(ast)?;
    let mut defaults: HashMap<&str, Vec<Value>> = HashMap::new();
    for p in &ast.processors {
        let mut names: HashMap<String, Span> = HashMap::new();
        let mut declared: Vec<(String, Span)> = p.fields.iter().map(|f| (f.name.clone(), f.span)).collect();
        declared.extend(p.children.iter().map(|(n, _, s)| (n.clone(), *s)));
        declared.extend(p.arrays.iter().chain(&p.groups).map(|(n, _, _, s)| (n.clone(), *s)));
        bound_names(&p.body, &mut declared);
        for (n, span) in declared {
            names.entry(n).or_insert(span);
        }
        let mut values = Vec::new();
        for a in &p.args {
            let n = a.name.as_str();
            let global_collision = !source_names_checked
                && (defs.constants.contains_key(n)
                    || defs.functions.contains_key(n)
                    || defs.processors.contains_key(n)
                    || ast.tables.iter().any(|table| table.name == n));
            if global_collision || matches!(n, "select" | "to_f32" | "sample_rate") {
                return Err(Error::new(a.span, format!("argument '{n}' of '{}' has the name of something declared outside it", p.name)));
            }
            if let Some(span) = names.get(n) {
                return Err(Error::new(*span, format!("'{n}' is an argument of '{}' and cannot be declared again in it", p.name)));
            }
            values.push(argument_value(a.init.as_ref().expect("the parser gives every argument a default"), n, a.ty, defs, work)?);
        }
        defaults.insert(&p.name, values);
    }
    let templates: HashMap<&str, &Processor> = ast.processors.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut wanted: Vec<(String, &Processor, Vec<Value>)> = ast.processors.iter().map(|p| (p.name.clone(), p, defaults[p.name.as_str()].clone())).collect();
    let mut known: HashSet<String> = HashSet::new();
    let mut made = Vec::new();
    while made.len() < wanted.len() {
        let (name, template, values) = wanted[made.len()].clone();
        let within = |mut e: Error| {
            if name.ends_with(')') && !e.message.contains(" (in the instance ") {
                e.message.push_str(&format!(" (in the instance {name})"));
            }
            e
        };
        let members = 1 + template.fields.len() + template.children.len() + template.arrays.len() + template.groups.len() + template.given.len();
        charge_steps(work, members * MEMBER_COST, template.span).map_err(within)?;
        for (labels, span) in template.fields.iter().filter_map(|field| field.attributes.labels.as_ref()) {
            for label in labels {
                charge_steps(work, 1 + label.len().div_ceil(MEMBER_COST), *span).map_err(within)?;
            }
        }
        let mut p = template.clone();
        p.name = name.clone();
        if !template.args.is_empty() {
            p.args.clear();
            let names: Vec<(&str, String)> = template.args.iter().map(|a| (a.name.as_str(), format!("{} of {name}", a.name))).collect();
            Renaming { names: &names, work }.processor(&mut p).map_err(within)?;
            for ((_, own), value) in names.into_iter().zip(values) {
                defs.constants.insert(own, value);
            }
        }
        let mut types: HashMap<String, &mut String> = p.children.iter_mut().map(|(n, ty, _)| (n.clone(), ty))
            .chain(p.arrays.iter_mut().chain(&mut p.groups).map(|(n, ty, _, _)| (n.clone(), ty))).collect();
        for Given { node, args, names, span } in std::mem::take(&mut p.given) {
            let Some(inner) = types.get(&node).and_then(|ty| templates.get(ty.as_str())) else {
                continue;
            };
            if inner.args.is_empty() {
                return Err(within(Error::new(span, format!("processor '{}' has no arguments", inner.name))));
            }
            let declared: Vec<&str> = inner.args.iter().map(|a| a.name.as_str()).collect();
            let mut values = defaults[inner.name.as_str()].clone();
            if names.is_empty() && args.len() > declared.len() {
                return Err(within(Error::new(span, format!("processor '{}' has {} argument{} ({}); this gives {}", inner.name, declared.len(), if declared.len() == 1 { "" } else { "s" }, listed(&declared), args.len()))));
            }
            let mut taken = vec![false; declared.len()];
            for (k, e) in args.iter().enumerate() {
                let slot = match names.get(k) {
                    None => k,
                    Some((n, at)) => declared.iter().position(|d| d == n).ok_or_else(|| {
                        within(Error::new(*at, format!("processor '{}' has no argument named '{n}'; its arguments are {}", inner.name, listed(&declared))))
                    })?,
                };
                if std::mem::replace(&mut taken[slot], true) {
                    return Err(within(Error::new(names[k].1, format!("argument '{}' is given more than once", declared[slot]))));
                }
                values[slot] = argument_value(e, declared[slot], inner.args[slot].ty, defs, work).map_err(within)?;
            }
            if values.iter().map(value_bits).eq(defaults[inner.name.as_str()].iter().map(value_bits)) {
                continue;
            }
            let shown: Vec<String> = values.iter().map(|v| match v {
                Value::F32(x) => format!("{x:?}"),
                Value::I32(x) => x.to_string(),
                Value::Bool(x) => x.to_string(),
            }).collect();
            let key = format!("{}({})", inner.name, shown.join(", "));
            if let Some(ty) = types.get_mut(&node) {
                **ty = key.clone();
            }
            if known.insert(key.clone()) {
                if wanted.len() - ast.processors.len() >= MAX_INSTANCES {
                    return Err(Error::new(span, format!("more than {MAX_INSTANCES} different instances of processors with arguments")));
                }
                wanted.push((key, inner, values));
            }
        }
        made.push(p);
    }
    Ok(made)
}

pub fn lower(ast: &Ast, entry: Option<&str>) -> Result<Program> {
    lower_resolved(ast, entry, false)
}

pub(crate) fn lower_resolved(
    ast: &Ast,
    entry: Option<&str>,
    source_names_checked: bool,
) -> Result<Program> {
    if ast.tables.len() > crate::table_resource::MAX_TABLES {
        return Err(Error::new(
            Span::default(),
            "table resource count exceeds 256",
        ));
    }
    let mut declared: Vec<(&str, Span, &str, Option<&Field>)> = ast
        .constants
        .iter()
        .map(|f| (f.name.as_str(), f.span, "constant", Some(f)))
        .chain(
            ast.tables
                .iter()
                .map(|f| (f.name.as_str(), f.span, "table", Some(f))),
        )
        .chain(
            ast.functions
                .iter()
                .map(|f| (f.name.as_str(), f.span, "function", None)),
        )
        .chain(
            ast.processors
                .iter()
                .map(|p| (p.name.as_str(), p.span, "processor", None)),
        )
        .collect();
    declared.sort_by_key(|(_, span, _, _)| span.start);
    let mut seen: HashMap<&str, &str> = ["select", "to_f32", "sample_rate"]
        .iter()
        .map(|n| (*n, "built-in"))
        .collect();
    if !ast.tables.is_empty() {
        seen.insert("table_read", "built-in");
    }
    let math = builtins()?;
    let mut defs = Definitions {
        constants: HashMap::new(),
        tables: Vec::new(),
        none: HashMap::new(),
        functions: ast
            .functions
            .iter()
            .chain(&math.functions)
            .map(|f| (f.name.as_str(), f))
            .collect(),
        processors: ast
            .processors
            .iter()
            .map(|p| (p.name.as_str(), p))
            .collect(),
        collapsed: RefCell::new(HashMap::new()),
    };
    let spent = Cell::new(0);
    for (name, span, kind, constant) in declared {
        if let Some(earlier) = seen.insert(name, kind) {
            return Err(Error::new(
                span,
                format!(
                    "duplicate global name '{name}': a {earlier} of that name is declared earlier"
                ),
            ));
        }
        if let Some(f) = constant {
            if kind == "table" {
                if let Some(Expr {
                    kind: ExprKind::Name(function),
                    span: at,
                }) = f.init.as_ref()
                {
                    let elements = computed_words(ast, f, function, *at, &defs, &spent)?;
                    defs.tables.push(TableResource {
                        id: defs.tables.len() as u32,
                        name: f.name.clone(),
                        elements,
                    });
                    crate::table_resource::verify(&defs.tables).map_err(|e| Error::new(f.span, e))?;
                    continue;
                }
                let Some(Expr {
                    kind: ExprKind::List(items),
                    ..
                }) = f.init.as_ref()
                else {
                    return Err(Error::new(
                        f.span,
                        "table initializer must be a literal element list",
                    ));
                };
                let length = match &f.capacity {
                    Some(count) => Some(counted(count, &LENGTH, &defs.constants, &defs, &spent, true, 0)?),
                    None => None,
                };
                if length.map(|v| v as usize) != Some(items.len())
                    || !(1..=crate::table_resource::MAX_ELEMENTS).contains(&items.len())
                {
                    return Err(Error::new(
                        f.span,
                        "table initializer length must match its declared bound",
                    ));
                }
                let bytes = defs
                    .tables
                    .iter()
                    .map(|t: &TableResource| t.elements.len() * 4)
                    .sum::<usize>();
                if bytes
                    .checked_add(items.len() * 4)
                    .is_none_or(|total| total > crate::table_resource::MAX_BYTES)
                {
                    return Err(Error::new(
                        f.span,
                        "aggregate table element data exceeds 1048576 bytes",
                    ));
                }
                let mut elements = Vec::with_capacity(items.len());
                for item in items {
                    let Value::F32(value) = self::constant(item, &defs.constants)? else {
                        return Err(Error::new(
                            item.span,
                            "table initializer elements must be f32 constants",
                        ));
                    };
                    if !crate::table_resource::admitted(value.to_bits()) {
                        return Err(Error::new(
                            item.span,
                            "table initializer refuses nonfinite/subnormal words",
                        ));
                    }
                    elements.push(value.to_bits());
                }
                defs.tables.push(TableResource {
                    id: defs.tables.len() as u32,
                    name: f.name.clone(),
                    elements,
                });
                crate::table_resource::verify(&defs.tables).map_err(|e| Error::new(f.span, e))?;
            } else {
                let value = initializer(
                    f,
                    &defs.constants,
                    &Calls {
                        defs: &defs,
                        work: &spent,
                        depth: Cell::new(0),
                        earlier_only: true,
                        voice: None,
                        count: None,
                    },
                )?;
                defs.constants.insert(f.name.clone(), value);
            }
        }
    }
    let mut defs = defs;
    let takes_arguments = ast.processors.iter().any(|p| !p.args.is_empty() || !p.given.is_empty());
    let instances = if takes_arguments {
        instantiated(ast, &mut defs, &spent, source_names_checked)?
    } else {
        Vec::new()
    };
    let processors = if takes_arguments { &instances[..] } else { &ast.processors[..] };
    let defs = Definitions {
        processors: processors.iter().map(|p| (p.name.as_str(), p)).collect(),
        ..defs
    };
    let mut work = spent.get();
    for f in &ast.functions {
        let mut l = Lower::new(&defs, &f.name, work);
        let args = f
            .args
            .iter()
            .map(|(_, ty, span)| {
                let value = match ty {
                    Type::F32 => Value::F32(0.0),
                    Type::I32 => Value::I32(0),
                    Type::Bool => Value::Bool(false),
                };
                l.node(Op::Constant(value), *ty, Rate::Constant, *span)
            })
            .collect::<Result<Vec<_>>>()?;
        l.placeholders = args.len();
        l.function(&f.name, args, f.span)?;
        work = l.work;
    }
    let entry = entry
        .or_else(|| ast.processors.last().map(|p| p.name.as_str()))
        .ok_or_else(|| Error::new(Span::default(), "program needs a processor"))?;
    let mut selected = None;
    for p in &processors[..ast.processors.len()] {
        let mut l = Lower::new(&defs, &p.name, work);
        l.program.tables = defs.tables.clone();
        let inputs: Vec<Type> = ports(p, "input").iter().map(|f| f.ty).collect();
        let outputs: Vec<Type> = ports(p, "output").iter().map(|f| f.ty).collect();
        let channels = inputs.len() <= MAX_CHANNELS && (1..=MAX_CHANNELS).contains(&outputs.len());
        let module = channels && inputs.iter().chain(&outputs).all(|t| *t == Type::F32);
        let voice = p.rest.is_some() || p.fields.iter().any(|f| f.kind == "note") || uses_position(p, &defs).1;
        if p.name == entry && voice {
            return Err(Error::new(
                p.span,
                format!("entry processor '{}' is a voice; declare it with voices inside another processor and select that one", p.name),
            ));
        }
        if inputs.len() > MAX_PORTS || outputs.len() > MAX_PORTS {
            return Err(Error::new(
                p.span,
                format!("a processor has at most {MAX_PORTS} inputs and {MAX_PORTS} outputs"),
            ));
        }
        if p.name == entry && !module {
            let count =
                |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
            let typed = ports(p, "input")
                .into_iter()
                .chain(ports(p, "output"))
                .find(|f| f.ty != Type::F32);
            let shape = match typed {
                Some(f) if channels => {
                    format!("its {} '{}' is {}", f.kind, f.name, spell(f.ty))
                }
                _ => format!(
                    "it has {} and {}",
                    count(inputs.len(), "input"),
                    count(outputs.len(), "output")
                ),
            };
            return Err(Error::new(
                p.span,
                format!(
                    "entry processor '{}': {shape}; a module has at most {MAX_CHANNELS} sample/f32 inputs and 1 to {MAX_CHANNELS} sample/f32 outputs, one per channel; compose this processor inside an entry processor, declared last or selected with --processor",
                    p.name
                ),
            ));
        }
        let names = |kind: &str| {
            ports(p, kind)
                .iter()
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
        };
        let has_input = !inputs.is_empty();
        let args = if p.name == entry && module {
            l.program.inputs = names("input");
            let channels = (0..inputs.len())
                .map(|c| l.node(Op::Input(c as u32), Type::F32, Rate::Sample, p.span))
                .collect::<Result<Vec<_>>>()?;
            l.placeholders = l.program.nodes.len() - channels.len();
            channels
        } else if has_input {
            l.program.inputs = names("input").into_iter().take(1).collect();
            let input = l.node(Op::Input(0), Type::F32, Rate::Sample, p.span)?;
            let mut args = Vec::new();
            for ty in &inputs {
                args.push(match ty {
                    Type::F32 => input,
                    Type::Bool => l.node(
                        Op::Binary("<".into(), input, input),
                        Type::Bool,
                        Rate::Sample,
                        p.span,
                    )?,
                    Type::I32 => {
                        let opaque = l.node(
                            Op::Binary("<".into(), input, input),
                            Type::Bool,
                            Rate::Sample,
                            p.span,
                        )?;
                        let zero = l.node(
                            Op::Constant(Value::I32(0)),
                            Type::I32,
                            Rate::Constant,
                            p.span,
                        )?;
                        let one = l.node(
                            Op::Constant(Value::I32(1)),
                            Type::I32,
                            Rate::Constant,
                            p.span,
                        )?;
                        l.node(
                            Op::Select(opaque, zero, one),
                            Type::I32,
                            Rate::Sample,
                            p.span,
                        )?
                    }
                });
            }
            l.placeholders = l.program.nodes.len() - 1;
            args
        } else {
            vec![]
        };
        let spent = Cell::new(l.work);
        let found = periods(&defs, p, &spent);
        l.work = spent.get();
        l.clocks(&p.name, &found)?;
        let output_names = names("output");
        let output = if voice {
            l.group(
                &p.name,
                &p.name,
                1,
                args.into_iter().map(Arg::One).collect(),
                &[],
                p.span,
            )?[0]
        } else {
            let results = l.processor(&p.name, &p.name, args, &[], p.span)?;
            if p.name == entry {
                l.program.outputs = output_names
                    .into_iter()
                    .zip(results)
                    .map(|(name, node)| Output { name, node })
                    .collect();
                l.program.verify()?;
                work = l.work;
                selected = Some(l.program);
                continue;
            }
            results[0]
        };
        let node = match l.program.nodes[output].ty {
            Type::F32 => output,
            Type::I32 => {
                let rate = l.program.nodes[output].rate;
                l.node(Op::ToF32(output), Type::F32, rate, p.span)?
            }
            Type::Bool => {
                let rate = l.program.nodes[output].rate;
                let one = l.node(
                    Op::Constant(Value::F32(1.0)),
                    Type::F32,
                    Rate::Constant,
                    p.span,
                )?;
                let zero = l.node(
                    Op::Constant(Value::F32(0.0)),
                    Type::F32,
                    Rate::Constant,
                    p.span,
                )?;
                l.node(Op::Select(output, one, zero), Type::F32, rate, p.span)?
            }
        };
        l.program.outputs = vec![Output {
            name: output_names.into_iter().next().unwrap_or_default(),
            node,
        }];
        l.program.verify()?;
        work = l.work;
    }
    selected.ok_or_else(|| {
        Error::new(
            Span::default(),
            format!("entry processor '{entry}' does not exist"),
        )
    })
}
