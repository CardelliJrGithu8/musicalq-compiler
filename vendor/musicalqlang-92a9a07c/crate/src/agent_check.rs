use crate::{
    ir::Program,
    source_map::{SourceLocation, SourceMap},
    source_modules::{load_module, DefinitionBinding, DefinitionInspection, FilesystemProvider, ModuleBundle, ProvidedSource, ProviderError, ProviderErrorKind, RenameInspection, SourceError, SourceProvider, MAX_DEPTH},
    table_resource::sha256,
    Span,
};
use std::{cell::RefCell, ffi::OsString, fs::File, io::Read, path::{Path, PathBuf}, sync::Arc};

const SOURCE_LIMIT: usize = 1_000_000;
const ARGUMENT_LIMIT: usize = 16_384;
const STRING_LIMIT: usize = 4096;
const OUTPUT_LIMIT: usize = 512 * 1024;
pub const DEFINITION_SCHEMA: &str = "musicalqlang.definition/1";
pub const REFERENCES_SCHEMA: &str = "musicalqlang.references/1";
pub const RENAME_PREVIEW_SCHEMA: &str = "musicalqlang.rename-preview/1";

pub struct CheckOutput {
    pub json: String,
    pub exit_code: i32,
}

#[derive(Default)]
struct Request {
    source: Option<String>,
    processor: Option<String>,
    source_root: Option<String>,
    interface_version: u8,
}

struct Options {
    source: PathBuf,
    optimize: bool,
}

struct Identity {
    module_id: Option<String>,
    path: String,
    byte_length: usize,
    sha256: String,
}

struct Location {
    source: Identity,
    raw: Span,
    normalized: Option<Span>,
}

struct Context {
    location: Option<Location>,
    alias: String,
    target: Option<String>,
}

struct Diagnostic {
    category: &'static str,
    message: String,
    location: Option<Location>,
    chain: Vec<Context>,
}

struct Summary {
    processor: String,
    operations: usize,
    state_bytes: usize,
}

#[derive(Default)]
struct Report {
    request: Request,
    root: Option<String>,
    source: Option<Identity>,
    result: Option<Summary>,
    diagnostic: Option<Diagnostic>,
    interface_mode: bool,
    public_interface: Option<String>,
    interface_truncated: bool,
    dependencies: Option<crate::source_modules::DependencyReport>,
}

struct RecordingProvider<'a> {
    inner: &'a FilesystemProvider,
    failure: RefCell<Option<ProviderErrorKind>>,
}

impl SourceProvider for RecordingProvider<'_> {
    fn read(&self, request: &str, limit: usize) -> Result<ProvidedSource, ProviderError> {
        self.inner.read(request, limit).inspect_err(|error| {
            *self.failure.borrow_mut() = Some(error.kind.clone());
        })
    }
}

fn provider_category(kind: &ProviderErrorKind) -> &'static str {
    match kind {
        ProviderErrorKind::Missing | ProviderErrorKind::Io => "io",
        _ => "source",
    }
}

fn load_recorded(provider: &FilesystemProvider, request: &str) -> Result<ModuleBundle, (&'static str, SourceError)> {
    let recording = RecordingProvider { inner: provider, failure: RefCell::new(None) };
    load_module(&recording, request).map_err(|error| {
        let category = recording.failure.borrow().as_ref().map(provider_category).unwrap_or("source");
        (category, error)
    })
}

fn identity(module: Option<&str>, path: &str, raw: &[u8]) -> Identity {
    Identity {
        module_id: module.map(str::to_owned),
        path: path.into(),
        byte_length: raw.len(),
        sha256: sha256(raw),
    }
}

fn mapped(map: &SourceMap, location: &SourceLocation) -> Option<Location> {
    let raw = map.raw_at(location)?;
    Some(Location {
        source: identity(Some(&location.module_id), &location.module_id, raw),
        raw: location.raw_span,
        normalized: location.normalized_span,
    })
}

fn read_bounded_source(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut raw = Vec::new();
    File::open(path)?.take(SOURCE_LIMIT as u64 + 1).read_to_end(&mut raw)?;
    Ok(raw)
}

fn invalid_encoding_location(path: &str, raw: &[u8], error: std::str::Utf8Error) -> Option<Location> {
    let start = error.valid_up_to();
    let span = Span { start, end: (start + error.error_len().unwrap_or(1)).min(raw.len()) };
    raw_location(path, raw, span, false)
}

impl Report {
    fn error(&mut self, category: &'static str, message: impl Into<String>, location: Option<Location>) {
        self.result = None;
        self.public_interface = None;
        self.diagnostic = Some(Diagnostic { category, message: message.into(), location, chain: Vec::new() });
    }

