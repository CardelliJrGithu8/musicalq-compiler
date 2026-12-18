use super::{DefinitionBinding, ModuleGraph, SourceLocation, Span, Unit};
use crate::syntax::{Count, Expr, ExprKind, Field, Function, Processor, Statement, StatementKind};
use std::{cell::RefCell, collections::BTreeMap};

#[derive(Clone, Copy)]
enum Kind<'a> {
    FunctionArgument,
    ProcessorArgument,
    Local,
    Mutable(usize),
    LoopIndex,
    Input,
    Output,
    Parameter,
    State,
    Note,
    Delay,
    Scratch,
    SampleLane,
    Node(&'a str),
    Array(&'a str),
    Group(&'a str),
}

impl Kind<'_> {
    fn label(self) -> &'static str {
        match self {
            Self::FunctionArgument | Self::ProcessorArgument => "argument",
            Self::Local | Self::Mutable(_) => "local",
            Self::LoopIndex => "loop_index",
            _ => "member",
        }
    }
}

#[derive(Clone, Copy)]
struct Binding<'a> {
    name: &'a str,
    span: Span,
    kind: Kind<'a>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Body,
    Constant,
    Rest,
}

enum Operand {
    Delay,
    SampleLane,
    Scratch,
    Resting,
    Table,
}

impl Operand {
    fn accepts(self, kind: Kind<'_>) -> bool {
        use Kind::*;
        match self {
            Self::Delay => matches!(kind, Delay),
            Self::SampleLane => matches!(kind, SampleLane),
            Self::Scratch => matches!(kind, Scratch),
            Self::Resting => matches!(kind, Node(_) | Array(_)),
            Self::Table => false,
        }
    }
}

impl Context {
    fn reads(self, kind: Kind<'_>) -> bool {
        use Kind::*;
        matches!(kind, ProcessorArgument | LoopIndex)
            || (self != Self::Constant
                && matches!(
                    kind,
                    FunctionArgument | Local | Mutable(_) | Input | Parameter | State | Note
                ))
    }
}

type Scope<'a> = BTreeMap<&'a str, Option<Binding<'a>>>;

struct Lookup<'a> {
    graph: &'a ModuleGraph,
    module: &'a str,
    unit: &'a Unit,
    mode: Mode<'a>,
}

enum Mode<'a> {
    At(usize),
    References {
        declaration: &'a SourceLocation,
        name: &'a str,
        matches: &'a RefCell<Vec<SourceLocation>>,
    },
    Audit {
        names: [&'a str; 2],
        matches: &'a RefCell<BindingAudit>,
    },
}

#[derive(Default)]
pub(super) struct BindingAudit {
    pub(super) bindings: Vec<(SourceLocation, SourceLocation)>,
    pub(super) collision: Option<SourceLocation>,
}

pub(super) fn lookup(
    graph: &ModuleGraph,
    module: &str,
    offset: usize,
) -> Option<DefinitionBinding> {
    let unit = &graph.units[module];
    let query = Lookup {
        graph,
        module,
        unit,
        mode: Mode::At(offset),
    };
    let declaration = unit
        .syntax
        .declarations
        .iter()
        .find(|item| query.contains(item.span))?;
    match declaration.kind.as_str() {
        "fn" => query.function(
            unit.syntax
                .ast
                .functions
                .iter()
                .find(|f| f.span == declaration.name_span)?,
        ),
        "processor" => query.processor(
            unit.syntax
                .ast
                .processors
                .iter()
                .find(|p| p.span == declaration.name_span)?,
        ),
        "const" | "table" => query.field_expressions(
            unit.syntax.ast.constants.iter().chain(&unit.syntax.ast.tables)
                .find(|field| field.span == declaration.name_span)?,
            &Scope::new(),
        ),
        _ => None,
    }
}

