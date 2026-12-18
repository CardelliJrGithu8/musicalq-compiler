use crate::ir::{Type, Value};
use crate::{Error, Result, Span};

#[derive(Clone, Debug)]
struct Token {
    text: String,
    span: Span,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Literal(Value),
    Name(String),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>, Vec<(String, Span)>),
    List(Vec<Expr>),
    Element(String, Box<Expr>, Option<(Vec<Expr>, Vec<(String, Span)>)>),
}

impl Drop for Expr {
    fn drop(&mut self) {
        let mut pending = Vec::new();
        detach(&mut self.kind, &mut pending);
        while let Some(mut e) = pending.pop() {
            detach(&mut e.kind, &mut pending);
        }
    }
}

fn detach(kind: &mut ExprKind, pending: &mut Vec<Expr>) {
    match std::mem::replace(kind, ExprKind::Literal(Value::Bool(false))) {
        ExprKind::Unary(_, a) => pending.push(*a),
        ExprKind::Binary(_, a, b) => {
            pending.push(*a);
            pending.push(*b);
        }
        ExprKind::Call(_, args, _) | ExprKind::List(args) => pending.extend(args),
        ExprKind::Element(_, index, call) => {
            pending.push(*index);
            pending.extend(call.into_iter().flat_map(|(args, _)| args));
        }
        ExprKind::Literal(_) | ExprKind::Name(_) => {}
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub kind: String,
    pub name: String,
    pub ty: Type,
    pub init: Option<Expr>,
    pub span: Span,
    pub capacity: Option<Count>,
    pub attributes: Attributes,
}

pub const COUNT_HOLDS: &str = "a constant i32 expression (literals, constants, operators, function calls)";

#[derive(Clone, Debug)]
pub enum Count {
    Literal(u32),
    Computed(Expr),
}

impl Count {
    pub fn computed(&mut self) -> Option<&mut Expr> {
        match self {
            Count::Computed(e) => Some(e),
            Count::Literal(_) => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Attributes {
    pub range: Option<(Expr, Expr, Span)>,
    pub log: Option<Span>,
    pub steps: Option<(u32, Span)>,
    pub labels: Option<(Vec<String>, Span)>,
    pub unit: Option<(String, Span)>,
    pub title: Option<(String, Span)>,
    pub id: Option<(u32, Span)>,
}

pub const MAX_STRING: usize = 64;
pub const MAX_STEPS: u32 = 1 << 20;
pub const MAX_ID: u32 = (1 << 31) - 1;
const ATTRIBUTES: [&str; 7] = ["from", "log", "steps", "labels", "unit", "title", "id"];

#[derive(Clone, Debug)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum StatementKind {
    Let(String, Option<Type>, Expr, Span),
    Var(String, Option<Type>, Expr, Span),
    For(String, Span, Expr, Expr, Vec<Statement>),
    Bind(Vec<Binder>, Expr),
    Assign(String, bool, Expr, Span),
    ScratchStore(String, Span, Box<[Expr; 2]>),
    Return(Expr),
    When(Expr, Vec<Statement>),
    Completion(Box<CompletionDeclaration>),
}

#[derive(Clone, Debug)]
pub struct CompletionDeclaration {
    pub voice: bool,
    pub expressions: [Expr; 3],
    pub controls: [(String, Span); 2],
}

#[derive(Clone, Debug)]
pub struct Binder {
    pub name: Option<String>,
    pub ty: Option<Type>,
    pub span: Span,
}

pub const MAX_PORTS: usize = 64;

pub const MAX_ARRAY: u32 = 1024;

pub const INTRINSICS: [&str; 2] = ["sqrt", "abs"];

pub const SELECTORS: [&str; 3] = ["min", "max", "clamp"];

fn radix_literal(text: &str) -> Option<std::result::Result<u32, String>> {
    let (bits, name, shape, most) = match text.as_bytes().get(..2)? {
        b"0x" => (4, "hexadecimal", "0x and then digits 0-9, a-f or A-F", 8),
        b"0b" => (1, "binary", "0b and then digits 0 and 1", 32),
        b"0X" | b"0B" => {
            return Some(Err(
                "the prefix of a hexadecimal or binary literal is lower case: 0x or 0b".into(),
            ))
        }
        _ => return None,
    };
    let digits = &text[2..];
    let malformed = || format!("a {name} literal is {shape}; an underscore may stand between two digits");
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return Some(Err(malformed()));
    }
    let (mut value, mut count) = (0u32, 0);
    for c in digits.chars().filter(|c| *c != '_') {
        let Some(digit) = c.to_digit(1 << bits) else {
            return Some(Err(malformed()));
        };
        count += 1;
        if count > most {
            return Some(Err(format!(
                "a {name} literal has at most {most} digits, the 32 bits of an i32"
            )));
        }
        value = value << bits | digit;
    }
    Some(Ok(value))
}

fn separated(text: &str) -> std::result::Result<String, String> {
    let b = text.as_bytes();
    let between = |i: usize| i > 0 && b[i - 1].is_ascii_digit() && b.get(i + 1).is_some_and(u8::is_ascii_digit);
    if (0..b.len()).any(|i| b[i] == b'_' && !between(i)) {
        return Err("an underscore in a number stands between two digits".into());
    }
    Ok(text.replace('_', ""))
}

fn whole_literal(text: &str) -> Option<u32> {
    match radix_literal(text) {
        Some(bits) => bits.ok(),
        None => separated(text)
            .ok()
            .filter(|t| t.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|t| t.parse().ok()),
    }
}

const RESERVED: [&str; 37] = [
    "const",
    "fn",
    "processor",
    "input",
    "output",
    "param",
    "state",
    "node",
    "process",
    "let",
    "return",
    "select",
    "to_f32",
    "sample_rate",
    "while",
    "loop",
    "for",
    "delay",
    "tap",
    "voices",
    "note",
    "rest",
    "when",
    "sin",
    "tan",
    "tanh",
    "exp",
    "sin2pi",
    "exp2",
    "every",
    "sqrt",
    "abs",
    "min",
    "max",
    "clamp",
    "to_i32",
    "log2",
];

pub const BUILTINS: [&str; 7] = ["sin", "sin2pi", "tan", "tanh", "exp", "exp2", "log2"];

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub args: Vec<(String, Type, Span)>,
    pub ty: Type,
    pub body: Vec<Statement>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Given {
    pub node: String,
    pub args: Vec<Expr>,
    pub names: Vec<(String, Span)>,
    pub span: Span,
}

pub const MAX_ARGUMENTS: usize = 16;

#[derive(Clone, Debug)]
pub struct Processor {
    pub name: String,
    pub args: Vec<Field>,
    pub given: Vec<Given>,
    pub fields: Vec<Field>,
    pub children: Vec<(String, String, Span)>,
    pub arrays: Vec<(String, String, Count, Span)>,
    pub groups: Vec<(String, String, Count, Span)>,
    pub rest: Option<Expr>,
    pub body: Vec<Statement>,
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub struct Ast {
    pub constants: Vec<Field>,
    pub tables: Vec<Field>,
    pub functions: Vec<Function>,
    pub processors: Vec<Processor>,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub path: String,
    pub alias: String,
    pub span: Span,
    pub path_span: Span,
    pub alias_span: Span,
}

#[derive(Clone, Debug)]
pub struct Declaration {
    pub name: String,
    pub kind: String,
    pub name_span: Span,
    pub span: Span,
    pub export_span: Option<Span>,
}

#[derive(Clone, Debug)]
pub struct ModuleSyntax {
    pub ast: Ast,
    pub imports: Vec<Import>,
    pub declarations: Vec<Declaration>,
    pub processor_types: Vec<(String, Span)>,
    pub token_count: usize,
}

pub fn reserved_binding(name: &str) -> bool {
    RESERVED.contains(&name) || matches!(name, "true" | "false" | "table_read")
}

pub(crate) fn formatting_tokens(source: &str) -> Result<Vec<Span>> {
    Ok(lex(source)?.into_iter().filter(|token| token.span.start < token.span.end).map(|token| token.span).collect())
}

fn lex(source: &str) -> Result<Vec<Token>> {
    if source.len() > 1_000_000 {
        return Err(Error::new(Span::default(), "source exceeds 1 MB bound"));
    }
    let b = source.as_bytes();
    let mut i = 0;
    let mut depth = 0i32;
    let mut tokens = Vec::new();
    let lone = |i: usize| -> Result<()> {
        if b[i] == b'\r' && b.get(i + 1) != Some(&b'\n') {
            return Err(Error::new(
                Span {
                    start: i,
                    end: i + 1,
                },
                "lone carriage return; use LF or CRLF line endings",
            ));
        }
        Ok(())
    };
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            lone(i)?;
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                lone(i)?;
                i += 1;
            }
            continue;
        }
        let start = i;
        if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            if i - start > 64 {
                return Err(Error::new(
                    Span { start, end: i },
                    "identifier exceeds 64 bytes",
                ));
            }
        } else if b[i] == b'0' && i + 1 < b.len() && matches!(b[i + 1], b'x' | b'b' | b'X' | b'B') {
            i += 2;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
        } else if b[i].is_ascii_digit() {
            i += 1;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                i += 1;
            }
            if i < b.len() && b[i] == b'.' {
                i += 1;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                    i += 1;
                }
            }
            if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                i += 1;
                if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
                    i += 1;
                }
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                    i += 1;
                }
            }
        } else if b[i..].starts_with(b">>>") {
            i += 3;
        } else if [b"<-", b"->", b"<=", b">=", b"==", b"!=", b"&&", b"||", b"<<", b">>"]
            .iter()
            .any(|x| b[i..].starts_with(*x))
        {
            i += 2;
        } else if b"{}():;,+-*/<>=![].&|^".contains(&b[i]) {
            if b"{(".contains(&b[i]) {
                depth += 1;
            }
            if b"})".contains(&b[i]) {
                depth -= 1;
            }
            if depth > 64 {
                return Err(Error::new(Span { start, end: i + 1 }, "nesting exceeds 64"));
            }
            i += 1;
        } else if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if !(0x20..=0x7e).contains(&b[i]) || b[i] == b'\\' {
                    return Err(Error::new(
                        Span {
                            start: i,
                            end: i + 1,
                        },
                        "a string holds printable ASCII on one line, without backslashes",
                    ));
                }
                i += 1;
            }
            if i >= b.len() {
                return Err(Error::new(Span { start, end: i }, "unterminated string"));
            }
            i += 1;
            if i - start - 2 > 240 {
                return Err(Error::new(
                    Span { start, end: i },
                    "a source path string is at most 240 bytes",
                ));
            }
        } else {
            return Err(Error::new(
                Span {
                    start,
                    end: start + 1,
                },
                "unsupported character; identifiers are ASCII",
            ));
        }
        tokens.push(Token {
            text: source[start..i].into(),
            span: Span { start, end: i },
        });
        if tokens.len() > 50_000 {
            return Err(Error::new(
                tokens.last().unwrap().span,
                "token bound exceeded",
            ));
        }
    }
    tokens.push(Token {
        text: "<eof>".into(),
        span: Span {
            start: b.len(),
            end: b.len(),
        },
    });
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    expr_depth: usize,
    builtins: bool,
    processor_types: Vec<(String, Span)>,
}