    fn module_error(&mut self, category: &'static str, error: &SourceError, root_id: &str) {
        self.source = error.source_map.raw_source(root_id).map(|raw| identity(Some(root_id), root_id, raw));
        let location = error.primary.as_ref().and_then(|where_| mapped(&error.source_map, where_));
        self.error(category, error.message.clone(), location);
        let chain = error.import_chain.iter().map(|import| {
            let location = SourceLocation {
                module_id: import.module_id.clone(),
                normalized_span: Some(import.normalized_span),
                raw_span: import.raw_span,
            };
            Context { location: mapped(&error.source_map, &location), alias: import.alias.clone(), target: import.target_id.clone() }
        }).collect();
        self.diagnostic.as_mut().unwrap().chain = chain;
    }

    fn finish_program(&mut self, mut program: Program, optimize: bool, map: Option<&SourceMap>, raw: Option<&[u8]>) {
        if optimize {
            if let Err(error) = program.eliminate_dead() {
                let location = if let Some(map) = map {
                    map.locate(error.span).and_then(|where_| mapped(map, &where_))
                } else {
                    raw.and_then(|bytes| raw_location(self.request.source.as_deref().unwrap_or(""), bytes, error.span, true))
                };
                self.error("source", error.message, location);
                return;
            }
        }
        if self.interface_mode {
            let (json, truncated) = match self.request.interface_version {
                1 => crate::agent_interface::describe(&program, self.dependencies.as_ref()),
                version => crate::agent_interface::describe_version(&program, self.dependencies.as_ref(), version),
            };
            self.public_interface = Some(json);
            self.interface_truncated = truncated;
        }
        self.result = Some(Summary { processor: program.name.clone(), operations: program.nodes.len(), state_bytes: program.state_bytes() });
    }

    fn run(&mut self, options: Options) {
        let metadata = match std::fs::metadata(&options.source) {
            Ok(metadata) => metadata,
            Err(error) => {
                self.error("io", error.to_string(), None);
                return;
            }
        };
        if metadata.len() > SOURCE_LIMIT as u64 {
            self.error("source", "source exceeds 1 MB bound (not read)", None);
            return;
        }
        if options.source.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("aud")) {
            self.module(options);
        } else {
            self.single(options);
        }
    }

    fn module(&mut self, options: Options) {
        let root = self.request.source_root.as_deref().map(Path::new).unwrap_or_else(|| {
            options.source.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."))
        });
        let provider = match FilesystemProvider::new(root) {
            Ok(provider) => provider,
            Err(error) => {
                self.error(provider_category(&error.kind), error.message, None);
                return;
            }
        };
        let Some(root) = provider.canonical_root().to_str() else {
            self.error("io", "canonical source root is not valid Unicode", None);
            return;
        };
        self.root = Some(root.into());
        let request = match provider.entry_request(&options.source) {
            Ok(request) => request,
            Err(error) => {
                self.error(provider_category(&error.kind), error.message, None);
                return;
            }
        };
        let bundle = match load_recorded(&provider, &request) {
            Ok(bundle) => bundle,
            Err((category, error)) => {
                self.module_error(category, &error, &request);
                return;
            }
        };
        let compilation = match bundle.compile(self.request.processor.as_deref()) {
            Ok(compilation) => compilation,
            Err(error) => {
                self.module_error("source", &error, &request);
                return;
            }
        };
        let id = &compilation.dependencies.root_id;
        self.source = compilation.source_map.raw_source(id).map(|raw| identity(Some(id), id, raw));
        if self.interface_mode {
            self.dependencies = Some(compilation.dependencies);
        }
        self.finish_program(compilation.program, options.optimize, Some(&compilation.source_map), None);
    }

    fn single(&mut self, options: Options) {
        if self.request.source_root.is_some() {
            self.error("usage", "--source-root requires a .aud entry", None);
            return;
        }
        let raw = match read_bounded_source(&options.source) {
            Ok(raw) => raw,
            Err(error) => {
                self.error("io", error.to_string(), None);
                return;
            }
        };
        if raw.len() > SOURCE_LIMIT {
            self.error("source", "source exceeds bounded read limit", None);
            return;
        }
        let path = self.request.source.clone().unwrap_or_default();
        self.source = Some(identity(None, &path, &raw));
        let source = match std::str::from_utf8(&raw) {
            Ok(source) => source,
            Err(error) => {
                self.error("source", "invalid UTF-8 source", invalid_encoding_location(&path, &raw, error));
                return;
            }
        };
        match crate::compile(source, self.request.processor.as_deref()) {
            Ok(program) => self.finish_program(program, options.optimize, None, Some(&raw)),
            Err(error) => self.error("source", error.message, raw_location(&path, &raw, error.span, true)),
        }
    }
}