pub(super) fn references(
    graph: &ModuleGraph,
    declaration: &SourceLocation,
    name: &str,
) -> Vec<SourceLocation> {
    let matches = RefCell::new(Vec::new());
    for (module, unit) in &graph.units {
        let query = Lookup {
            graph,
            module,
            unit,
            mode: Mode::References {
                declaration,
                name,
                matches: &matches,
            },
        };
        query.visit_unit();
    }
    matches.into_inner()
}

pub(super) fn binding_audit(graph: &ModuleGraph, module: &str, names: [&str; 2]) -> BindingAudit {
    let matches = RefCell::new(BindingAudit::default());
    let unit = &graph.units[module];
    let query = Lookup { graph, module, unit, mode: Mode::Audit { names, matches: &matches } };
    query.visit_unit();
    matches.into_inner()
}

impl<'a> Lookup<'a> {
    fn visit_unit(&self) {
        let ast = &self.unit.syntax.ast;
        let scope = Scope::new();
        for field in ast.constants.iter().chain(&ast.tables) {
            self.field_expressions(field, &scope);
        }
        for function in &ast.functions {
            self.function(function);
        }
        for processor in &ast.processors {
            self.processor(processor);
        }
    }

    fn contains(&self, span: Span) -> bool {
        match self.mode {
            Mode::At(offset) => span.start <= offset && offset < span.end,
            Mode::References { .. } | Mode::Audit { .. } => true,
        }
    }

    fn target(
        &self,
        origin: Span,
        module: &str,
        binding: Binding<'_>,
    ) -> Option<DefinitionBinding> {
        if !self.contains(origin)
            || self.graph.units[module]
                .normalized
                .get(binding.span.start..binding.span.end)?
                != binding.name
        {
            return None;
        }
        if let Mode::References {
            declaration,
            matches,
            ..
        } = self.mode
        {
            if declaration.module_id == module && declaration.normalized_span == Some(binding.span)
            {
                let location = self.graph.source_map.local(self.module, origin)?;
                if &location != declaration {
                    matches.borrow_mut().push(location);
                }
            }
            return None;
        }
        if let Mode::Audit { names, matches } = self.mode {
            if names.contains(&binding.name) {
                matches.borrow_mut().bindings.push((
                    self.graph.source_map.local(self.module, origin)?,
                    self.graph.source_map.local(module, binding.span)?,
                ));
            }
            return None;
        }
        Some(DefinitionBinding {
            origin: self.graph.source_map.local(self.module, origin)?,
            target: self.graph.source_map.local(module, binding.span)?,
            name: binding.name.into(),
            kind: binding.kind.label().into(),
        })
    }

    fn declare(
        &self,
        scope: &mut Scope<'a>,
        name: &'a str,
        span: Span,
        kind: Kind<'a>,
    ) -> Option<DefinitionBinding> {
        let binding = Binding { name, span, kind };
        if let Mode::Audit { names, matches } = self.mode {
            if names.contains(&name) && scope.contains_key(name) {
                let mut matches = matches.borrow_mut();
                if matches.collision.is_none() {
                    matches.collision = self.graph.source_map.local(self.module, span);
                }
            }
        }
        scope
            .entry(name)
            .and_modify(|existing| *existing = None)
            .or_insert(Some(binding));
        self.target(span, self.module, binding)
    }

