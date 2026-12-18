pub mod accounting;
pub mod agent_check;
pub mod agent_format;
mod agent_interface;
pub mod backend;
pub mod bench;
mod control_skip;
pub mod frontend;
pub mod host;
pub mod ir;
pub mod rate_profile;
pub mod source_map;
pub mod source_modules;
pub mod syntax;
pub mod table_resource;
pub mod sample_bank;
pub mod sample_scratch;

use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub struct Error {
    pub span: Span,
    pub message: String,
}

impl Error {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
        }
    }

    pub fn diagnostic(&self, path: &str, source: &str) -> String {
        let pos = self.span.start.min(source.len());
        let prefix = &source[..pos];
        let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
        let before = prefix.rsplit('\n').next().unwrap_or("");
        let column = before.chars().count() + 1;
        let text = source.lines().nth(line - 1).unwrap_or("");
        let width = text.chars().take(column + 99).count();
        let skip = (column - 1)
            .saturating_sub(100)
            .min(width.saturating_sub(200));
        let shown: String = text.chars().skip(skip).take(200).collect();
        let caret: String = before
            .chars()
            .skip(skip)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        format!(
            "{path}:{line}:{column}: error: {}\n{shown}\n{caret}^",
            self.message
        )
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.span.start)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub const COMPILE_STACK_BYTES: usize = 16 << 20;

pub fn compile(source: &str, entry: Option<&str>) -> Result<ir::Program> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("musicalqlang-compile".into())
            .stack_size(COMPILE_STACK_BYTES)
            .spawn_scoped(scope, || {
                let ast = syntax::parse(source)?;
                frontend::lower(&ast, entry)
            })
            .map_err(|e| {
                Error::new(
                    Span::default(),
                    format!("could not start the compiler thread: {e}"),
                )
            })?;
        worker
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}