fn raw_location(path: &str, raw: &[u8], span: Span, utf8: bool) -> Option<Location> {
    if span.start > span.end || span.end > raw.len() {
        return None;
    }
    if utf8 {
        let source = std::str::from_utf8(raw).ok()?;
        if !source.is_char_boundary(span.start) || !source.is_char_boundary(span.end) {
            return None;
        }
    }
    Some(Location { source: identity(None, path, raw), raw: span, normalized: None })
}

pub fn requested(args: &[OsString]) -> bool {
    args.windows(2).any(|pair| pair[0] == "--format" && pair[1] == "json")
}

fn parse(args: &[OsString], request: &mut Request, command: &str) -> Result<Options, String> {
    if args.len() > 128 {
        return Err("argument count exceeds 128".into());
    }
    let strings = args.iter().map(|value| value.to_str().ok_or("arguments must be valid Unicode")).collect::<Result<Vec<_>, _>>()?;
    if strings.iter().map(|value| value.len()).sum::<usize>() > ARGUMENT_LIMIT {
        return Err("arguments exceed 16 KiB".into());
    }
    request.source = strings.get(1).map(|value| (*value).into());
    if strings.first() != Some(&command) {
        return Err(format!("--format json is supported only by {command}"));
    }
    let source = strings.get(1).ok_or("expected command and source path")?;
    let mut optimize = true;
    let mut format = false;
    let mut version_seen = false;
    let mut index = 2;
    while index < strings.len() {
        let flag = strings[index];
        if flag == "--no-audio-opt" {
            optimize = false;
            index += 1;
            continue;
        }
        if !["--processor", "--source-root", "--disable-pass", "--format"].contains(&flag)
            && !(command == "interface" && flag == "--interface-version")
        {
            return Err(format!("unsupported flag '{flag}' for {command}"));
        }
        let value = strings.get(index + 1).ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--processor" if request.processor.is_none() => request.processor = Some((*value).into()),
            "--source-root" if request.source_root.is_none() => request.source_root = Some((*value).into()),
            "--processor" | "--source-root" => return Err(format!("{flag} may appear only once")),
            "--disable-pass" if *value == "dce" => optimize = false,
            "--disable-pass" => return Err(format!("unknown pass '{value}'")),
            "--format" if *value != "json" => return Err("format must be json".into()),
            "--format" if format => return Err("--format may appear only once".into()),
            "--format" => format = true,
            "--interface-version" if version_seen => return Err("--interface-version may appear only once".into()),
            "--interface-version" if !["1", "2", "3"].contains(value) => return Err("interface version must be 1, 2 or 3".into()),
            "--interface-version" => version_seen = true,
            _ => unreachable!(),
        }
        index += 2;
    }
    if !format {
        return Err("--format json is required".into());
    }
    let source = PathBuf::from(*source);
    if request.source_root.is_some() && !source.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("aud")) {
        return Err("--source-root requires a .aud entry".into());
    }
    Ok(Options { source, optimize })
}

pub(crate) fn object(fields: Vec<(&str, String)>) -> String {
    format!("{{{}}}", fields.into_iter().map(|(key, value)| format!("\"{key}\":{value}")).collect::<Vec<_>>().join(","))
}

fn span(span: Span) -> String {
    object(vec![("start", span.start.to_string()), ("end", span.end.to_string())])
}

#[derive(Default)]
pub(crate) struct Writer {
    pub(crate) truncated: bool,
}

impl Writer {
    pub(crate) fn string(&mut self, value: &str) -> String {
        let mut out = String::from("\"");
        for (index, character) in value.chars().enumerate() {
            if index == STRING_LIMIT {
                self.truncated = true;
                break;
            }
            match character {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\u{0}'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", character as u32)),
                _ => out.push(character),
            }
        }
        out.push('"');
        out
    }

    fn optional(&mut self, value: Option<&str>) -> String {
        value.map(|text| self.string(text)).unwrap_or_else(|| "null".into())
    }

    pub(crate) fn exact_optional(&mut self, value: Option<&str>) -> String {
        if value.is_some_and(|text| text.chars().count() > STRING_LIMIT) {
            self.truncated = true;
            return "null".into();
        }
        self.optional(value)
    }

    fn identity(&mut self, source: &Identity) -> String {
        if source.path.chars().count() > STRING_LIMIT || source.module_id.as_deref().is_some_and(|id| id.chars().count() > STRING_LIMIT) {
            self.truncated = true;
            return "null".into();
        }
        object(vec![
            ("module_id", self.optional(source.module_id.as_deref())),
            ("path", self.string(&source.path)),
            ("byte_length", source.byte_length.to_string()),
            ("sha256", self.string(&source.sha256)),
        ])
    }

