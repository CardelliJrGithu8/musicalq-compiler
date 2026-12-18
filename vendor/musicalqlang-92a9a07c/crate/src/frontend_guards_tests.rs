use super::*;

const DEPTH: &str = "expression depth including inlined calls exceeds 1024";

fn definitions(ast: &Ast) -> Definitions<'_> {
    Definitions {
        constants: HashMap::new(),
        tables: vec![],
        none: HashMap::new(),
        functions: ast.functions.iter().map(|f| (f.name.as_str(), f)).collect(),
        processors: ast.processors.iter().map(|p| (p.name.as_str(), p)).collect(),
        collapsed: RefCell::new(HashMap::new()),
    }
}

fn calls<'d, 'a>(defs: &'d Definitions<'a>, work: &'d Cell<usize>, depth: usize) -> Calls<'d, 'a> {
    Calls { defs, work, depth: Cell::new(depth), earlier_only: false, voice: None, count: None }
}

fn expression(ast: &Ast) -> &Expr {
    ast.constants[0].init.as_ref().unwrap()
}

#[test]
fn rf005_plain_visits_consume_the_shared_remaining_budget() {
    let ast = crate::syntax::parse("const N:i32=1+abs(2);").unwrap();
    let defs = definitions(&ast);
    let work = Cell::new(MAX_WORK - 4);
    let calls = calls(&defs, &work, 0);
    assert_eq!(constant_expression(expression(&ast), &defs.constants, &calls).unwrap(), Value::I32(3));
    assert_eq!(work.get(), MAX_WORK);
    assert_eq!(calls.depth.get(), 0);
    let literal = Expr { kind: ExprKind::Literal(Value::I32(1)), span: Span { start: 3, end: 4 } };
    let error = constant_expression(&literal, &defs.constants, &calls).unwrap_err();
    assert!(error.message.starts_with("expansion exceeds 4194304 steps"));
    assert_eq!(error.span, literal.span);
    assert_eq!(work.get(), MAX_WORK + 1);
    assert_eq!(calls.depth.get(), 0);
}

#[test]
fn rf005_delegated_calls_charge_once_and_continue_prior_work() {
    let ast = crate::syntax::parse("fn id(x:i32)->i32 { return x; } const N:i32=1+id(2);").unwrap();
    let defs = definitions(&ast);
    let work = Cell::new(MAX_WORK - 6);
    let calls = calls(&defs, &work, 0);
    assert_eq!(constant_expression(expression(&ast), &defs.constants, &calls).unwrap(), Value::I32(3));
    assert_eq!(work.get(), MAX_WORK);
    let mut lower = Lower::new(&defs, "control", MAX_WORK - 6);
    let mut scope = lower.scope("", &[], Some(expression(&ast))).unwrap();
    lower.expr(expression(&ast), &mut scope).unwrap();
    assert_eq!(lower.work, work.get());
    assert_eq!(calls.depth.get(), 0);
}

#[test]
fn rf005_errors_restore_constant_depth_and_retain_spent_work() {
    let ast = crate::syntax::parse("const N:i32=1+sqrt(true);").unwrap();
    let defs = definitions(&ast);
    let work = Cell::new(7);
    let calls = calls(&defs, &work, 5);
    assert!(constant_expression(expression(&ast), &defs.constants, &calls).is_err());
    assert_eq!(work.get(), 11);
    assert_eq!(calls.depth.get(), 5);
    let literal = Expr { kind: ExprKind::Literal(Value::I32(1)), span: Span::default() };
    constant_expression(&literal, &defs.constants, &calls).unwrap();
    assert_eq!(work.get(), 12);
    assert_eq!(calls.depth.get(), 5);
}

#[test]
fn rf005_delegated_depth_errors_restore_the_outer_context() {
    let ast = crate::syntax::parse("fn id(x:i32)->i32 { return x; } const N:i32=id(1);").unwrap();
    let defs = definitions(&ast);
    let work = Cell::new(0);
    let calls = calls(&defs, &work, 1023);
    assert_eq!(constant_expression(expression(&ast), &defs.constants, &calls).unwrap_err().message, DEPTH);
    assert_eq!(calls.depth.get(), 1023);
    assert_eq!(work.get(), 2);
}