    fn reference(
        &self,
        scope: &Scope<'a>,
        name: &str,
        span: Span,
        accepts: impl FnOnce(Kind<'a>) -> bool,
    ) -> Option<DefinitionBinding> {
        if !self.contains(span) {
            return None;
        }
        let binding = (*scope.get(name)?)?;
        accepts(binding.kind).then_some(())?;
        self.target(span, self.module, binding)
    }

    fn function(&self, function: &'a Function) -> Option<DefinitionBinding> {
        let mut scope = Scope::new();
        for (name, _, span) in &function.args {
            if let Some(hit) = self.declare(&mut scope, name, *span, Kind::FunctionArgument) {
                return Some(hit);
            }
        }
        self.statements(&function.body, &mut scope, 0)
    }

    fn processor(&self, processor: &'a Processor) -> Option<DefinitionBinding> {
        use Kind::*;
        let mut scope = Scope::new();
        let default_scope = Scope::new();
        for arg in &processor.args {
            if let Some(hit) = self.declare(&mut scope, &arg.name, arg.span, ProcessorArgument) {
                return Some(hit);
            }
            if let Some(hit) = self.field_expressions(arg, &default_scope) {
                return Some(hit);
            }
        }
        for field in &processor.fields {
            let kind = match field.kind.as_str() {
                "input" => Input,
                "output" => Output,
                "param" => Parameter,
                "state" => State,
                "note" => Note,
                "delay" => Delay,
                "scratch" => Scratch,
                "sample_lane" => SampleLane,
                _ => continue,
            };
            if let Some(hit) = self.declare(&mut scope, &field.name, field.span, kind) {
                return Some(hit);
            }
            if let Some(hit) = self.field_expressions(field, &scope) {
                return Some(hit);
            }
        }
        for (name, ty, span) in &processor.children {
            if let Some(hit) = self.declare(&mut scope, name, *span, Node(ty)) {
                return Some(hit);
            }
        }
        for (members, array) in [(&processor.arrays, true), (&processor.groups, false)] {
            for (name, ty, count, span) in members {
                if let Some(hit) = self.declare(
                    &mut scope,
                    name,
                    *span,
                    if array { Array(ty) } else { Group(ty) },
                ) {
                    return Some(hit);
                }
                if let Count::Computed(expr) = count {
                    if let Some(hit) = self.expr(expr, &scope, Context::Constant) {
                        return Some(hit);
                    }
                }
            }
        }
        for given in &processor.given {
            if let Some(Binding {
                kind: Node(ty) | Array(ty) | Group(ty),
                ..
            }) = scope.get(given.node.as_str()).copied().flatten()
            {
                if let Some(hit) = self.label(&given.names, ty, "argument") {
                    return Some(hit);
                }
            }
            if let Some(hit) = self.expressions(&given.args, &scope, Context::Constant) {
                return Some(hit);
            }
        }
        processor
            .rest
            .as_ref()
            .and_then(|expr| self.expr(expr, &scope, Context::Rest))
            .or_else(|| self.statements(&processor.body, &mut scope, 0))
    }

    fn field_expressions(&self, field: &Field, scope: &Scope<'a>) -> Option<DefinitionBinding> {
        let count = match &field.capacity {
            Some(Count::Computed(expr)) => Some(expr),
            _ => None,
        };
        let range = field.attributes.range.as_ref();
        [
            field.init.as_ref(),
            count,
            range.map(|(lo, _, _)| lo),
            range.map(|(_, hi, _)| hi),
        ]
        .into_iter()
        .flatten()
        .find_map(|expr| self.expr(expr, scope, Context::Constant))
    }

    fn statements(
        &self,
        body: &'a [Statement],
        scope: &mut Scope<'a>,
        when: usize,
    ) -> Option<DefinitionBinding> {
        use StatementKind::*;
        for stmt in body {
            if matches!(self.mode, Mode::At(offset) if stmt.span.start > offset) {
                break;
            }
            if !self.contains(stmt.span) {
                match &stmt.kind {
                    Let(name, _, _, span) => {
                        self.declare(scope, name, *span, Kind::Local);
                    }
                    Var(name, _, _, span) => {
                        self.declare(scope, name, *span, Kind::Mutable(when));
                    }
                    Bind(binders, _) => {
                        for binder in binders {
                            if let Some(name) = &binder.name {
                                self.declare(scope, name, binder.span, Kind::Local);
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }
            let hit = match &stmt.kind {
                Let(name, _, value, span) => self
                    .expr(value, scope, Context::Body)
                    .or_else(|| self.declare(scope, name, *span, Kind::Local)),
                Var(name, _, value, span) => self
                    .expr(value, scope, Context::Body)
                    .or_else(|| self.declare(scope, name, *span, Kind::Mutable(when))),
                Bind(binders, value) => self.expr(value, scope, Context::Body).or_else(|| {
                    binders.iter().find_map(|binder| {
                        binder
                            .name
                            .as_deref()
                            .and_then(|name| self.declare(scope, name, binder.span, Kind::Local))
                    })
                }),
                Assign(name, next, value, span) => self
                    .reference(scope, name, *span, |kind| match kind {
                        Kind::State => *next,
                        Kind::Delay => *next && when == 0,
                        Kind::Output => !*next && when == 0,
                        Kind::Mutable(depth) => !*next && when == depth,
                        _ => false,
                    })
                    .or_else(|| self.expr(value, scope, Context::Body)),
                ScratchStore(name, span, values) => self
                    .reference(scope, name, *span, |kind| matches!(kind, Kind::Scratch))
                    .or_else(|| self.expressions(values.as_slice(), scope, Context::Body)),
                Return(expr) => self.expr(expr, scope, Context::Body),
                When(condition, inner) => self
                    .expr(condition, scope, Context::Body)
                    .or_else(|| self.statements(inner, &mut scope.clone(), when + 1)),
                For(name, span, low, high, inner) => self
                    .expr(low, scope, Context::Constant)
                    .or_else(|| self.expr(high, scope, Context::Constant))
                    .or_else(|| {
                        let mut inner_scope = scope.clone();
                        self.declare(&mut inner_scope, name, *span, Kind::LoopIndex)
                            .or_else(|| self.statements(inner, &mut inner_scope, when))
                    }),
                Completion(completion) => self
                    .expressions(&completion.expressions, scope, Context::Body)
                    .or_else(|| {
                        completion.controls.iter().find_map(|(name, span)| {
                            self.reference(scope, name, *span, |kind| match kind {
                                Kind::Note => completion.voice,
                                Kind::Parameter => !completion.voice,
                                _ => false,
                            })
                        })
                    }),
            };
            if matches!(self.mode, Mode::At(_)) {
                return hit;
            }
        }
        None
    }

    fn expressions(
        &self,
        expressions: &[Expr],
        scope: &Scope<'a>,
        context: Context,
    ) -> Option<DefinitionBinding> {
        expressions
            .iter()
            .find_map(|expr| self.expr(expr, scope, context))
    }

    fn expr(&self, expr: &Expr, scope: &Scope<'a>, context: Context) -> Option<DefinitionBinding> {
        use Kind::*;
        match &expr.kind {
            ExprKind::Literal(_) => None,
            ExprKind::Name(name) => {
                self.reference(scope, name, expr.span, |kind| context.reads(kind))
            }
            ExprKind::Unary(_, value) => self.expr(value, scope, context),
            ExprKind::Binary(_, left, right) => self
                .expr(left, scope, context)
                .or_else(|| self.expr(right, scope, context)),
            ExprKind::List(items) => self.expressions(items, scope, context),
            ExprKind::Element(name, index, call) => {
                let (args, names) = call.as_ref()?;
                if context != Context::Body {
                    return None;
                }
                self.expr(index, scope, Context::Constant)
                    .or_else(|| {
                        self.reference(scope, name, expr.span, |kind| matches!(kind, Array(_)))
                    })
                    .or_else(|| match scope.get(name.as_str()).copied().flatten()?.kind {
                        Array(ty) => self.label(names, ty, "input"),
                        _ => None,
                    })
                    .or_else(|| self.expressions(args, scope, context))
            }
            ExprKind::Call(name, args, names) => {
                let instance = scope
                    .get(name.as_str())
                    .copied()
                    .flatten()
                    .and_then(|binding| match binding.kind {
                        Node(ty) | Group(ty) if context == Context::Body => Some(ty),
                        _ => None,
                    });
                if let Some(ty) = instance {
                    return self
                        .reference(scope, name, expr.span, |kind| {
                            matches!(kind, Node(_) | Group(_))
                        })
                        .or_else(|| self.label(names, ty, "input"))
                        .or_else(|| self.expressions(args, scope, context));
                }
                if let Some(operand) = self.special_operand(name, scope, context) {
                    let (first, rest) = args.split_first()?;
                    let hit = match &first.kind {
                        ExprKind::Name(resource) if names.is_empty() => {
                            self.reference(scope, resource, first.span, |kind| {
                                operand.accepts(kind)
                            })
                        }
                        _ => None,
                    };
                    return hit.or_else(|| self.expressions(rest, scope, context));
                }
                self.label(names, name, "fn")
                    .or_else(|| self.expressions(args, scope, context))
            }
        }
    }

    fn special_operand(&self, name: &str, scope: &Scope<'a>, context: Context) -> Option<Operand> {
        use Kind::*;
        if !matches!(
            name,
            "tap"
                | "tap_lerp"
                | "sample_read_clamp"
                | "sample_read_wrap"
                | "scratch_read"
                | "resting"
                | "table_read"
                | "table_read_wrap"
                | "table_lerp_wrap"
                | "table_cycle"
        ) {
            return None;
        }
        if self
            .unit
            .syntax
            .ast
            .functions
            .iter()
            .any(|function| function.name == name)
        {
            return None;
        }
        let streams = || {
            scope
                .values()
                .flatten()
                .any(|item| matches!(item.kind, Scratch | SampleLane))
        };
        match name {
            "tap" | "tap_lerp" if context != Context::Constant => Some(Operand::Delay),
            "sample_read_clamp" | "sample_read_wrap" if streams() => Some(Operand::SampleLane),
            "scratch_read" if streams() => Some(Operand::Scratch),
            "resting" if context == Context::Rest => Some(Operand::Resting),
            "table_read" | "table_read_wrap" | "table_lerp_wrap" | "table_cycle"
                if self
                    .graph
                    .units
                    .values()
                    .any(|unit| !unit.syntax.ast.tables.is_empty()) =>
            {
                Some(Operand::Table)
            }
            _ => None,
        }
    }

    fn label(
        &self,
        labels: &[(String, Span)],
        callee: &str,
        role: &str,
    ) -> Option<DefinitionBinding> {
        labels
            .iter()
            .filter(|(name, span)| {
                self.contains(*span)
                    && !matches!(self.mode, Mode::References { name: sought, .. } if name != sought)
                    && !matches!(self.mode, Mode::Audit { names, .. } if !names.contains(&name.as_str()))
            })
            .find_map(|(name, origin)| self.label_target(labels, name, *origin, callee, role))
    }

    fn label_target(
        &self,
        labels: &[(String, Span)],
        name: &str,
        origin: Span,
        callee: &str,
        role: &str,
    ) -> Option<DefinitionBinding> {
        if labels.iter().filter(|(label, _)| label == name).count() != 1 {
            return None;
        }
        let kind = if role == "fn" { "fn" } else { "processor" };
        let (module, resolved) = self.graph.lookup(self.module, callee, kind, origin).ok()?;
        let syntax = &self.graph.units[&module].syntax;
        if syntax
            .declarations
            .iter()
            .filter(|item| item.name == resolved)
            .count()
            != 1
        {
            return None;
        }
        let (span, kind) = if role == "fn" {
            let function = syntax
                .ast
                .functions
                .iter()
                .find(|function| function.name == resolved)?;
            (
                function
                    .args
                    .iter()
                    .find(|(argument, _, _)| argument == name)?
                    .2,
                Kind::FunctionArgument,
            )
        } else {
            let processor = syntax
                .ast
                .processors
                .iter()
                .find(|processor| processor.name == resolved)?;
            if role == "input" {
                (
                    processor
                        .fields
                        .iter()
                        .find(|field| field.kind == "input" && field.name == name)?
                        .span,
                    Kind::Input,
                )
            } else {
                (
                    processor.args.iter().find(|arg| arg.name == name)?.span,
                    Kind::ProcessorArgument,
                )
            }
        };
        self.target(origin, &module, Binding { name, span, kind })
    }
}