    fn location(&mut self, location: Option<&Location>) -> String {
        let Some(location) = location else { return "null".into() };
        let source = self.identity(&location.source);
        if source == "null" {
            return "null".into();
        }
        object(vec![
            ("source", source),
            ("raw_bytes", span(location.raw)),
            ("normalized_bytes", location.normalized.map(span).unwrap_or_else(|| "null".into())),
        ])
    }
}

impl Report {
    fn render(&self) -> String {
        let schema = if self.interface_mode {
            match self.request.interface_version {
                2 => "musicalqlang.interface/2",
                3 => "musicalqlang.interface/3",
                _ => "musicalqlang.interface/1",
            }
        } else {
            "musicalqlang.check/1"
        };
        self.render_envelope(schema, None)
    }

    fn render_envelope(&self, schema: &str, execution: Option<(&str, &str)>) -> String {
        let mut writer = Writer { truncated: self.interface_truncated };
        let request = object(vec![
            ("source", writer.optional(self.request.source.as_deref())),
            ("processor", writer.optional(self.request.processor.as_deref())),
            ("source_root", writer.optional(self.request.source_root.as_deref())),
        ]);
        let source_root = writer.exact_optional(self.root.as_deref());
        let source = self.source.as_ref().map(|source| writer.identity(source)).unwrap_or_else(|| "null".into());
        let result = self.result.as_ref().map(|result| {
            let mut fields = vec![
                ("processor", if self.interface_mode { writer.exact_optional(Some(&result.processor)) } else { writer.string(&result.processor) }),
                ("operations", result.operations.to_string()),
                ("state_bytes", result.state_bytes.to_string()),
            ];
            if self.interface_mode {
                fields.push(("public_interface", self.public_interface.clone().unwrap_or_else(|| "null".into())));
            }
            object(fields)
        }).unwrap_or_else(|| "null".into());
        let diagnostics = self.diagnostic.as_ref().map(|diagnostic| {
            if diagnostic.chain.len() > MAX_DEPTH {
                writer.truncated = true;
            }
            let contexts = diagnostic.chain.iter().take(MAX_DEPTH).map(|context| object(vec![
                ("location", writer.location(context.location.as_ref())),
                ("alias", writer.string(&context.alias)),
                ("target", writer.optional(context.target.as_deref())),
            ])).collect::<Vec<_>>().join(",");
            format!("[{}]", object(vec![
                ("severity", "\"error\"".into()),
                ("category", writer.string(diagnostic.category)),
                ("code", "null".into()),
                ("message", writer.string(&diagnostic.message)),
                ("location", writer.location(diagnostic.location.as_ref())),
                ("import_chain", format!("[{contexts}]")),
            ]))
        }).unwrap_or_else(|| "[]".into());
        let status = if self.diagnostic.is_some() { "error" } else { "ok" };
        let mut fields = vec![("schema", format!("\"{schema}\""))];
        if let Some((command, phase)) = execution {
            fields.push(("command", writer.string(command)));
            fields.push(("phase", writer.string(phase)));
        }
        fields.extend([
            ("status", format!("\"{status}\"")),
            ("request", request),
            ("source_root", source_root),
            ("source", source),
            ("result", result),
            ("diagnostics", diagnostics),
            ("truncated", writer.truncated.to_string()),
        ]);
        let json = object(fields);
        if json.len() < OUTPUT_LIMIT {
            json
        } else {
            let diagnostics = if status == "error" {
                "[{\"severity\":\"error\",\"category\":\"internal\",\"code\":null,\"message\":\"diagnostic representation exceeds output bound\",\"location\":null,\"import_chain\":[]}]"
            } else {
                "[]"
            };
            let context = execution.map(|(command, phase)| {
                format!(",\"command\":{},\"phase\":{}", writer.string(command), writer.string(phase))
            }).unwrap_or_default();
            format!("{{\"schema\":\"{schema}\"{context},\"status\":\"{status}\",\"request\":null,\"source_root\":null,\"source\":null,\"result\":null,\"diagnostics\":{diagnostics},\"truncated\":true}}")
        }
    }
}

enum ExecutionSource {
    Module(Arc<SourceMap>),
    Raw(Vec<u8>),
}

pub struct ExecutionDiagnostics {
    report: Report,
    command: String,
    phase: &'static str,
    source: Option<ExecutionSource>,
}

impl ExecutionDiagnostics {
    pub fn new(command: &str, source: Option<&str>) -> Self {
        Self {
            report: Report { request: Request { source: source.map(str::to_owned), ..Request::default() }, ..Report::default() },
            command: command.to_owned(),
            phase: "arguments",
            source: None,
        }
    }

    pub fn select(&mut self, processor: Option<&str>, source_root: Option<&Path>) {
        self.report.request.processor = processor.map(str::to_owned);
        self.report.request.source_root = source_root.and_then(Path::to_str).map(str::to_owned);
    }

