use musicalqlang::{ir::{Op, Program}, source_map::SourceMap, Error, Span};
use std::{fmt::{self, Write}, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Related {
    pub message: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: &'static str,
    pub phase: &'static str,
    pub source_path: String,
    pub message: String,
    pub primary: Option<Span>,
    pub related: Vec<Related>,
}

impl Diagnostic {
    pub(crate) fn frontend(error: Error, source_path: &str) -> Self {
        Self {
            code: "MQC-F0001",
            severity: "error",
            phase: "frontend",
            source_path: source_path.into(),
            message: error.message,
            primary: Some(error.span),
            related: Vec::new(),
        }
    }

    pub(crate) fn remap_module_locations(&mut self, map: &SourceMap, root_id: &str, root: &Path) {
        let Some(primary) = self.primary.and_then(|span| map.locate(span)) else {
            self.primary = None;
            self.related.clear();
            return;
        };
        self.primary = Some(primary.raw_span);
        if primary.module_id != root_id {
            self.source_path = root.join(&primary.module_id).to_string_lossy().into_owned();
        }
        self.related.retain_mut(|related| {
            let Some(location) = map.locate(related.span) else {
                return false;
            };
            if location.module_id != primary.module_id {
                return false;
            }
            related.span = location.raw_span;
            true
        });
    }

    pub fn json(&self) -> String {
        let related = self.related.iter().map(|label| {
            format!("{{\"message\":{},\"span\":{}}}", quoted(&label.message), span_json(Some(label.span)))
        }).collect::<Vec<_>>().join(",");
        format!("{{\"code\":{},\"severity\":{},\"phase\":{},\"source_path\":{},\"message\":{},\"primary\":{},\"related\":[{}]}}",
            quoted(self.code), quoted(self.severity), quoted(self.phase), quoted(&self.source_path),
            quoted(&self.message), span_json(self.primary), related)
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for Diagnostic {}

pub fn check_json(diagnostic: Option<&Diagnostic>) -> String {
    let value = diagnostic.map(Diagnostic::json).unwrap_or_default();
    format!("{{\"schema\":\"musicalqcompiler.diagnostics\",\"version\":1,\"ok\":{},\"diagnostics\":[{}]}}",
        diagnostic.is_none(), value)
}

#[derive(Clone, Debug)]
pub(crate) struct LoweringError {
    code: &'static str,
    message: String,
    primary: Option<Span>,
    related: Vec<Related>,
}

impl LoweringError {
    pub(crate) fn unsupported_capability(name: &str, span: Option<Span>) -> Self {
        Self { code: "MQC-L0002", message: format!("unsupported compiler feature: {name}; no backend fallback"),
               primary: span, related: Vec::new() }
    }

    pub(crate) fn unsupported_delay(program: &Program) -> Self {
        let mut error = Self::from("unsupported compiler feature: delay lowering; no backend fallback");
        error.code = "MQC-L0001";
        if let Some((node, delay)) = program.nodes.iter().find_map(|node| match &node.op {
            Op::Tap(index, _) => program.delays.get(*index).map(|delay| (node, delay)),
            _ => None,
        }) {
            error.primary = Some(node.span);
            error.related.push(Related { message: format!("delay '{}' declared here", delay.name), span: delay.span });
        } else if let Some(write) = program.delay_writes.first() {
            error.primary = Some(write.span);
            if let Some(delay) = program.delays.get(write.slot) {
                error.related.push(Related { message: format!("delay '{}' declared here", delay.name), span: delay.span });
            }
        } else if let Some(delay) = program.delays.first() {
            error.primary = Some(delay.span);
        }
        error
    }

    pub(crate) fn unsupported_delay_at(program: &Program, index: usize, span: Span) -> Self {
        let mut error = Self::unsupported_delay(program);
        error.primary = Some(span);
        error.related.clear();
        if let Some(delay) = program.delays.get(index) {
            error.related.push(Related { message: format!("delay '{}' declared here", delay.name), span: delay.span });
        }
        error
    }

    pub(crate) fn set_message(&mut self, message: String) { self.message = message; }

    pub(crate) fn legacy(self) -> String { self.message }

    pub(crate) fn diagnostic(self, source_path: &str) -> Diagnostic {
        Diagnostic {
            code: self.code,
            severity: "error",
            phase: "lowering",
            source_path: source_path.into(),
            message: self.message,
            primary: self.primary,
            related: self.related,
        }
    }
}

impl From<String> for LoweringError {
    fn from(message: String) -> Self {
        Self { code: "MQC-L0000", message, primary: None, related: Vec::new() }
    }
}

impl From<&str> for LoweringError {
    fn from(message: &str) -> Self { Self::from(message.to_owned()) }
}

fn span_json(span: Option<Span>) -> String {
    match span {
        Some(span) => format!("{{\"start\":{},\"end\":{}}}", span.start, span.end),
        None => "null".into(),
    }
}

pub(crate) fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if character <= '\u{1f}' => write!(out, "\\u{:04x}", character as u32).unwrap(),
            character => out.push(character),
        }
    }
    out.push('"');
    out
}