impl Parser {
    fn peek(&self) -> &str {
        &self.tokens[self.pos].text
    }
    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }
    fn take(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        t
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek() == s {
            self.take();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(Error::new(
                self.span(),
                format!("expected '{s}', found '{}'", self.peek()),
            ))
        }
    }
    fn name(&mut self) -> Result<Token> {
        let t = self.take();
        if t.text
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
            && t.text != "true"
            && t.text != "false"
        {
            Ok(t)
        } else {
            Err(Error::new(t.span, "expected identifier"))
        }
    }
    fn declared(&mut self) -> Result<Token> {
        let t = self.name()?;
        if RESERVED.contains(&t.text.as_str())
            && !(self.builtins && BUILTINS.contains(&t.text.as_str()))
        {
            return Err(Error::new(
                t.span,
                format!("'{}' is reserved and cannot be declared", t.text),
            ));
        }
        Ok(t)
    }
    fn qualified(&mut self) -> Result<Token> {
        let mut token = self.name()?;
        if self.peek() == "." {
            let dot = self.take();
            let tail = if self.peek() == "." {
                self.name()?
            } else {
                self.name().map_err(|_| {
                    Error::new(dot.span, "expected a declaration name after the dot")
                })?
            };
            token.text.push('.');
            token.text.push_str(&tail.text);
            token.span.end = tail.span.end;
            if self.peek() == "." {
                return Err(Error::new(
                    self.span(),
                    "qualified names have exactly one alias and declaration",
                ));
            }
        }
        Ok(token)
    }
    fn ty(&mut self) -> Result<Type> {
        let t = self.take();
        match t.text.as_str() {
            "f32" | "sample" => Ok(Type::F32),
            "i32" => Ok(Type::I32),
            "bool" => Ok(Type::Bool),
            _ => Err(Error::new(t.span, "expected sample, f32, i32 or bool")),
        }
    }
    fn field(&mut self, kind: String) -> Result<Field> {
        let n = self.declared()?;
        self.expect(":")?;
        let ty = self.ty()?;
        let init = if self.eat("=") {
            Some(self.expr(0)?)
        } else {
            None
        };
        let attributes = self.attributes(&kind)?;
        self.expect(";")?;
        Ok(Field {
            kind,
            name: n.text,
            ty,
            init,
            span: n.span,
            capacity: None,
            attributes,
        })
    }
    fn table(&mut self) -> Result<Field> {
        let n = self.declared()?;
        self.expect(":")?;
        let ty = self.ty()?;
        if ty != Type::F32 {
            return Err(Error::new(n.span, "table elements must be f32"));
        }
        self.expect("[")?;
        let capacity = self.count("table length", crate::table_resource::MAX_ELEMENTS as u32, "")?;
        self.expect("]")?;
        self.expect("=")?;
        let init = self.expr(0)?;
        self.expect(";")?;
        Ok(Field {
            kind: "table".into(),
            name: n.text,
            ty,
            init: Some(init),
            span: n.span,
            capacity: Some(capacity),
            attributes: Attributes::default(),
        })
    }
    fn string(&mut self) -> Result<String> {
        let t = self.take();
        if t.text.starts_with('"')
            && t.text.ends_with('"')
            && t.text.len().saturating_sub(2) > MAX_STRING
        {
            return Err(Error::new(
                t.span,
                format!("a string is at most {MAX_STRING} bytes"),
            ));
        }
        match t.text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Some(s) if t.text.len() >= 2 && s.len() <= MAX_STRING => Ok(s.to_string()),
            _ => Err(Error::new(
                t.span,
                format!("expected a string in double quotes, found '{}'", t.text),
            )),
        }
    }
    fn expression_count(&self) -> bool {
        let text = |k: usize| self.tokens.get(self.pos + k).map_or("", |t| t.text.as_str());
        let literal = |t: &str| t.as_bytes().first().is_some_and(u8::is_ascii_digit) || t == "true" || t == "false";
        let operator = |t: &str| {
            matches!(
                t,
                "||" | "&&" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "|" | "^" | "&" | "<<" | ">>" | ">>>" | "+" | "-" | "*" | "/"
            )
        };
        let first = text(0);
        if literal(first) {
            operator(text(1))
        } else if first == "-" || first == "!" {
            !literal(text(1)) || operator(text(2))
        } else {
            first == "(" || first.as_bytes().first().is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        }
    }
    fn count(&mut self, what: &str, most: u32, unit: &str) -> Result<Count> {
        if self.expression_count() {
            return self.expr(0).map(Count::Computed).map_err(|mut e| {
                if e.message == "expected expression" {
                    let found = self.tokens.iter().find(|t| t.span.start == e.span.start).map_or("", |t| t.text.as_str());
                    e.message = format!("{what} must be {COUNT_HOLDS} from 1 to {most}{unit}; found '{found}' where an expression is expected");
                } else if e.message == "a per-voice list needs one value per voice" {
                    e.message = "a count is one value, not a list".into();
                }
                e
            });
        }
        let t = self.take();
        whole_literal(&t.text)
            .filter(|v| (1..=most).contains(v))
            .map(Count::Literal)
            .ok_or_else(|| Error::new(t.span, format!("{what} must be an integer literal from 1 to {most}{unit}")))
    }
    fn whole(&mut self, what: &str, low: u32, high: u32) -> Result<u32> {
        let t = self.take();
        whole_literal(&t.text)
            .filter(|v| (low..=high).contains(v))
            .ok_or_else(|| {
                Error::new(
                    t.span,
                    format!("{what} must be an integer literal from {low} to {high}"),
                )
            })
    }
    fn attributes(&mut self, kind: &str) -> Result<Attributes> {
        let mut a = Attributes::default();
        while ATTRIBUTES.contains(&self.peek()) {
            let word = self.take();
            if kind != "param" {
                return Err(Error::new(
                    word.span,
                    format!(
                        "'{}' describes a parameter; it applies only to param declarations",
                        word.text
                    ),
                ));
            }
            let at = word.span;
            let given = match word.text.as_str() {
                "from" => a.range.is_some(),
                "log" => a.log.is_some(),
                "steps" => a.steps.is_some(),
                "labels" => a.labels.is_some(),
                "unit" => a.unit.is_some(),
                "title" => a.title.is_some(),
                _ => a.id.is_some(),
            };
            if given {
                return Err(Error::new(at, format!("'{}' is given twice", word.text)));
            }
            match word.text.as_str() {
                "from" => {
                    let low = self.expr(0)?;
                    self.expect("to")?;
                    let high = self.expr(0)?;
                    a.range = Some((low, high, at));
                }
                "log" => a.log = Some(at),
                "steps" => a.steps = Some((self.whole("steps", 1, MAX_STEPS)?, at)),
                "labels" => {
                    let mut list = vec![self.string()?];
                    while self.eat(",") {
                        list.push(self.string()?);
                    }
                    a.labels = Some((list, at));
                }
                "unit" => a.unit = Some((self.string()?, at)),
                "title" => a.title = Some((self.string()?, at)),
                _ => a.id = Some((self.whole("an id", 0, MAX_ID)?, at)),
            }
        }
        Ok(a)
    }
    fn buffer(&mut self, kind: String) -> Result<Field> {
        let n = self.declared()?;
        self.expect(":")?;
        let ty = self.ty()?;
        self.expect("[")?;
        let capacity = if kind == "delay" {
            self.count("delay capacity", crate::ir::MAX_DELAY_CAPACITY, " samples")?
        } else {
            self.count("scratch capacity", crate::ir::MAX_EXACT_STATE_BYTES as u32 / 4, " words")?
        };
        self.expect("]")?;
        self.expect(";")?;
        Ok(Field {
            kind,
            name: n.text,
            ty,
            init: None,
            span: n.span,
            capacity: Some(capacity),
            attributes: Attributes::default(),
        })
    }
    fn binders(&mut self) -> Result<Vec<Binder>> {
        let mut binders = Vec::new();
        loop {
            binders.push(if self.peek() == "_" {
                let span = self.take().span;
                if self.peek() == ":" {
                    return Err(Error::new(
                        self.span(),
                        "a discarded output '_' takes no type; name the binder to state one",
                    ));
                }
                Binder {
                    name: None,
                    ty: None,
                    span,
                }
            } else {
                let n = self.declared()?;
                let ty = if self.eat(":") {
                    Some(self.ty()?)
                } else {
                    None
                };
                Binder {
                    name: Some(n.text),
                    ty,
                    span: n.span,
                }
            });
            if self.eat(")") {
                return Ok(binders);
            }
            self.expect(",")?;
        }
    }
    fn word(&self, ahead: usize) -> bool {
        self.tokens
            .get(self.pos + ahead)
            .and_then(|t| t.text.as_bytes().first())
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    }
    fn range_mark(&mut self) -> Result<()> {
        let first = self.span();
        let decimal = |t: &str| {
            t.as_bytes().first().is_some_and(u8::is_ascii_digit)
                && t.bytes().all(|b| b.is_ascii_digit() || b == b'_')
        };
        let mut depth = 0usize;
        let mut i = self.pos;
        while i + 1 < self.tokens.len() && !matches!(self.tokens[i].text.as_str(), "{" | ";") {
            let span = self.tokens[i].span;
            let after = self.tokens[i + 1].span;
            let touching = self.tokens[i + 1].text == "." && after.start == span.end;
            match self.tokens[i].text.as_str() {
                "(" | "[" => depth += 1,
                ")" | "]" => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 && touching && self.tokens[i].text == "." {
                if i > self.pos
                    && decimal(&self.tokens[i - 1].text)
                    && self.tokens[i - 1].span.end != span.start
                {
                    return Err(Error::new(
                        span,
                        "write a range without a space before '..', as in 0..7",
                    ));
                }
                self.tokens[i] = Token {
                    text: "..".into(),
                    span: Span {
                        start: span.start,
                        end: after.end,
                    },
                };
                self.tokens.remove(i + 1);
                return Ok(());
            }
            if depth == 0
                && touching
                && self.tokens[i].text.ends_with('.')
                && self.tokens[i].text.as_bytes()[0].is_ascii_digit()
            {
                self.tokens[i].text.pop();
                self.tokens[i].span.end -= 1;
                self.tokens[i + 1] = Token {
                    text: "..".into(),
                    span: Span {
                        start: span.end - 1,
                        end: after.end,
                    },
                };
                return Ok(());
            }
            i += 1;
        }
        Err(Error::new(first, "a for needs a range: for k in 0..N { ... }"))
    }
    fn processor_arguments(&mut self, span: Span) -> Result<Vec<Field>> {
        let mut args: Vec<Field> = Vec::new();
        loop {
            let n = self.declared()?;
            self.expect(":")?;
            let ty = self.ty()?;
            if self.peek() != "=" {
                return Err(Error::new(
                    n.span,
                    format!("argument '{}' needs a default value, as in {}: i32 = 4, so that the processor can be checked by itself", n.text, n.text),
                ));
            }
            self.take();
            let init = self.expr(0)?;
            if args.iter().any(|a| a.name == n.text) {
                return Err(Error::new(n.span, format!("argument '{}' is declared twice", n.text)));
            }
            args.push(Field {
                kind: "argument".into(),
                name: n.text,
                ty,
                init: Some(init),
                span: n.span,
                capacity: None,
                attributes: Attributes::default(),
            });
            if args.len() > MAX_ARGUMENTS {
                return Err(Error::new(span, format!("a processor has at most {MAX_ARGUMENTS} arguments")));
            }
            if self.eat(")") {
                return Ok(args);
            }
            self.expect(",")?;
        }
    }
    fn given(&mut self, node: &str, span: Span) -> Result<Option<Given>> {
        if !self.eat("(") {
            return Ok(None);
        }
        let (args, names) = self.arguments()?;
        Ok(Some(Given { node: node.into(), args, names, span }))
    }
    fn arguments(&mut self) -> Result<(Vec<Expr>, Vec<(String, Span)>)> {
        let mut args = Vec::new();
        let mut names = Vec::new();
        if !self.eat(")") {
            loop {
                let named = self.tokens.get(self.pos + 1).is_some_and(|n| n.text == ":");
                if !args.is_empty()
                    && self.peek() != ")"
                    && named != (names.len() == args.len())
                {
                    return Err(Error::new(
                        self.span(),
                        "a call's arguments are either all positional or all named",
                    ));
                }
                if named {
                    let n = self.name()?;
                    self.take();
                    names.push((n.text, n.span));
                }
                args.push(self.expr(0)?);
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        Ok((args, names))
    }
    fn body(&mut self) -> Result<Vec<Statement>> {
        self.expect("{")?;
        let mut body = Vec::new();
        while !self.eat("}") {
            if self.peek() == "<eof>" {
                return Err(Error::new(self.span(), "unclosed body"));
            }
            let start = self.span().start;
            if self.peek() == "for" && self.word(1) {
                self.take();
                let index = self.declared()?;
                self.expect("in")?;
                self.range_mark()?;
                let low = self.expr(0)?;
                self.expect("..")?;
                let high = self.expr(0)?;
                if self.peek() != "{" {
                    return Err(Error::new(
                        self.span(),
                        format!(
                            "expected '{{' to open the for body, found '{}'",
                            self.peek()
                        ),
                    ));
                }
                let inner = self.body()?;
                let end = self.tokens[self.pos - 1].span.end;
                body.push(Statement {
                    kind: StatementKind::For(index.text, index.span, low, high, inner),
                    span: Span { start, end },
                });
                continue;
            }
            if self.eat("when") {
                let condition = self.expr(0)?;
                if self.peek() != "{" {
                    return Err(Error::new(
                        self.span(),
                        format!(
                            "expected '{{' to open the when block, found '{}'",
                            self.peek()
                        ),
                    ));
                }
                let inner = self.body()?;
                let end = self.tokens[self.pos - 1].span.end;
                body.push(Statement {
                    kind: StatementKind::When(condition, inner),
                    span: Span { start, end },
                });
                continue;
            }
            let kind = if self.eat("let") {
                let mutable = self.peek() == "mut";
                if mutable && self.tokens.get(self.pos + 1).is_some_and(|t| t.text == "(") {
                    return Err(Error::new(
                        self.tokens[self.pos + 1].span,
                        "let mut binds one name; bind the outputs with let (...) and assign them",
                    ));
                }
                if self.eat("(") {
                    StatementKind::Bind(self.binders()?, {
                        self.expect("=")?;
                        self.expr(0)?
                    })
                } else {
                    let mutable = mutable && self.word(1);
                    if mutable {
                        self.take();
                    }
                    let n = self.declared()?;
                    let ty = if self.eat(":") {
                        Some(self.ty()?)
                    } else {
                        None
                    };
                    self.expect("=")?;
                    let e = self.expr(0)?;
                    if mutable {
                        StatementKind::Var(n.text, ty, e, n.span)
                    } else {
                        StatementKind::Let(n.text, ty, e, n.span)
                    }
                }
            } else if matches!(self.peek(), "completion" | "voice_completion")
                && !matches!(self.tokens[self.pos + 1].text.as_str(), "=" | "<-")
            {
                let voice = self.take().text == "voice_completion";
                let complete = self.expr(0)?;
                self.expect(",")?;
                let on_token = self.expr(0)?;
                self.expect(",")?;
                let off_token = self.expr(0)?;
                self.expect("using")?;
                let on = self.name()?;
                self.expect(",")?;
                let off = self.name()?;
                StatementKind::Completion(Box::new(CompletionDeclaration {
                    voice,
                    expressions: [complete, on_token, off_token],
                    controls: [(on.text, on.span), (off.text, off.span)],
                }))
            } else if self.eat("return") {
                StatementKind::Return(self.expr(0)?)
            } else {
                let n = self.name()?;
                if matches!(n.text.as_str(), "while" | "loop" | "for") {
                    return Err(Error::new(
                        n.span,
                        "source loops are outside the bounded realtime subset",
                    ));
                }
                if self.eat("[") {
                    let index = self.expr(0)?;
                    self.expect("]")?;
                    self.expect("<-")?;
                    StatementKind::ScratchStore(n.text, n.span, Box::new([index, self.expr(0)?]))
                } else {
                    let next = self.eat("<-");
                    if !next {
                        self.expect("=")?;
                    }
                    let e = self.expr(0)?;
                    StatementKind::Assign(n.text, next, e, n.span)
                }
            };
            let end = self.span().end;
            self.expect(";")?;
            body.push(Statement {
                kind,
                span: Span { start, end },
            });
        }
        Ok(body)
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.expr_depth += 1;
        if self.expr_depth > 64 {
            return Err(Error::new(self.span(), "expression recursion exceeds 64"));
        }
        let mut t = self.take();
        let mut left = if t.text == "-" && separated(self.peek()).is_ok_and(|n| n == "2147483648") {
            self.take();
            Expr {
                span: t.span,
                kind: ExprKind::Literal(Value::I32(i32::MIN)),
            }
        } else if t.text == "-" || t.text == "!" {
            Expr {
                span: t.span,
                kind: ExprKind::Unary(t.text, Box::new(self.expr(11)?)),
            }
        } else if t.text == "(" {
            let e = self.expr(0)?;
            self.expect(")")?;
            e
        } else if t.text == "[" {
            if self.peek() == "]" {
                return Err(Error::new(
                    self.span(),
                    "a per-voice list needs one value per voice",
                ));
            }
            let mut items = Vec::new();
            loop {
                items.push(self.expr(0)?);
                if self.eat("]") {
                    break;
                }
                self.expect(",")?;
            }
            Expr {
                span: t.span,
                kind: ExprKind::List(items),
            }
        } else if t.text == "true" || t.text == "false" {
            Expr {
                span: t.span,
                kind: ExprKind::Literal(Value::Bool(t.text == "true")),
            }
        } else if t.text.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            let value = if let Some(bits) = radix_literal(&t.text) {
                Value::I32(bits.map_err(|message| Error::new(t.span, message))? as i32)
            } else {
                let plain = separated(&t.text).map_err(|message| Error::new(t.span, message))?;
                if plain.contains(['.', 'e', 'E']) {
                    let v = plain
                        .parse::<f32>()
                        .map_err(|_| Error::new(t.span, "invalid f32 literal"))?;
                    if !v.is_finite() {
                        return Err(Error::new(t.span, "literal must be finite"));
                    }
                    if v == 0.0
                        && plain
                            .bytes()
                            .take_while(|b| *b != b'e' && *b != b'E')
                            .any(|b| (b'1'..=b'9').contains(&b))
                    {
                        return Err(Error::new(t.span, "nonzero literal rounds to zero in f32"));
                    }
                    Value::F32(v)
                } else {
                    Value::I32(
                        plain
                            .parse()
                            .map_err(|_| Error::new(t.span, "i32 literal out of range"))?,
                    )
                }
            };
            Expr {
                span: t.span,
                kind: ExprKind::Literal(value),
            }
        } else if t
            .text
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        {
            if self.peek() == "." {
                let dot = self.take();
                let tail = if self.peek() == "." {
                    self.name()?
                } else {
                    self.name().map_err(|_| {
                        Error::new(dot.span, "expected a declaration name after the dot")
                    })?
                };
                t.text.push('.');
                t.text.push_str(&tail.text);
                t.span.end = tail.span.end;
                if self.peek() == "." {
                    return Err(Error::new(
                        self.span(),
                        "qualified names have exactly one alias and declaration",
                    ));
                }
            }
            if self.eat("(") {
                let (args, names) = self.arguments()?;
                Expr {
                    span: t.span,
                    kind: ExprKind::Call(t.text, args, names),
                }
            } else if !t.text.contains('.') && self.eat("[") {
                let index = self.expr(0)?;
                self.expect("]")?;
                let call = if self.eat("(") {
                    Some(self.arguments()?)
                } else {
                    None
                };
                Expr {
                    span: t.span,
                    kind: ExprKind::Element(t.text, Box::new(index), call),
                }
            } else {
                Expr {
                    span: t.span,
                    kind: ExprKind::Name(t.text),
                }
            }
        } else {
            return Err(Error::new(t.span, "expected expression"));
        };
        let mut level = 0;
        let mut chain = 0;
        loop {
            let p = match self.peek() {
                "||" => 1,
                "&&" => 2,
                "==" | "!=" => 3,
                "<" | "<=" | ">" | ">=" => 4,
                "|" => 5,
                "^" => 6,
                "&" => 7,
                "<<" | ">>" | ">>>" => 8,
                "+" | "-" => 9,
                "*" | "/" => 10,
                _ => 0,
            };
            if p == 0 || p < min {
                break;
            }
            if p != level {
                level = p;
                chain = 0;
            }
            chain += 1;
            if chain > 64 {
                return Err(Error::new(
                    self.span(),
                    "expression chain exceeds 64 operators at one precedence level; use named values",
                ));
            }
            let op = self.take();
            let right = self.expr(p + 1)?;
            left = Expr {
                span: op.span,
                kind: ExprKind::Binary(op.text, Box::new(left), Box::new(right)),
            };
        }
        self.expr_depth -= 1;
        Ok(left)
    }
}

pub fn parse(source: &str) -> Result<Ast> {
    let module = parse_module(source)?;
    if let Some(import) = module.imports.first() {
        return Err(Error::new(
            import.span,
            "imports require an explicit source provider; use load_module",
        ));
    }
    Ok(module.ast)
}

pub fn parse_builtins(source: &str) -> Result<Ast> {
    Ok(parse_with(source, true)?.ast)
}

pub fn parse_module(source: &str) -> Result<ModuleSyntax> {
    parse_with(source, false)
}

fn parse_with(source: &str, builtins: bool) -> Result<ModuleSyntax> {
    let tokens = lex(source)?;
    let token_count = tokens.len() - 1;
    let mut p = Parser {
        tokens,
        pos: 0,
        expr_depth: 0,
        builtins,
        processor_types: Vec::new(),
    };
    let mut ast = Ast::default();
    let mut imports = Vec::new();
    let mut declarations = Vec::new();
    while p.peek() != "<eof>" {
        if p.peek() == "import" {
            let head = p.take();
            if !declarations.is_empty() {
                return Err(Error::new(
                    head.span,
                    "imports must precede global declarations",
                ));
            }
            let path = p.take();
            let value = path
                .text
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .ok_or_else(|| Error::new(path.span, "import needs a quoted relative .aud path"))?;
            p.expect("as")?;
            let alias = p.declared()?;
            let end = p.span().end;
            p.expect(";")?;
            imports.push(Import {
                path: value.into(),
                alias: alias.text,
                span: Span {
                    start: head.span.start,
                    end,
                },
                path_span: path.span,
                alias_span: alias.span,
            });
            if imports.len() > 64 {
                return Err(Error::new(head.span, "module exceeds 64 imports"));
            }
            continue;
        }
        let export_span = if p.peek() == "export" {
            Some(p.take().span)
        } else {
            None
        };
        let head = p.take();
        let name_span = p.span();
        let name = p.peek().to_string();
        let kind = head.text.clone();
        match head.text.as_str() {
            "const" => ast.constants.push(p.field("const".into())?),
            "table" => {
                if ast.tables.len() >= crate::table_resource::MAX_TABLES {
                    return Err(Error::new(head.span, "table resource count exceeds 256"));
                }
                ast.tables.push(p.table()?);
            }
            "fn" => {
                let n = p.declared()?;
                p.expect("(")?;
                let mut args = Vec::new();
                if !p.eat(")") {
                    loop {
                        let arg = p.declared()?;
                        p.expect(":")?;
                        args.push((arg.text, p.ty()?, arg.span));
                        if p.eat(")") {
                            break;
                        }
                        p.expect(",")?;
                    }
                }
                p.expect("->")?;
                let ty = p.ty()?;
                let body = p.body()?;
                ast.functions.push(Function {
                    name: n.text,
                    args,
                    ty,
                    body,
                    span: n.span,
                });
            }
            "processor" => {
                let n = p.declared()?;
                let args = if p.eat("(") { p.processor_arguments(n.span)? } else { Vec::new() };
                p.expect("{")?;
                let mut given = Vec::new();
                let mut fields = Vec::new();
                let mut children = Vec::new();
                let mut arrays = Vec::new();
                let mut groups = Vec::new();
                let mut rest = None;
                while p.peek() != "process" {
                    let k = p.take();
                    if k.text == "voices" {
                        let name = p.declared()?;
                        p.expect(":")?;
                        let processor = p.qualified()?;
                        p.processor_types
                            .push((processor.text.clone(), processor.span));
                        given.extend(p.given(&name.text, processor.span)?);
                        p.expect("[")?;
                        let count = p.count("voice count", crate::ir::MAX_VOICES, "")?;
                        p.expect("]")?;
                        p.expect(";")?;
                        groups.push((name.text, processor.text, count, name.span));
                    } else if k.text == "rest" {
                        p.expect("when")?;
                        let condition = p.expr(0)?;
                        p.expect(";")?;
                        if rest.is_some() {
                            return Err(Error::new(
                                k.span,
                                "a processor has at most one rest clause",
                            ));
                        }
                        rest = Some(condition);
                    } else if k.text == "node" {
                        let name = p.declared()?;
                        p.expect(":")?;
                        let processor = p.qualified()?;
                        p.processor_types
                            .push((processor.text.clone(), processor.span));
                        given.extend(p.given(&name.text, processor.span)?);
                        if p.eat("[") {
                            let count = p.count("node array count", MAX_ARRAY, "")?;
                            p.expect("]")?;
                            p.expect(";")?;
                            arrays.push((name.text, processor.text, count, name.span));
                        } else {
                            p.expect(";")?;
                            children.push((name.text, processor.text, name.span));
                        }
                    } else if matches!(
                        k.text.as_str(),
                        "input" | "output" | "param" | "state" | "note"
                    ) {
                        fields.push(p.field(k.text)?);
                    } else if matches!(k.text.as_str(), "delay" | "scratch") {
                        fields.push(p.buffer(k.text)?);
                    } else if k.text == "sample_lane" {
                        let n = p.declared()?;
                        p.expect(";")?;
                        fields.push(Field {
                            kind: k.text, name: n.text, ty: Type::F32, init: None, span: n.span,
                            capacity: None, attributes: Attributes::default(),
                        });
                    } else {
                        return Err(Error::new(
                            k.span,
                            "expected input, output, param, state, note, delay, node, voices, rest or process",
                        ));
                    }
                }
                p.expect("process")?;
                let body = p.body()?;
                p.expect("}")?;
                ast.processors.push(Processor {
                    name: n.text,
                    args,
                    given,
                    fields,
                    children,
                    arrays,
                    groups,
                    rest,
                    body,
                    span: n.span,
                });
            }
            _ => {
                return Err(Error::new(
                    head.span,
                    if head.text == "import" {
                        "an import cannot be exported; write import \"file.aud\" as Alias; before the declarations"
                    } else {
                        "expected const, table, fn or processor"
                    },
                ))
            }
        }
        declarations.push(Declaration {
            name,
            kind,
            name_span,
            span: Span {
                start: head.span.start,
                end: p.tokens[p.pos - 1].span.end,
            },
            export_span,
        });
    }
    Ok(ModuleSyntax {
        ast,
        imports,
        declarations,
        processor_types: p.processor_types,
        token_count,
    })
}