    pub fn phase(&mut self, phase: &'static str) {
        self.phase = phase;
    }

    pub fn error(&mut self, category: &'static str, message: &str) {
        self.report.error(category, message, None);
    }

    pub fn provider_error(&mut self, error: &ProviderError) {
        self.error(provider_category(&error.kind), &error.message);
    }

    pub fn module_root(&mut self, provider: &FilesystemProvider) {
        self.report.root = provider.canonical_root().to_str().map(str::to_owned);
    }

    pub fn load_module(&mut self, provider: &FilesystemProvider, request: &str) -> Result<ModuleBundle, String> {
        load_recorded(provider, request).map_err(|(category, error)| {
            self.report.module_error(category, &error, request);
            error.message
        })
    }

    pub fn module_error(&mut self, error: &SourceError, request: &str) {
        self.report.module_error("source", error, request);
    }

    pub fn module_source(&mut self, root_id: &str, map: Arc<SourceMap>) {
        self.report.source = map.raw_source(root_id).map(|raw| identity(Some(root_id), root_id, raw));
        self.source = Some(ExecutionSource::Module(map));
    }

    pub fn read_source(&mut self, path: &Path) -> Result<String, String> {
        let raw = read_bounded_source(path).map_err(|error| {
            let message = format!("{}: {error}", path.display());
            self.error("io", &message);
            message
        })?;
        if raw.len() > SOURCE_LIMIT {
            let message = "source exceeds bounded read limit";
            self.error("source", message);
            return Err(message.into());
        }
        let path = path.to_str().unwrap_or("");
        self.report.source = Some(identity(None, path, &raw));
        let text = String::from_utf8(raw).map_err(|error| {
            let location = invalid_encoding_location(path, error.as_bytes(), error.utf8_error());
            let message = "invalid UTF-8 source";
            self.report.error("source", message, location);
            message.to_owned()
        })?;
        self.source = Some(ExecutionSource::Raw(text.as_bytes().to_vec()));
        Ok(text)
    }

    pub fn source_error(&mut self, error: &crate::Error) {
        let location = match &self.source {
            Some(ExecutionSource::Module(map)) => map.locate(error.span).and_then(|location| mapped(map, &location)),
            Some(ExecutionSource::Raw(raw)) => {
                raw_location(self.report.request.source.as_deref().unwrap_or(""), raw, error.span, true)
            }
            None => None,
        };
        self.report.error("source", error.message.clone(), location);
    }

    pub fn finish(mut self, message: &str) -> String {
        if self.report.diagnostic.is_none() {
            let category = match self.phase {
                "arguments" => "usage",
                "source" => "source",
                _ => "execution",
            };
            self.error(category, message);
        }
        let mut document = self.report.render_envelope("musicalqlang.execution-diagnostics/1", Some((&self.command, self.phase)));
        document.push('\n');
        document
    }
}

pub fn check(args: &[OsString]) -> CheckOutput {
    run_report(args, false)
}

pub fn interface(args: &[OsString]) -> CheckOutput {
    run_report(args, true)
}

pub fn definition(args: &[OsString]) -> CheckOutput {
    let mut writer = Writer::default();
    let (status, source_root, root_id, inputs, binding, diagnostics) = match inspect_definition(args) {
        Ok((root, report)) => {
            let inputs = navigation_inputs(&mut writer, report.inputs);
            let binding = report.binding.as_ref().map(|binding| navigation_binding(&mut writer, binding));
            let status = if binding.is_some() { "ok" } else { "not_found" };
            (status, writer.string(&root), writer.string(&report.root_id), inputs, binding.unwrap_or_else(|| "null".into()), "[]".into())
        }
        Err(diagnostic) => {
            let diagnostics = object(vec![("category", writer.string(diagnostic.category)), ("message", writer.string(&diagnostic.message)), ("location", writer.location(diagnostic.location.as_ref()))]);
            ("error", "null".into(), "null".into(), "[]".into(), "null".into(), format!("[{diagnostics}]"))
        }
    };
    let json = format!("{{\"schema\":\"{DEFINITION_SCHEMA}\",\"status\":\"{status}\",\"source_root\":{source_root},\"root_module_id\":{root_id},\"inputs\":{inputs},\"definition\":{binding},\"diagnostics\":{diagnostics},\"truncated\":false}}\n");
    if writer.truncated || json.len() > OUTPUT_LIMIT {
        return CheckOutput {
            json: format!("{{\"schema\":\"{DEFINITION_SCHEMA}\",\"status\":\"error\",\"source_root\":null,\"root_module_id\":null,\"inputs\":[],\"definition\":null,\"diagnostics\":[{{\"category\":\"output\",\"message\":\"definition report exceeds its output bound\",\"location\":null}}],\"truncated\":true}}\n"),
            exit_code: 1,
        };
    }
    CheckOutput { json, exit_code: i32::from(status == "error") }
}