#[test]
fn rf005_lower_entries_keep_active_depth() {
    let ast = crate::syntax::parse("processor P { state n:i32=1+0; param k:f32=0.0 from 0.0+0.0 to 1.0; delay z:sample[1+0]; output y:sample; process { z<-0.0; y=0.0; } }").unwrap();
    let defs = definitions(&ast);
    let mut lower = Lower::new(&defs, "P", 0);
    lower.depth = 1023;
    let fields = &ast.processors[0].fields;
    assert_eq!(lower.initial(&fields[0], None).unwrap_err().message, DEPTH);
    assert_eq!(lower.depth, 1023);
    assert_eq!(lower.work, 2);
    assert_eq!(lower.param_info(&fields[1], Value::F32(0.0), None).unwrap_err().message, DEPTH);
    assert_eq!(lower.depth, 1023);
    assert_eq!(lower.work, 4);
    assert_eq!(lower.count(fields[2].capacity.as_ref().unwrap(), &CAPACITY).unwrap_err().message, DEPTH);
    assert_eq!(lower.depth, 1023);
    assert_eq!(lower.work, 6);
    let ast = crate::syntax::parse("const N:i32=1+0;").unwrap();
    let work = Cell::new(lower.work);
    assert_eq!(period(&[expression(&ast).clone()], Span::default(), &defs.constants, &defs, &work, lower.depth).unwrap_err().message, DEPTH);
    assert_eq!(work.get(), 8);
}

#[test]
fn rf005_range_errors_retain_work_in_lower() {
    let ast = crate::syntax::parse("processor P { param k:f32=0.0 from 0.0+0.0 to 1.0; output y:sample; process { y=k; } }").unwrap();
    let defs = definitions(&ast);
    let mut lower = Lower::new(&defs, "P", MAX_WORK - 1);
    let error = lower.param_info(&ast.processors[0].fields[0], Value::F32(0.0), None).unwrap_err();
    assert!(error.message.starts_with("expansion exceeds 4194304 steps"));
    assert_eq!(lower.work, MAX_WORK + 1);
    assert_eq!(lower.depth, 0);
}

#[test]
fn rf005_literal_period_uses_depth_and_work_but_keeps_invalid_diagnostics() {
    let ast = crate::syntax::parse("const N:i32=1;").unwrap();
    let defs = definitions(&ast);
    let work = Cell::new(MAX_WORK - 1);
    let argument = expression(&ast).clone();
    assert_eq!(period(&[argument.clone()], argument.span, &defs.constants, &defs, &work, 1023).unwrap(), 1);
    assert_eq!(work.get(), MAX_WORK);
    let error = period(&[argument.clone()], argument.span, &defs.constants, &defs, &work, 0).unwrap_err();
    assert!(error.message.starts_with("expansion exceeds 4194304 steps"));
    assert_eq!(work.get(), MAX_WORK + 1);
    let work = Cell::new(0);
    assert_eq!(period(&[argument.clone()], argument.span, &defs.constants, &defs, &work, 1024).unwrap_err().message, DEPTH);
    assert_eq!(work.get(), 1);
    let invalid = Expr { kind: ExprKind::Literal(Value::I32(0)), span: argument.span };
    let work = Cell::new(MAX_WORK);
    assert_eq!(period(&[invalid], argument.span, &defs.constants, &defs, &work, 1024).unwrap_err().message, "every(0): the period must be from 1 to 1048576 ticks");
    assert_eq!(work.get(), MAX_WORK);
}

#[test]
fn rf005_computed_table_words_keep_count_and_prior_work() {
    let ast = crate::syntax::parse("fn word(i:i32)->f32 { return to_f32(i); } table t:f32[1+0]=word;").unwrap();
    let defs = definitions(&ast);
    let table = &ast.tables[0];
    let work = Cell::new(MAX_WORK - 8);
    assert_eq!(computed_words(&ast, table, "word", table.span, &defs, &work).unwrap(), vec![0]);
    assert_eq!(work.get(), MAX_WORK);
    let work = Cell::new(MAX_WORK - 7);
    let error = computed_words(&ast, table, "word", table.span, &defs, &work).unwrap_err();
    assert!(error.message.starts_with("expansion exceeds 4194304 steps"));
    assert!(error.message.contains("word 0"));
    assert_eq!(work.get(), MAX_WORK + 1);
}
