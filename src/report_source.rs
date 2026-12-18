use crate::{diagnostics::quoted, ProgramFile};
use musicalqlang::{source_modules::ModuleCompilation, table_resource::sha256, Span};

/// Raw coordinates from the source snapshot that produced a report's Plan.
pub(crate) enum ReportSource<'a> {
    Standalone { text: &'a str, digest: String },
    Rooted(&'a ModuleCompilation),
}

impl<'a> ReportSource<'a> {
    pub(crate) fn new(input: &'a ProgramFile, text: &'a str) -> Self {
        match input {
            ProgramFile::Standalone(_) => Self::Standalone { text, digest: sha256(text.as_bytes()) },
            ProgramFile::Rooted(module) => Self::Rooted(module),
        }
    }

    pub(crate) fn origin(&self) -> String {
        match self {
            Self::Standalone { digest, .. } =>
                format!(r#"{{"kind":"standalone","raw_sha256":{}}}"#, quoted(digest)),
            Self::Rooted(module) => {
                let report = &module.dependencies;
                format!(r#"{{"kind":"rooted","root_module_id":{},"raw_graph_sha256":{}}}"#,
                        quoted(&report.root_id), quoted(&report.raw_graph_sha256))
            }
        }
    }

    pub(crate) fn location(&self, span: Span) -> Option<String> {
        if span.start >= span.end {
            return None;
        }
        let (module_id, digest, raw) = match self {
            Self::Standalone { text, digest } => {
                text.get(span.start..span.end)?;
                ("null".to_owned(), digest, span)
            }
            Self::Rooted(module) => {
                let mapped = module.source_map.locate(span)?;
                let unit = module.dependencies.units.iter().find(|unit| unit.id == mapped.module_id)?;
                (quoted(&mapped.module_id), &unit.raw_sha256, mapped.raw_span)
            }
        };
        Some(format!(r#"{{"module_id":{module_id},"raw_sha256":{},"start":{},"end":{}}}"#,
                     quoted(digest), raw.start, raw.end))
    }
}