fn navigation_inputs(writer: &mut Writer, inputs: Vec<(String, usize, String)>) -> String {
    let items = inputs.into_iter().map(|(id, length, digest)| {
        object(vec![("module_id", writer.string(&id)), ("byte_length", length.to_string()), ("sha256", writer.string(&digest))])
    }).collect::<Vec<_>>();
    format!("[{}]", items.join(","))
}

fn navigation_location(writer: &mut Writer, location: &SourceLocation) -> String {
    object(vec![("module_id", writer.string(&location.module_id)), ("raw_bytes", span(location.raw_span))])
}

fn navigation_binding(writer: &mut Writer, binding: &DefinitionBinding) -> String {
    let origin = navigation_location(writer, &binding.origin);
    let target = navigation_location(writer, &binding.target);
    object(vec![("kind", writer.string(&binding.kind)), ("name", writer.string(&binding.name)), ("origin", origin), ("target", target)])
}

pub fn references(args: &[OsString]) -> CheckOutput {
    let mut writer = Writer::default();
    let error = |writer: &mut Writer, diagnostic: Diagnostic, truncated| {
        let diagnostic = object(vec![("category", writer.string(diagnostic.category)), ("message", writer.string(&diagnostic.message)),
                                     ("location", writer.location(diagnostic.location.as_ref()))]);
        let truncated = truncated || writer.truncated;
        CheckOutput {
            json: format!("{{\"schema\":\"{REFERENCES_SCHEMA}\",\"status\":\"error\",\"source_root\":null,\"root_module_id\":null,\"request_module_id\":null,\"inputs\":[],\"definition\":null,\"references\":[],\"diagnostics\":[{diagnostic}],\"truncated\":{truncated}}}\n"),
            exit_code: 1,
        }
    };
    let request = match navigation_request(args, Navigation::References) {
        Ok(request) => request,
        Err(diagnostic) => return error(&mut writer, diagnostic, false),
    };
    let report = match request.bundle.inspect_references(&request.module, request.offset) {
        Ok(report) => report,
        Err(source) => return error(&mut writer, navigation_error("source", source), false),
    };
    let definition = report.definition;
    let status = if definition.binding.is_some() { "ok" } else { "not_found" };
    let sources = navigation_inputs(&mut writer, definition.inputs);
    let binding = definition.binding.as_ref().map_or_else(|| "null".into(), |binding| navigation_binding(&mut writer, binding));
    let mut locations = String::new();
    for location in report.references {
        if !locations.is_empty() {
            locations.push(',');
        }
        locations.push_str(&navigation_location(&mut writer, &location));
        if locations.len() > OUTPUT_LIMIT {
            writer.truncated = true;
            break;
        }
    }
    let json = format!("{{\"schema\":\"{REFERENCES_SCHEMA}\",\"status\":\"{status}\",\"source_root\":{},\"root_module_id\":{},\"request_module_id\":{},\"inputs\":{sources},\"definition\":{binding},\"references\":[{locations}],\"diagnostics\":[],\"truncated\":false}}\n",
        writer.string(&request.root), writer.string(&definition.root_id), writer.string(&report.request_id));
    if writer.truncated || json.len() > OUTPUT_LIMIT {
        return error(&mut Writer::default(), Diagnostic {
            category: "output", message: "reference report exceeds its output bound".into(), location: None, chain: Vec::new()
        }, true);
    }
    CheckOutput { json, exit_code: 0 }
}

pub fn rename_preview(args: &[OsString]) -> CheckOutput {
    let mut writer = Writer::default();
    let error = |writer: &mut Writer, diagnostic: Diagnostic, truncated| {
        let diagnostic = object(vec![("category", writer.string(diagnostic.category)), ("message", writer.string(&diagnostic.message)),
                                     ("location", writer.location(diagnostic.location.as_ref()))]);
        let truncated = truncated || writer.truncated;
        CheckOutput {
            json: format!("{{\"schema\":\"{RENAME_PREVIEW_SCHEMA}\",\"status\":\"error\",\"source_root\":null,\"root_module_id\":null,\"request_module_id\":null,\"inputs\":[],\"definition\":null,\"new_name\":null,\"edits\":[],\"diagnostics\":[{diagnostic}],\"truncated\":{truncated}}}\n"),
            exit_code: 1,
        }
    };
    let request = match navigation_request(args, Navigation::Rename) {
        Ok(request) => request,
        Err(diagnostic) => return error(&mut writer, diagnostic, false),
    };
    let new_name = request.new_name.as_deref().unwrap();
    let RenameInspection { definition, edits } = match request.bundle.inspect_rename(&request.module, request.offset, new_name) {
        Ok(report) => report,
        Err(source) => return error(&mut writer, navigation_error("rename", source), false),
    };
    if let Err(source) = request.bundle.verify_rename_snapshot(&request.provider, &request.entry) {
        return error(&mut writer, navigation_error("stale", source), false);
    }
    let status = if definition.binding.is_some() { "ok" } else { "not_found" };
    let sources = navigation_inputs(&mut writer, definition.inputs);
    let binding = definition.binding.as_ref().map_or_else(|| "null".into(), |binding| navigation_binding(&mut writer, binding));
    let replacement = writer.string(new_name);
    let mut items = String::new();
    if let Some(binding) = &definition.binding {
        let expected = writer.string(&binding.name);
        for (module, bounds) in edits {
            let module = writer.string(&module);
            if !items.is_empty() {
                items.push(',');
            }
            items.push_str(&format!("{{\"module_id\":{module},\"raw_bytes\":{},\"expected\":{expected},\"replacement\":{replacement}}}", span(bounds)));
            if items.len() > OUTPUT_LIMIT {
                writer.truncated = true;
                break;
            }
        }
    }
    let json = format!("{{\"schema\":\"{RENAME_PREVIEW_SCHEMA}\",\"status\":\"{status}\",\"source_root\":{},\"root_module_id\":{},\"request_module_id\":{},\"inputs\":{sources},\"definition\":{binding},\"new_name\":{replacement},\"edits\":[{items}],\"diagnostics\":[],\"truncated\":false}}\n",
        writer.string(&request.root), writer.string(&definition.root_id), writer.string(&request.module));
    if writer.truncated || json.len() > OUTPUT_LIMIT {
        return error(&mut Writer::default(), Diagnostic {
            category: "output", message: "rename preview exceeds its output bound".into(), location: None, chain: Vec::new(),
        }, true);
    }
    CheckOutput { json, exit_code: 0 }
}

fn inspect_definition(args: &[OsString]) -> Result<(String, DefinitionInspection), Diagnostic> {
    let request = navigation_request(args, Navigation::Definition)?;
    let report = request.bundle.inspect_definition(request.offset)
        .map_err(|error| navigation_error("source", error))?;
    Ok((request.root, report))
}

struct NavigationRequest {
    root: String,
    module: String,
    entry: String,
    provider: FilesystemProvider,
    bundle: ModuleBundle,
    offset: usize,
    new_name: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Navigation { Definition, References, Rename }

fn navigation_error(category: &'static str, error: SourceError) -> Diagnostic {
    Diagnostic {
        category,
        location: error.primary.as_ref().and_then(|location| mapped(&error.source_map, location)),
        message: error.message,
        chain: Vec::new(),
    }
}

fn navigation_request(args: &[OsString], navigation: Navigation) -> Result<NavigationRequest, Diagnostic> {
    let simple = |category, message| Diagnostic { category, message, location: None, chain: Vec::new() };
    let usage = || simple("usage", match navigation {
        Navigation::Definition => "usage: audioc definition FILE.aud --source-root DIR --offset RAW_BYTE --format json",
        Navigation::References => "usage: audioc references FILE.aud --source-root DIR --offset RAW_BYTE --format json [--entry ENTRY.aud]",
        Navigation::Rename => "usage: audioc rename-preview FILE.aud --source-root DIR --offset RAW_BYTE --new-name NAME --format json [--entry ENTRY.aud]",
    }.into());
    let required = if navigation == Navigation::Rename { 10 } else { 8 };
    let allows_entry = navigation != Navigation::Definition;
    if !(args.len() == required || allows_entry && args.len() == required + 2) {
        return Err(usage());
    }
    let strings = args.iter().map(|value| value.to_str().ok_or_else(usage)).collect::<Result<Vec<_>, _>>()?;
    let source = Path::new(strings[1]);
    if strings.iter().map(|arg| arg.len()).sum::<usize>() > ARGUMENT_LIMIT
        || !source.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("aud")) {
        return Err(usage());
    }
    let (mut root, mut offset, mut json, mut entry, mut new_name) = (None, None, false, None, None);
    for pair in strings[2..].chunks_exact(2) {
        let [flag, value] = [pair[0], pair[1]];
        match flag {
            "--source-root" if root.is_none() && !value.is_empty() => root = Some(Path::new(value)),
            "--offset" if offset.is_none() && value.bytes().all(|byte| byte.is_ascii_digit()) => {
                offset = Some(value.parse::<usize>().map_err(|_| usage())?);
            }
            "--format" if !json && value == "json" => json = true,
            "--new-name" if navigation == Navigation::Rename && new_name.is_none() => new_name = Some(value.into()),
            "--entry" if allows_entry && entry.is_none() && Path::new(value).extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("aud")) => entry = Some(Path::new(value)),
            _ => return Err(usage()),
        }
    }
    let (Some(root), Some(offset), true) = (root, offset, json) else { return Err(usage()) };
    if navigation == Navigation::Rename && new_name.is_none() {
        return Err(usage());
    }
    let provider = FilesystemProvider::new(root).map_err(|error| simple(provider_category(&error.kind), error.message))?;
    let root = provider.canonical_root().to_str().ok_or_else(|| simple("io", "canonical source root is not valid Unicode".into()))?;
    let module = provider.entry_request(source).map_err(|error| simple(provider_category(&error.kind), error.message))?;
    let entry = match entry {
        Some(path) => provider.entry_request(path).map_err(|error| simple(provider_category(&error.kind), error.message))?,
        None => module.clone(),
    };
    let bundle = load_recorded(&provider, &entry).map_err(|(category, error)| navigation_error(category, error))?;
    Ok(NavigationRequest { root: root.into(), module, entry, provider, bundle, offset, new_name })
}

fn run_report(args: &[OsString], interface_mode: bool) -> CheckOutput {
    let mut report = Report { interface_mode, ..Report::default() };
    if interface_mode {
        report.request.interface_version = selected_interface_version(args);
    }
    match parse(args, &mut report.request, if interface_mode { "interface" } else { "check" }) {
        Ok(options) => report.run(options),
        Err(error) => report.error("usage", error, None),
    }
    let exit_code = i32::from(report.diagnostic.is_some());
    let mut json = report.render();
    json.push('\n');
    CheckOutput { json, exit_code }
}

fn selected_interface_version(args: &[OsString]) -> u8 {
    if args.len() > 128 || args.iter().map(|value| value.len()).sum::<usize>() > ARGUMENT_LIMIT {
        return 1;
    }
    let mut found = Vec::new();
    let mut index = 2;
    while index < args.len() {
        if args[index] == "--no-audio-opt" {
            index += 1;
            continue;
        }
        if args[index] == "--interface-version" {
            found.push(args.get(index + 1));
        }
        index += 2;
    }
    match &found[..] {
        [Some(value)] if *value == "2" => 2,
        [Some(value)] if *value == "3" => 3,
        _ => 1,
    }
}

#[cfg(test)]
#[path = "../tools/json.rs"]
mod test_json;

#[cfg(test)]
mod tests {
    use super::{test_json::Json, *};

    #[test]
    fn overlong_identities_are_omitted_instead_of_becoming_path_prefixes() {
        let long = "a".repeat(STRING_LIMIT + 1);
        let mut report = Report { root: Some(long.clone()), source: Some(identity(None, &long, b"x")), ..Report::default() };
        report.error("source", "bad source", Some(Location { source: identity(Some(&long), &long, b"x"), raw: Span { start: 0, end: 1 }, normalized: None }));
        let value = Json::parse(&report.render()).unwrap();
        assert_eq!(value.get("source_root"), Some(&Json::Null));
        assert_eq!(value.get("source"), Some(&Json::Null));
        assert_eq!(value.get("truncated"), Some(&Json::Bool(true)));
        assert_eq!(value.get("diagnostics").unwrap().array()[0].get("location"), Some(&Json::Null));
        report.root = Some("a".repeat(STRING_LIMIT));
        let value = Json::parse(&report.render()).unwrap();
        assert_eq!(value.get("source_root").unwrap().text().unwrap().len(), STRING_LIMIT);
    }

    #[test]
    fn serialization_fallback_preserves_error_status_and_total_wire_bound() {
        let long = "\u{1}".repeat(STRING_LIMIT);
        let mut report = Report::default();
        report.error("source", "bad source", None);
        report.diagnostic.as_mut().unwrap().chain = (0..MAX_DEPTH + 1).map(|_| Context {
            location: Some(Location { source: identity(Some(&long), &long, b"x"), raw: Span { start: 0, end: 1 }, normalized: None }),
            alias: long.clone(),
            target: Some(long.clone()),
        }).collect();
        let json = report.render();
        assert!(json.len() + 1 <= OUTPUT_LIMIT);
        let value = Json::parse(&json).unwrap();
        assert_eq!(value.get("schema").unwrap().text(), Some("musicalqlang.check/1"));
        assert_eq!(value.get("status").unwrap().text(), Some("error"));
        assert_eq!(value.get("truncated"), Some(&Json::Bool(true)));
        assert_eq!(value.get("request"), Some(&Json::Null));
        assert_eq!(value.get("diagnostics").unwrap().array()[0].get("category").unwrap().text(), Some("internal"));
    }
}
