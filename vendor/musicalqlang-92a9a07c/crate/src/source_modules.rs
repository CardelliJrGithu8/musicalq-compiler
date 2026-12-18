use crate::{
    frontend,
    ir::Program,
    source_map::{ImportLocation, SourceLocation, SourceMap},
    syntax::{self, Ast, Expr, ExprKind, ModuleSyntax, Statement, StatementKind},
    table_resource::sha256,
    Span,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

mod definitions;
mod rename;

pub const MAX_SOURCE_BYTES: usize = 1 << 20;
pub const MAX_UNITS: usize = 64;
pub const MAX_IMPORTS: usize = 4096;
pub const MAX_DEPTH: usize = 32;

pub trait SourceProvider {
    fn read(
        &self,
        logical_request: &str,
        max_bytes: usize,
    ) -> Result<ProvidedSource, ProviderError>;
}

#[derive(Clone, Debug)]
pub struct ProvidedSource {
    pub canonical_id: String,
    pub display_path: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderErrorKind {
    Missing,
    OutsideRoot,
    InvalidPath,
    TooLarge,
    Io,
}

#[derive(Clone, Debug)]
pub struct ProviderError {
    pub kind: ProviderErrorKind,
    pub message: String,
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ProviderError {}

#[derive(Clone, Debug)]
pub struct FilesystemProvider {
    root: PathBuf,
}

fn provider_error(kind: ProviderErrorKind, message: impl Into<String>) -> ProviderError {
    ProviderError {
        kind,
        message: message.into(),
    }
}

fn normalize_path(importer: &str, request: &str) -> Result<String, ProviderError> {
    let bad = || {
        provider_error(
            ProviderErrorKind::InvalidPath,
            format!("invalid relative .aud source path '{request}'"),
        )
    };
    if request.is_empty()
        || request.len() > 240
        || !request.is_ascii()
        || request
            .bytes()
            .any(|b| b < 0x20 || b == 0x7f || b"\\:*?\"<>|".contains(&b))
        || !request.to_ascii_lowercase().ends_with(".aud")
    {
        return Err(bad());
    }
    let mut parts: Vec<&str> = importer
        .rsplit_once('/')
        .map(|(dir, _)| dir.split('/').collect())
        .unwrap_or_default();
    for part in request.split('/') {
        if part.is_empty() {
            return Err(bad());
        }
        match part {
            "." => continue,
            ".." => {
                if parts.pop().is_none() {
                    return Err(provider_error(
                        ProviderErrorKind::OutsideRoot,
                        "source path escapes the logical root",
                    ));
                }
            }
            _ => {
                if part.ends_with([' ', '.']) {
                    return Err(bad());
                }
                let stem = part.split('.').next().unwrap().to_ascii_uppercase();
                if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                    || stem
                        .strip_prefix("COM")
                        .or_else(|| stem.strip_prefix("LPT"))
                        .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
                {
                    return Err(bad());
                }
                parts.push(part);
            }
        }
    }
    let result = parts.join("/").to_ascii_lowercase();
    if result.is_empty() || result.len() > 240 {
        return Err(bad());
    }
    Ok(result)
}

impl FilesystemProvider {
    pub(crate) fn canonical_root(&self) -> &Path {
        &self.root
    }

    pub fn new(root: &Path) -> Result<Self, ProviderError> {
        let root = root.canonicalize().map_err(|e| {
            provider_error(ProviderErrorKind::Io, format!("{}: {e}", root.display()))
        })?;
        if !root.is_dir() {
            return Err(provider_error(
                ProviderErrorKind::InvalidPath,
                "source root must be a directory",
            ));
        }
        Ok(Self { root })
    }

    pub fn entry_request(&self, path: &Path) -> Result<String, ProviderError> {
        let path = path.canonicalize().map_err(|e| {
            provider_error(ProviderErrorKind::Io, format!("{}: {e}", path.display()))
        })?;
        let relative = path.strip_prefix(&self.root).map_err(|_| {
            provider_error(
                ProviderErrorKind::OutsideRoot,
                "entry source is outside the explicit source root",
            )
        })?;
        normalize_path("", &relative.to_string_lossy().replace('\\', "/"))
    }
}

impl SourceProvider for FilesystemProvider {
    fn read(
        &self,
        logical_request: &str,
        max_bytes: usize,
    ) -> Result<ProvidedSource, ProviderError> {
        let request = normalize_path("", logical_request)?;
        let path = self.root.join(&request).canonicalize().map_err(|e| {
            provider_error(
                if e.kind() == std::io::ErrorKind::NotFound {
                    ProviderErrorKind::Missing
                } else {
                    ProviderErrorKind::Io
                },
                format!("{request}: {e}"),
            )
        })?;
        let relative = path.strip_prefix(&self.root).map_err(|_| {
            provider_error(
                ProviderErrorKind::OutsideRoot,
                "canonical source path escapes the source root",
            )
        })?;
        let relative = relative
            .to_str()
            .ok_or_else(|| {
                provider_error(
                    ProviderErrorKind::InvalidPath,
                    "canonical source path must be ASCII",
                )
            })?
            .replace('\\', "/");
        let canonical_id = normalize_path("", &relative)?;
        let file = File::open(&path)
            .map_err(|e| provider_error(ProviderErrorKind::Io, format!("{request}: {e}")))?;
        let limit = max_bytes.checked_add(1).ok_or_else(|| {
            provider_error(ProviderErrorKind::TooLarge, "source read bound overflow")
        })?;
        let mut bytes = Vec::new();
        file.take(limit as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| provider_error(ProviderErrorKind::Io, format!("{request}: {e}")))?;
        if bytes.len() > max_bytes {
            return Err(provider_error(
                ProviderErrorKind::TooLarge,
                "source exceeds bounded read limit",
            ));
        }
        let display_path = path
            .to_string_lossy()
            .strip_prefix("\\\\?\\")
            .unwrap_or(&path.to_string_lossy())
            .to_string();
        Ok(ProvidedSource {
            canonical_id,
            display_path,
            bytes,
        })
    }
}

#[derive(Clone, Debug)]
pub struct SourceError {
    pub message: String,
    pub source_map: Arc<SourceMap>,
    pub primary: Option<SourceLocation>,
    pub import_chain: Vec<ImportLocation>,
}

impl SourceError {
    pub fn diagnostic(&self) -> String {
        let mut text = self
            .primary
            .as_ref()
            .map(|p| self.source_map.render(p, &self.message))
            .unwrap_or_else(|| format!("error: {}", self.message));
        for import in &self.import_chain {
            let location = SourceLocation {
                module_id: import.module_id.clone(),
                normalized_span: Some(import.normalized_span),
                raw_span: import.raw_span,
            };
            text.push_str("\n");
            text.push_str(&self.source_map.render(
                &location,
                &format!(
                    "import {} -> {}",
                    import.alias,
                    import.target_id.as_deref().unwrap_or("unresolved")
                ),
            ));
        }
        text
    }
}
impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.diagnostic())
    }
}
impl std::error::Error for SourceError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyImport {
    pub alias: String,
    pub target_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyUnit {
    pub id: String,
    pub compile_ordinal: u32,
    pub raw_bytes: usize,
    pub normalized_bytes: usize,
    pub raw_sha256: String,
    pub normalized_sha256: String,
    pub imports: Vec<DependencyImport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyReport {
    pub version: String,
    pub root_id: String,
    pub entry_module_id: String,
    pub entry_local_processor_name: String,
    pub units: Vec<DependencyUnit>,
    pub normalized_graph_sha256: String,
    pub raw_graph_sha256: String,
}

impl DependencyReport {
    pub fn canonical_bytes(&self, raw: bool) -> Result<Vec<u8>, String> {
        fn number(bytes: &mut Vec<u8>, n: usize) -> Result<(), String> {
            bytes.extend_from_slice(
                &u32::try_from(n)
                    .map_err(|_| "provenance count overflow")?
                    .to_le_bytes(),
            );
            Ok(())
        }
        fn string(bytes: &mut Vec<u8>, text: &str) -> Result<(), String> {
            number(bytes, text.len())?;
            bytes.extend_from_slice(text.as_bytes());
            Ok(())
        }
        let mut bytes = if raw {
            b"musicalq-source-graph-raw-v1\0".to_vec()
        } else {
            b"musicalq-source-graph-v1\0".to_vec()
        };
        number(&mut bytes, 1)?;
        string(&mut bytes, &self.root_id)?;
        string(&mut bytes, &self.entry_module_id)?;
        string(&mut bytes, &self.entry_local_processor_name)?;
        number(&mut bytes, self.units.len())?;
        for unit in &self.units {
            string(&mut bytes, &unit.id)?;
            number(&mut bytes, unit.compile_ordinal as usize)?;
            let hash = if raw {
                &unit.raw_sha256
            } else {
                &unit.normalized_sha256
            };
            if hash.len() != 64
                || !hash
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("invalid lowercase SHA-256".into());
            }
            for offset in (0..64).step_by(2) {
                bytes.push(
                    u8::from_str_radix(&hash[offset..offset + 2], 16)
                        .map_err(|_| "invalid SHA-256")?,
                );
            }
            number(&mut bytes, unit.imports.len())?;
            for import in &unit.imports {
                string(&mut bytes, &import.alias)?;
                string(&mut bytes, &import.target_id)?;
            }
        }
        Ok(bytes)
    }
}

#[derive(Clone, Debug)]
struct Unit {
    raw: Vec<u8>,
    normalized: String,
    syntax: ModuleSyntax,
    edges: Vec<DependencyImport>,
}

#[derive(Clone, Debug)]
struct ModuleGraph {
    root: String,
    units: BTreeMap<String, Unit>,
    order: Vec<String>,
    source_map: Arc<SourceMap>,
}

#[derive(Clone, Debug)]
struct RetainedModuleGraph {
    graph: Arc<ModuleGraph>,
    entry: (String, String),
    selection: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ModuleBundle {
    graph: Arc<ModuleGraph>,
}

#[derive(Clone, Debug)]
pub struct ModuleCompilation {
    pub program: Program,
    pub dependencies: DependencyReport,
    pub source_map: Arc<SourceMap>,
    graph_snapshot: Arc<RetainedModuleGraph>,
}

pub(crate) struct DefinitionInspection {
    pub(crate) root_id: String,
    pub(crate) inputs: Vec<(String, usize, String)>,
    pub(crate) binding: Option<DefinitionBinding>,
}

pub(crate) struct DefinitionBinding {
    pub(crate) origin: SourceLocation,
    pub(crate) target: SourceLocation,
    pub(crate) name: String,
    pub(crate) kind: String,
}

pub(crate) struct ReferenceInspection {
    pub(crate) definition: DefinitionInspection,
    pub(crate) request_id: String,
    pub(crate) references: Vec<SourceLocation>,
}

pub(crate) use rename::RenameInspection;

type ResolutionEdits = BTreeMap<String, Vec<(Span, String)>>;

struct Loader<'a, P: SourceProvider + ?Sized> {
    provider: &'a P,
    requests: BTreeMap<String, String>,
    units: BTreeMap<String, Unit>,
    active: BTreeSet<String>,
    order: Vec<String>,
    map: SourceMap,
    chain: Vec<ImportLocation>,
    raw_bytes: usize,
    tokens: usize,
    edges: usize,
}

impl<P: SourceProvider + ?Sized> Loader<'_, P> {
    fn fail(&self, message: impl Into<String>, primary: Option<SourceLocation>) -> SourceError {
        SourceError {
            message: message.into(),
            source_map: Arc::new(self.map.clone()),
            primary,
            import_chain: self.chain.clone(),
        }
    }
    fn visit(&mut self, request: &str) -> Result<String, SourceError> {
        if let Some(id) = self.requests.get(request) {
            if let Some(last) = self.chain.last_mut() {
                last.target_id = Some(id.clone());
            }
            if self.active.contains(id) {
                return Err(self.fail(
                    format!("source import cycle closes at {id}"),
                    self.chain
                        .last()
                        .and_then(|p| self.map.local(&p.module_id, p.normalized_span)),
                ));
            }
            return Ok(id.clone());
        }
        if self.requests.len() >= MAX_IMPORTS + 1 {
            return Err(self.fail("source provider call budget exceeded", None));
        }
        let provided = self.provider.read(request, MAX_SOURCE_BYTES).map_err(|e| {
            self.fail(
                e.message,
                self.chain
                    .last()
                    .and_then(|p| self.map.local(&p.module_id, p.normalized_span)),
            )
        })?;
        if provided.bytes.len() > MAX_SOURCE_BYTES {
            return Err(self.fail("provider returned oversized source", None));
        }
        let id =
            normalize_path("", &provided.canonical_id).map_err(|e| self.fail(e.message, None))?;
        if id != provided.canonical_id {
            return Err(self.fail(
                "provider ID must be canonical lowercase root-relative .aud path",
                None,
            ));
        }
        if let Some(last) = self.chain.last_mut() {
            last.target_id = Some(id.clone());
        }
        self.requests.insert(request.into(), id.clone());
        if let Some(unit) = self.units.get(&id) {
            if unit.raw != provided.bytes {
                return Err(self.fail(
                    format!("inconsistent raw provider snapshots for {id}"),
                    None,
                ));
            }
            if self.active.contains(&id) {
                return Err(self.fail(
                    format!("source import cycle closes at {id}"),
                    self.chain
                        .last()
                        .and_then(|p| self.map.local(&p.module_id, p.normalized_span)),
                ));
            }
            return Ok(id);
        }
        if self.units.len() >= MAX_UNITS {
            return Err(self.fail("source graph exceeds 64 unique units", None));
        }
        self.raw_bytes += provided.bytes.len();
        if self.raw_bytes > MAX_SOURCE_BYTES {
            return Err(self.fail("source graph exceeds 1 MiB aggregate raw bytes", None));
        }
        self.map
            .insert_raw(&id, &provided.display_path, &provided.bytes);
        let normalized = self.map.normalize(&id).map_err(|(raw_span, message)| {
            self.fail(
                message,
                Some(SourceLocation {
                    module_id: id.clone(),
                    normalized_span: None,
                    raw_span,
                }),
            )
        })?;
        let parsed = syntax::parse_module(&normalized)
            .map_err(|e| self.fail(e.message, self.map.local(&id, e.span)))?;
        self.tokens += parsed.token_count;
        self.edges += parsed.imports.len();
        if self.tokens > 50_000 {
            return Err(self.fail("source graph token bound exceeded", None));
        }
        if self.edges > MAX_IMPORTS {
            return Err(self.fail("source graph exceeds 4096 imports", None));
        }
        let imports = parsed.imports.clone();
        self.units.insert(
            id.clone(),
            Unit {
                raw: provided.bytes,
                normalized,
                syntax: parsed,
                edges: Vec::new(),
            },
        );
        self.active.insert(id.clone());
        let mut edges = Vec::new();
        for import in imports {
            let location = self.map.local(&id, import.span).unwrap();
            self.chain.push(ImportLocation {
                module_id: id.clone(),
                normalized_span: import.span,
                raw_span: location.raw_span,
                alias: import.alias.clone(),
                target_id: None,
            });
            let next = normalize_path(&id, &import.path)
                .map_err(|e| self.fail(e.message, self.map.local(&id, import.path_span)))?;
            let target_id = self.visit(&next)?;
            edges.push(DependencyImport {
                alias: import.alias,
                target_id,
            });
            self.chain.pop();
        }
        self.units.get_mut(&id).unwrap().edges = edges;
        self.active.remove(&id);
        self.order.push(id.clone());
        Ok(id)
    }
}

pub fn load_module<P: SourceProvider + ?Sized>(
    provider: &P,
    root: &str,
) -> Result<ModuleBundle, SourceError> {
    let mut loader = Loader {
        provider,
        requests: BTreeMap::new(),
        units: BTreeMap::new(),
        active: BTreeSet::new(),
        order: Vec::new(),
        map: SourceMap::default(),
        chain: Vec::new(),
        raw_bytes: 0,
        tokens: 0,
        edges: 0,
    };
    let request = normalize_path("", root).map_err(|e| loader.fail(e.message, None))?;
    let root = loader.visit(&request)?;
    let mut depths: BTreeMap<String, usize> = BTreeMap::new();
    for id in &loader.order {
        let depth = 1 + loader.units[id]
            .edges
            .iter()
            .map(|e| depths[&e.target_id])
            .max()
            .unwrap_or(0);
        if depth > MAX_DEPTH {
            return Err(loader.fail(
                format!("source graph depth {depth} exceeds 32 units at {id}"),
                None,
            ));
        }
        depths.insert(id.clone(), depth);
    }
    loader
        .map
        .assign_ranges(&loader.order)
        .map_err(|e| loader.fail(e, None))?;
    let graph = Arc::new(ModuleGraph {
        root,
        units: loader.units,
        order: loader.order,
        source_map: Arc::new(loader.map),
    });
    graph.check_names()?;
    Ok(ModuleBundle { graph })
}

fn body_bindings(body: &[Statement], names: &mut BTreeMap<String, Span>) {
    for statement in body {
        match &statement.kind {
            StatementKind::Let(name, _, _, span) | StatementKind::Var(name, _, _, span) => {
                names.insert(name.clone(), *span);
            }
            StatementKind::Bind(binders, _) => {
                for binder in binders {
                    if let Some(name) = &binder.name {
                        names.insert(name.clone(), binder.span);
                    }
                }
            }
            StatementKind::When(_, body) => body_bindings(body, names),
            StatementKind::For(index, span, _, _, body) => {
                names.insert(index.clone(), *span);
                body_bindings(body, names);
            }
            _ => {}
        }
    }
}

fn bindings(unit: &Unit) -> BTreeMap<String, Span> {
    let ast = &unit.syntax.ast;
    let mut names = BTreeMap::new();
    for d in &unit.syntax.declarations {
        names.insert(d.name.clone(), d.name_span);
    }
    for function in &ast.functions {
        for (name, _, span) in &function.args {
            names.insert(name.clone(), *span);
        }
        body_bindings(&function.body, &mut names);
    }
    for processor in &ast.processors {
        for field in processor.args.iter().chain(&processor.fields) {
            names.insert(field.name.clone(), field.span);
        }
        for (name, _, span) in &processor.children {
            names.insert(name.clone(), *span);
        }
        for (name, _, _, span) in processor.arrays.iter().chain(&processor.groups) {
            names.insert(name.clone(), *span);
        }
        body_bindings(&processor.body, &mut names);
    }
    names
}

impl ModuleGraph {
    fn error(&self, message: impl Into<String>, location: Option<SourceLocation>) -> SourceError {
        SourceError {
            message: message.into(),
            source_map: self.source_map.clone(),
            primary: location,
            import_chain: Vec::new(),
        }
    }
    fn at(&self, id: &str, span: Span, message: impl Into<String>) -> SourceError {
        self.error(message, self.source_map.local(id, span))
    }

    fn has_imports(&self) -> bool {
        self.units.values().any(|unit| !unit.edges.is_empty())
    }

    fn check_names(&self) -> Result<(), SourceError> {
        if !self.has_imports() {
            return Ok(());
        }
        self.check_original_names()
    }

    fn check_original_names(&self) -> Result<(), SourceError> {
        let has_tables = self.units.values().any(|u| !u.syntax.ast.tables.is_empty());
        for id in &self.order {
            let unit = &self.units[id];
            let mut globals = BTreeSet::new();
            for declaration in &unit.syntax.declarations {
                if !globals.insert(&declaration.name) {
                    return Err(self.at(
                        id,
                        declaration.name_span,
                        format!("duplicate original global name '{}'", declaration.name),
                    ));
                }
                if has_tables && declaration.name == "table_read" {
                    return Err(self.at(
                        id,
                        declaration.name_span,
                        "table_read is intrinsic when any reachable module has tables",
                    ));
                }
            }
            let originals = bindings(unit);
            let mut aliases = BTreeSet::new();
            for import in &unit.syntax.imports {
                if !aliases.insert(&import.alias)
                    || originals.contains_key(&import.alias)
                    || syntax::reserved_binding(&import.alias)
                {
                    return Err(self.at(
                        id,
                        import.alias_span,
                        format!("duplicate or conflicting import alias '{}'", import.alias),
                    ));
                }
            }
            let constants: BTreeSet<&str> = unit
                .syntax
                .ast
                .constants
                .iter()
                .map(|f| f.name.as_str())
                .collect();
            let functions: BTreeSet<&str> = unit
                .syntax
                .ast
                .functions
                .iter()
                .map(|f| f.name.as_str())
                .collect();
            for function in &unit.syntax.ast.functions {
                let mut local = BTreeMap::new();
                for (name, _, span) in &function.args {
                    local.insert(name.clone(), *span);
                }
                body_bindings(&function.body, &mut local);
                for (name, span) in local {
                    if constants.contains(name.as_str()) {
                        return Err(self.at(
                            id,
                            span,
                            format!("original constant '{name}' cannot be shadowed"),
                        ));
                    }
                }
            }
            for processor in &unit.syntax.ast.processors {
                if let Some(argument) = processor.args.iter().find(|a| globals.contains(&a.name)) {
                    return Err(self.at(
                        id,
                        argument.span,
                        format!("argument '{}' of '{}' has the name of something declared outside it", argument.name, processor.name),
                    ));
                }
                let mut local = BTreeMap::new();
                for field in processor.args.iter().chain(&processor.fields) {
                    local.insert(field.name.clone(), field.span);
                }
                for (name, _, span) in &processor.children {
                    if functions.contains(name.as_str()) {
                        return Err(self.at(
                            id,
                            *span,
                            format!("node '{name}' conflicts with an original function"),
                        ));
                    }
                    local.insert(name.clone(), *span);
                }
                for (name, _, _, span) in &processor.arrays {
                    if functions.contains(name.as_str()) {
                        return Err(self.at(
                            id,
                            *span,
                            format!("node '{name}' conflicts with an original function"),
                        ));
                    }
                    local.insert(name.clone(), *span);
                }
                for (name, _, _, span) in &processor.groups {
                    if functions.contains(name.as_str()) {
                        return Err(self.at(
                            id,
                            *span,
                            format!("voice group '{name}' conflicts with an original function"),
                        ));
                    }
                    local.insert(name.clone(), *span);
                }
                body_bindings(&processor.body, &mut local);
                for (name, span) in local {
                    if constants.contains(name.as_str()) {
                        return Err(self.at(
                            id,
                            span,
                            format!("original constant '{name}' cannot be shadowed"),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn lookup(
        &self,
        id: &str,
        name: &str,
        kind: &str,
        span: Span,
    ) -> Result<(String, String), SourceError> {
        let unit = &self.units[id];
        let (target, local, external) = if let Some((alias, local)) = name.split_once('.') {
            if local.contains('.') {
                return Err(self.at(id, span, "qualified name must have exactly one alias"));
            }
            let edge = unit
                .edges
                .iter()
                .find(|e| e.alias == alias)
                .ok_or_else(|| self.at(id, span, format!("unknown import alias '{alias}'")))?;
            (edge.target_id.as_str(), local, true)
        } else {
            (id, name, false)
        };
        let declaration = self.units[target]
            .syntax
            .declarations
            .iter()
            .find(|d| d.name == local)
            .ok_or_else(|| {
                self.at(
                    id,
                    span,
                    format!("unknown {kind} '{name}' in its source module"),
                )
            })?;
        if external && declaration.export_span.is_none() {
            return Err(self.at(id, span, format!("'{name}' is private")));
        }
        if declaration.kind != kind {
            return Err(self.at(
                id,
                span,
                format!("'{name}' is {}, expected {kind}", declaration.kind),
            ));
        }
        Ok((target.into(), local.into()))
    }

    fn entry(&self, entry: Option<&str>) -> Result<(String, String), SourceError> {
        let unit = &self.units[&self.root];
        match entry {
            Some(name) => self.lookup(&self.root, name, "processor", Span::default()),
            None => unit.syntax.ast.processors.last().map(|p| (self.root.clone(), p.name.clone())).ok_or_else(|| self.error(if unit.edges.is_empty() { "the source declares no processor; a program needs at least one" } else { "root module has no processor; explicitly select an exported imported processor" }, None)),
        }
    }

    fn report(&self, entry: &(String, String)) -> Result<DependencyReport, SourceError> {
        self.check_names()?;
        let mut raw_bytes = 0;
        let mut tokens = 0;
        let mut edges = 0;
        let mut depths = BTreeMap::new();
        for id in &self.order {
            let unit = &self.units[id];
            raw_bytes += unit.raw.len();
            tokens += unit.syntax.token_count;
            edges += unit.edges.len();
            let depth = 1 + unit
                .edges
                .iter()
                .map(|e| depths[&e.target_id])
                .max()
                .unwrap_or(0);
            if depth > MAX_DEPTH || unit.edges.len() > 64 {
                return Err(self.error("retained graph depth/import limits exceeded", None));
            }
            depths.insert(id.clone(), depth);
        }
        if self.units.len() > MAX_UNITS
            || raw_bytes > MAX_SOURCE_BYTES
            || tokens > 50_000
            || edges > MAX_IMPORTS
        {
            return Err(self.error("retained source graph budgets exceeded", None));
        }
        let mut units = Vec::new();
        for (id, unit) in &self.units {
            let mut map = SourceMap::default();
            map.insert_raw(id, id, &unit.raw);
            let recomputed = map.normalize(id).map_err(|(_, m)| self.error(m, None))?;
            if recomputed != unit.normalized {
                return Err(self.error("retained normalized snapshot mismatch", None));
            }
            units.push(DependencyUnit {
                id: id.clone(),
                compile_ordinal: self.order.iter().position(|x| x == id).unwrap() as u32,
                raw_bytes: unit.raw.len(),
                normalized_bytes: unit.normalized.len(),
                raw_sha256: sha256(&unit.raw),
                normalized_sha256: sha256(unit.normalized.as_bytes()),
                imports: unit.edges.clone(),
            });
        }
        let mut report = DependencyReport {
            version: "musicalq-source-graph 1".into(),
            root_id: self.root.clone(),
            entry_module_id: entry.0.clone(),
            entry_local_processor_name: entry.1.clone(),
            units,
            normalized_graph_sha256: String::new(),
            raw_graph_sha256: String::new(),
        };
        report.normalized_graph_sha256 = sha256(
            &report
                .canonical_bytes(false)
                .map_err(|m| self.error(m, None))?,
        );
        report.raw_graph_sha256 = sha256(
            &report
                .canonical_bytes(true)
                .map_err(|m| self.error(m, None))?,
        );
        Ok(report)
    }

    fn namespace(&self, entry: Option<&(String, String)>) -> BTreeMap<(String, String), String> {
        let imported = self.has_imports();
        let mut originals = BTreeSet::new();
        for unit in self.units.values() {
            originals.extend(bindings(unit).into_keys());
            originals.extend(unit.edges.iter().map(|e| e.alias.clone()));
            if let Ok(tokens) = syntax::formatting_tokens(&unit.normalized) {
                originals.extend(
                    tokens
                        .iter()
                        .map(|span| &unit.normalized[span.start..span.end])
                        .filter(|text| text.starts_with("__s001_n"))
                        .map(str::to_owned),
                );
            }
        }
        for name in [
            "select",
            "to_f32",
            "sample_rate",
            "tap",
            "every",
            "sin",
            "tan",
            "tanh",
            "exp",
            "sin2pi",
            "exp2",
            "table_read",
            "table_read_wrap",
            "table_lerp_wrap",
            "table_cycle",
        ] {
            originals.insert(name.into());
        }
        let nonce = (0..=originals.len())
            .find(|n| {
                !originals
                    .iter()
                    .any(|s| s.starts_with(&format!("__s001_n{n}_")))
            })
            .unwrap();
        let mut names = BTreeMap::new();
        for (ordinal, id) in self.order.iter().enumerate() {
            for (declaration, d) in self.units[id].syntax.declarations.iter().enumerate() {
                let key = (id.clone(), d.name.clone());
                let name = if !imported || Some(&key) == entry {
                    d.name.clone()
                } else {
                    format!("__s001_n{nonce}_u{ordinal}_d{declaration}")
                };
                names.insert(key, name);
            }
        }
        names
    }

    fn original_names(&self, entry: &(String, String), mut message: String) -> String {
        let mut names: Vec<(String, String)> = self
            .namespace(Some(entry))
            .into_iter()
            .filter(|((_, original), generated)| original != generated)
            .map(|((_, original), generated)| (generated, original))
            .collect();
        names.sort_by_key(|(generated, _)| std::cmp::Reverse(generated.len()));
        for (generated, original) in names {
            message = message.replace(&generated, &original);
        }
        message
    }

    fn inspect_definition(&self, offset: usize) -> Result<DefinitionInspection, SourceError> {
        self.inspect_definition_in(&self.root, offset, &mut None)
    }

    fn inspect_definition_in(
        &self,
        module: &str,
        offset: usize,
        edits: &mut Option<ResolutionEdits>,
    ) -> Result<DefinitionInspection, SourceError> {
        let unit = self.units.get(module)
            .ok_or_else(|| self.error("requesting file is not in the selected entry's import graph", None))?;
        let raw = std::str::from_utf8(&unit.raw).unwrap();
        if !raw.is_char_boundary(offset) {
            return Err(self.error(
                "offset is not a raw UTF-8 byte boundary in the requesting file",
                None,
            ));
        }
        let binding = self.definition_at(module, unit, offset, edits)?;
        Ok(DefinitionInspection {
            root_id: self.root.clone(),
            inputs: self.units.iter().map(|(id, unit)| {
                (id.clone(), unit.raw.len(), sha256(&unit.raw))
            }).collect(),
            binding,
        })
    }

    fn definition_at(
        &self,
        module: &str,
        unit: &Unit,
        offset: usize,
        edits: &mut Option<ResolutionEdits>,
    ) -> Result<Option<DefinitionBinding>, SourceError> {
        let at_cursor = |span| {
            self.source_map.local(module, span).filter(|location| {
                location.raw_span.start <= offset && offset < location.raw_span.end
            })
        };
        for (import, edge) in unit.syntax.imports.iter().zip(&unit.edges) {
            if let Some(origin) = at_cursor(import.path_span).or_else(|| at_cursor(import.alias_span)) {
                return Ok(Some(DefinitionBinding {
                    origin,
                    target: self.source_map.local(&edge.target_id, Span::default()).unwrap(),
                    name: edge.alias.clone(),
                    kind: "module".into(),
                }));
            }
        }
        if let Some((declaration, origin)) = unit.syntax.declarations.iter().find_map(|declaration| {
            at_cursor(declaration.name_span).map(|origin| (declaration, origin))
        }) {
            return Ok(Some(DefinitionBinding {
                target: origin.clone(),
                origin,
                name: declaration.name.clone(),
                kind: declaration.kind.clone(),
            }));
        }
        if let Some(offset) = self.source_map.normalized_offset(module, offset) {
            if let Some(binding) = definitions::lookup(self, module, offset) {
                return Ok(Some(binding));
            }
        }
        let edits = self.resolution_edits(edits)?;
        let mut candidates = edits[module].iter().filter_map(|(span, spelling)| {
            at_cursor(*span).map(|origin| (origin, spelling))
        });
        let Some((origin, spelling)) = candidates.next() else { return Ok(None) };
        if candidates.next().is_some() {
            return Err(self.error("ambiguous resolved definition at cursor", Some(origin)));
        }
        let names = self.namespace(None);
        let absent = || self.error("resolved declaration is absent", Some(origin.clone()));
        let ((module_id, symbol), _) = names.iter().find(|(_, name)| *name == spelling).ok_or_else(absent)?;
        let mut declarations = self.units[module_id].syntax.declarations.iter().filter(|item| &item.name == symbol);
        let declaration = declarations.next().ok_or_else(absent)?;
        if declarations.next().is_some() {
            return Err(self.error("resolved declaration has duplicate names", Some(origin)));
        }
        Ok(Some(DefinitionBinding {
            target: self.source_map.local(module_id, declaration.name_span).unwrap(),
            origin,
            name: symbol.clone(),
            kind: declaration.kind.clone(),
        }))
    }

    fn resolution_edits<'a>(&self, cache: &'a mut Option<ResolutionEdits>) -> Result<&'a ResolutionEdits, SourceError> {
        if cache.is_none() {
            *cache = Some(self.resolved(None)?.1);
        }
        Ok(cache.as_ref().unwrap())
    }

    fn inspect_references(&self, module: &str, offset: usize) -> Result<ReferenceInspection, SourceError> {
        let mut edits = None;
        let mut definition = self.inspect_definition_in(module, offset, &mut edits)?;
        if definition.binding.as_ref().is_some_and(|binding| binding.kind == "module") {
            definition.binding = None;
        }
        let mut references = Vec::new();
        if let Some(binding) = &definition.binding {
            let target = &binding.target;
            let declaration = self.units[&target.module_id].syntax.declarations.iter()
                .find(|item| Some(item.name_span) == target.normalized_span);
            if let Some(declaration) = declaration {
                let edits = self.resolution_edits(&mut edits)?;
                let names = self.namespace(None);
                let key = (target.module_id.clone(), declaration.name.clone());
                let spelling = &names[&key];
                for (id, edits) in edits {
                    for (span, name) in edits {
                        if name == spelling {
                            if let Some(location) = self.source_map.local(id, *span) {
                                if &location != target {
                                    references.push(location);
                                }
                            }
                        }
                    }
                }
            } else {
                references = definitions::references(self, target, &binding.name);
            }
            references.sort_unstable_by(|a, b| {
                (&a.module_id, a.raw_span.start, a.raw_span.end)
                    .cmp(&(&b.module_id, b.raw_span.start, b.raw_span.end))
            });
            references.dedup();
        }
        Ok(ReferenceInspection { definition, request_id: module.into(), references })
    }

    fn resolved(
        &self,
        entry: Option<&(String, String)>,
    ) -> Result<(Ast, ResolutionEdits), SourceError> {
        self.check_names()?;
        if entry.is_some() && !self.has_imports() {
            let mut ast = self.units[&self.root].syntax.ast.clone();
            let base = self.source_map.base(&self.root);
            for field in ast.constants.iter_mut().chain(ast.tables.iter_mut()) {
                translate_field(field, base);
            }
            for function in &mut ast.functions {
                translate_span(&mut function.span, base);
                for (_, _, span) in &mut function.args {
                    translate_span(span, base);
                }
                translate_body(&mut function.body, base);
            }
            for processor in &mut ast.processors {
                translate_span(&mut processor.span, base);
                for field in processor.args.iter_mut().chain(&mut processor.fields) {
                    translate_field(field, base);
                }
                for given in &mut processor.given {
                    translate_given(given, base);
                }
                for (_, _, span) in &mut processor.children {
                    translate_span(span, base);
                }
                for (_, _, count, span) in processor.arrays.iter_mut().chain(&mut processor.groups) {
                    translate_span(span, base);
                    if let Some(e) = count.computed() {
                        translate_expr(e, base);
                    }
                }
                if let Some(e) = &mut processor.rest {
                    translate_expr(e, base);
                }
                translate_body(&mut processor.body, base);
            }
            return Ok((ast, BTreeMap::from([(self.root.clone(), Vec::new())])));
        }
        let names = self.namespace(entry);
        let mut merged = Ast::default();
        let mut all_edits = BTreeMap::new();
        for id in &self.order {
            let unit = &self.units[id];
            let mut ast = unit.syntax.ast.clone();
            let mut edits = Vec::new();
            for declaration in &unit.syntax.declarations {
                edits.push((
                    declaration.name_span,
                    names[&(id.clone(), declaration.name.clone())].clone(),
                ));
            }
            let rewrite = |name: &str, kind: &str, span: Span| -> Result<String, SourceError> {
                Ok(names[&self.lookup(id, name, kind, span)?].clone())
            };
            for (name, span) in &unit.syntax.processor_types {
                edits.push((*span, rewrite(name, "processor", *span)?));
            }
            let base = self.source_map.base(id);
            for field in ast.constants.iter_mut().chain(ast.tables.iter_mut()) {
                if let Some(e) = &mut field.init {
                    let computed = match &e.kind {
                        ExprKind::Name(name) if field.kind == "table" => self.lookup(id, name, "fn", e.span).ok(),
                        _ => None,
                    };
                    match (computed, &mut e.kind) {
                        (Some(key), ExprKind::Name(name)) => {
                            *name = names[&key].clone();
                            edits.push((e.span, name.clone()));
                        }
                        _ => rewrite_expr(self, id, e, &BTreeSet::new(), &BTreeSet::new(), &names, &mut edits, false)?,
                    }
                }
                if let Some(e) = field.capacity.as_mut().and_then(syntax::Count::computed) {
                    rewrite_expr(self, id, e, &BTreeSet::new(), &BTreeSet::new(), &names, &mut edits, false)?;
                }
                field.name = names[&(id.clone(), field.name.clone())].clone();
                translate_field(field, base);
            }
            for function in &mut ast.functions {
                let mut locals: BTreeSet<String> =
                    function.args.iter().map(|(n, _, _)| n.clone()).collect();
                let mut declared = BTreeMap::new();
                body_bindings(&function.body, &mut declared);
                locals.extend(declared.into_keys());
                rewrite_body(self, id, &mut function.body, &locals, &BTreeSet::new(), &names, &mut edits)?;
                function.name = names[&(id.clone(), function.name.clone())].clone();
                translate_span(&mut function.span, base);
                for (_, _, span) in &mut function.args {
                    translate_span(span, base);
                }
                translate_body(&mut function.body, base);
            }
            for processor in &mut ast.processors {
                let callables: BTreeSet<String> = processor.children.iter().map(|(n, _, _)| n.clone())
                    .chain(processor.groups.iter().map(|(n, _, _, _)| n.clone())).collect();
                let mut locals: BTreeSet<String> =
                    processor.args.iter().chain(&processor.fields).map(|f| f.name.clone()).collect();
                locals.extend(processor.children.iter().map(|(n, _, _)| n.clone()));
                locals.extend(processor.arrays.iter().map(|(n, _, _, _)| n.clone()));
                locals.extend(processor.groups.iter().map(|(n, _, _, _)| n.clone()));
                let mut declared = BTreeMap::new();
                body_bindings(&processor.body, &mut declared);
                locals.extend(declared.into_keys());
                for given in &mut processor.given {
                    for e in &mut given.args {
                        rewrite_expr(self, id, e, &locals, &callables, &names, &mut edits, false)?;
                    }
                    translate_given(given, base);
                }
                for field in processor.args.iter_mut().chain(&mut processor.fields) {
                    if let Some(e) = &mut field.init {
                        rewrite_expr(self, id, e, &locals, &callables, &names, &mut edits, false)?;
                    }
                    if let Some(e) = field.capacity.as_mut().and_then(syntax::Count::computed) {
                        rewrite_expr(self, id, e, &locals, &callables, &names, &mut edits, false)?;
                    }
                    if let Some((low, high, _)) = &mut field.attributes.range {
                        rewrite_expr(self, id, low, &locals, &callables, &names, &mut edits, false)?;
                        rewrite_expr(self, id, high, &locals, &callables, &names, &mut edits, false)?;
                    }
                    translate_field(field, base);
                }
                for (_, ty, span) in &mut processor.children {
                    *ty = rewrite(ty, "processor", *span)?;
                    translate_span(span, base);
                }
                for (_, ty, count, span) in processor.arrays.iter_mut().chain(&mut processor.groups) {
                    *ty = rewrite(ty, "processor", *span)?;
                    translate_span(span, base);
                    if let Some(e) = count.computed() {
                        rewrite_expr(self, id, e, &locals, &callables, &names, &mut edits, false)?;
                        translate_expr(e, base);
                    }
                }
                if let Some(e) = &mut processor.rest {
                    rewrite_expr(self, id, e, &locals, &callables, &names, &mut edits, false)?;
                    translate_expr(e, base);
                }
                rewrite_body(self, id, &mut processor.body, &locals, &callables, &names, &mut edits)?;
                translate_body(&mut processor.body, base);
                processor.name = names[&(id.clone(), processor.name.clone())].clone();
                translate_span(&mut processor.span, base);
            }
            merged.constants.extend(ast.constants);
            merged.tables.extend(ast.tables);
            merged.functions.extend(ast.functions);
            merged.processors.extend(ast.processors);
            all_edits.insert(id.clone(), edits);
        }
        Ok((merged, all_edits))
    }
}

fn rewrite_expr(
    graph: &ModuleGraph,
    id: &str,
    expr: &mut Expr,
    locals: &BTreeSet<String>,
    callables: &BTreeSet<String>,
    names: &BTreeMap<(String, String), String>,
    edits: &mut Vec<(Span, String)>,
    table: bool,
) -> Result<(), SourceError> {
    match &mut expr.kind {
        ExprKind::Literal(_) => {}
        ExprKind::Name(name) => {
            let kind = if table { "table" } else { "const" };
            if name.contains('.')
                || table
                || (!locals.contains(name)
                    && graph.units[id]
                        .syntax
                        .declarations
                        .iter()
                        .any(|d| &d.name == name))
            {
                let key = graph.lookup(id, name, kind, expr.span)?;
                *name = names[&key].clone();
                edits.push((expr.span, name.clone()));
            }
        }
        ExprKind::Unary(_, a) => rewrite_expr(graph, id, a, locals, callables, names, edits, false)?,
        ExprKind::Binary(_, a, b) => {
            rewrite_expr(graph, id, a, locals, callables, names, edits, false)?;
            rewrite_expr(graph, id, b, locals, callables, names, edits, false)?;
        }
        ExprKind::List(items) => {
            for item in items {
                rewrite_expr(graph, id, item, locals, callables, names, edits, false)?;
            }
        }
        ExprKind::Call(name, args, _) => {
            let intrinsic_table = (name == "table_read" || (matches!(name.as_str(), "table_read_wrap" | "table_lerp_wrap" | "table_cycle")
                && !callables.contains(name)
                && !graph.units[id].syntax.declarations.iter().any(|d| d.name == *name && d.kind == "fn")))
                && graph
                    .units
                    .values()
                    .any(|u| !u.syntax.ast.tables.is_empty());
            if name.contains('.')
                || (!intrinsic_table
                    && graph.units[id]
                        .syntax
                        .declarations
                        .iter()
                        .any(|d| &d.name == name && (d.kind == "fn" || !locals.contains(name))))
            {
                let key = graph.lookup(id, name, "fn", expr.span)?;
                *name = names[&key].clone();
                edits.push((expr.span, name.clone()));
            }
            for (index, arg) in args.iter_mut().enumerate() {
                rewrite_expr(
                    graph,
                    id,
                    arg,
                    locals,
                    callables,
                    names,
                    edits,
                    intrinsic_table && index == 0,
                )?;
            }
        }
        ExprKind::Element(_, index, call) => {
            rewrite_expr(graph, id, index, locals, callables, names, edits, false)?;
            for arg in call.iter_mut().flat_map(|(args, _)| args) {
                rewrite_expr(graph, id, arg, locals, callables, names, edits, false)?;
            }
        }
    }
    Ok(())
}

fn rewrite_body(
    graph: &ModuleGraph,
    id: &str,
    body: &mut [Statement],
    locals: &BTreeSet<String>,
    callables: &BTreeSet<String>,
    names: &BTreeMap<(String, String), String>,
    edits: &mut Vec<(Span, String)>,
) -> Result<(), SourceError> {
    for statement in body {
        match &mut statement.kind {
            StatementKind::Let(_, _, e, _)
            | StatementKind::Var(_, _, e, _)
            | StatementKind::Bind(_, e)
            | StatementKind::Assign(_, _, e, _)
            | StatementKind::Return(e) => rewrite_expr(graph, id, e, locals, callables, names, edits, false)?,
            StatementKind::ScratchStore(_, _, values) => {
                for value in values.iter_mut() {
                    rewrite_expr(graph, id, value, locals, callables, names, edits, false)?;
                }
            }
            StatementKind::When(e, inner) => {
                rewrite_expr(graph, id, e, locals, callables, names, edits, false)?;
                rewrite_body(graph, id, inner, locals, callables, names, edits)?;
            }
            StatementKind::For(_, _, low, high, inner) => {
                rewrite_expr(graph, id, low, locals, callables, names, edits, false)?;
                rewrite_expr(graph, id, high, locals, callables, names, edits, false)?;
                rewrite_body(graph, id, inner, locals, callables, names, edits)?;
            }
            StatementKind::Completion(c) => {
                for e in &mut c.expressions {
                    rewrite_expr(graph, id, e, locals, callables, names, edits, false)?;
                }
            }
        }
    }
    Ok(())
}

fn translate_span(span: &mut Span, base: usize) {
    span.start = span
        .start
        .checked_add(base)
        .expect("admitted source-map span range");
    span.end = span
        .end
        .checked_add(base)
        .expect("admitted source-map span range");
}
fn translate_expr(expr: &mut Expr, base: usize) {
    translate_span(&mut expr.span, base);
    match &mut expr.kind {
        ExprKind::Unary(_, a) => translate_expr(a, base),
        ExprKind::Binary(_, a, b) => {
            translate_expr(a, base);
            translate_expr(b, base);
        }
        ExprKind::Call(_, args, named) => {
            for a in args {
                translate_expr(a, base);
            }
            for (_, span) in named {
                translate_span(span, base);
            }
        }
        ExprKind::List(args) => {
            for a in args {
                translate_expr(a, base);
            }
        }
        ExprKind::Element(_, index, call) => {
            translate_expr(index, base);
            if let Some((args, named)) = call {
                for a in args {
                    translate_expr(a, base);
                }
                for (_, span) in named {
                    translate_span(span, base);
                }
            }
        }
        _ => {}
    }
}
fn translate_body(body: &mut [Statement], base: usize) {
    for statement in body {
        translate_span(&mut statement.span, base);
        match &mut statement.kind {
            StatementKind::Let(_, _, e, span)
            | StatementKind::Var(_, _, e, span)
            | StatementKind::Assign(_, _, e, span) => {
                translate_span(span, base);
                translate_expr(e, base);
            }
            StatementKind::ScratchStore(_, span, values) => {
                translate_span(span, base);
                for value in values.iter_mut() {
                    translate_expr(value, base);
                }
            }
            StatementKind::For(_, span, low, high, inner) => {
                translate_span(span, base);
                translate_expr(low, base);
                translate_expr(high, base);
                translate_body(inner, base);
            }
            StatementKind::Bind(binders, e) => {
                for binder in binders {
                    translate_span(&mut binder.span, base);
                }
                translate_expr(e, base);
            }
            StatementKind::Return(e) => translate_expr(e, base),
            StatementKind::When(e, inner) => {
                translate_expr(e, base);
                translate_body(inner, base);
            }
            StatementKind::Completion(c) => {
                for e in &mut c.expressions {
                    translate_expr(e, base);
                }
                for (_, span) in &mut c.controls {
                    translate_span(span, base);
                }
            }
        }
    }
}
fn translate_given(given: &mut syntax::Given, base: usize) {
    translate_span(&mut given.span, base);
    for e in &mut given.args {
        translate_expr(e, base);
    }
    for (_, span) in &mut given.names {
        translate_span(span, base);
    }
}

fn translate_field(field: &mut syntax::Field, base: usize) {
    translate_span(&mut field.span, base);
    if let Some(e) = &mut field.init {
        translate_expr(e, base);
    }
    if let Some(e) = field.capacity.as_mut().and_then(syntax::Count::computed) {
        translate_expr(e, base);
    }
    if let Some((low, high, span)) = &mut field.attributes.range {
        translate_expr(low, base);
        translate_expr(high, base);
        translate_span(span, base);
    }
    if let Some(span) = &mut field.attributes.log {
        translate_span(span, base);
    }
    if let Some((_, span)) = &mut field.attributes.steps {
        translate_span(span, base);
    }
    if let Some((_, span)) = &mut field.attributes.labels {
        translate_span(span, base);
    }
    if let Some((_, span)) = &mut field.attributes.unit {
        translate_span(span, base);
    }
    if let Some((_, span)) = &mut field.attributes.title {
        translate_span(span, base);
    }
    if let Some((_, span)) = &mut field.attributes.id {
        translate_span(span, base);
    }
}

impl ModuleBundle {
    pub(crate) fn inspect_definition(&self, offset: usize) -> Result<DefinitionInspection, SourceError> {
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .name("musicalqlang-definition".into())
                .stack_size(crate::COMPILE_STACK_BYTES)
                .spawn_scoped(scope, || self.graph.inspect_definition(offset))
                .map_err(|error| self.graph.error(format!("could not start source definition inspection: {error}"), None))?;
            worker.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }

    pub(crate) fn inspect_references(&self, module: &str, offset: usize) -> Result<ReferenceInspection, SourceError> {
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .name("musicalqlang-references".into())
                .stack_size(crate::COMPILE_STACK_BYTES)
                .spawn_scoped(scope, || self.graph.inspect_references(module, offset))
                .map_err(|error| self.graph.error(format!("could not start source reference inspection: {error}"), None))?;
            worker.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }

    pub fn compile(&self, entry: Option<&str>) -> Result<ModuleCompilation, SourceError> {
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .name("musicalqlang-modules".into())
                .stack_size(crate::COMPILE_STACK_BYTES)
                .spawn_scoped(scope, || {
                    let selected = self.graph.entry(entry)?;
                    let (ast, _) = self.graph.resolved(Some(&selected))?;
                    let program = frontend::lower_resolved(
                        &ast,
                        Some(&selected.1),
                        self.graph.has_imports(),
                    )
                    .map_err(|e| {
                        self.graph.error(
                            self.graph.original_names(&selected, e.message),
                            self.graph.source_map.locate(e.span),
                        )
                    })?;
                    let dependencies = self.graph.report(&selected)?;
                    Ok(ModuleCompilation {
                        program,
                        dependencies,
                        source_map: self.graph.source_map.clone(),
                        graph_snapshot: Arc::new(RetainedModuleGraph {
                            graph: self.graph.clone(),
                            entry: selected,
                            selection: entry.map(str::to_owned),
                        }),
                    })
                })
                .map_err(|e| {
                    self.graph
                        .error(format!("could not start module compilation: {e}"), None)
                })?;
            worker
                .join()
                .unwrap_or_else(|p| std::panic::resume_unwind(p))
        })
    }

    pub fn flattened(&self, entry: Option<&str>) -> Result<String, SourceError> {
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .name("musicalqlang-flatten".into())
                .stack_size(crate::COMPILE_STACK_BYTES)
                .spawn_scoped(scope, || self.flattened_inner(entry))
                .map_err(|e| {
                    self.graph
                        .error(format!("could not start source flattening: {e}"), None)
                })?;
            worker
                .join()
                .unwrap_or_else(|p| std::panic::resume_unwind(p))
        })
    }

    fn flattened_inner(&self, entry: Option<&str>) -> Result<String, SourceError> {
        let compilation = self.compile(entry)?;
        let selected = (
            compilation.dependencies.entry_module_id,
            compilation.dependencies.entry_local_processor_name,
        );
        let (_, edits) = self.graph.resolved(Some(&selected))?;
        let mut source = String::new();
        let mut last = String::new();
        for id in &self.graph.order {
            let unit = &self.graph.units[id];
            for declaration in &unit.syntax.declarations {
                let span = declaration.span;
                let mut text = unit.normalized[span.start..span.end].to_string();
                let mut changes: Vec<_> = edits[id]
                    .iter()
                    .filter(|(s, _)| s.start >= span.start && s.end <= span.end)
                    .collect();
                changes.sort_by_key(|(s, _)| s.start);
                for (s, name) in changes.into_iter().rev() {
                    text.replace_range(s.start - span.start..s.end - span.start, name);
                }
                text.push('\n');
                if id == &selected.0 && declaration.name == selected.1 {
                    last = text;
                } else {
                    source.push_str(&text);
                }
            }
        }
        source.push_str(&last);
        syntax::parse(&source).map_err(|e| {
            self.graph.error(
                format!("flattened standalone source refused: {}", e.message),
                None,
            )
        })?;
        Ok(source)
    }

    pub fn validate_report(
        &self,
        report: &DependencyReport,
        entry: Option<&str>,
    ) -> Result<(), SourceError> {
        let selected = self.graph.entry(entry)?;
        let expected = self.graph.report(&selected)?;
        if report != &expected {
            return Err(self.graph.error(
                "dependency report does not match retained source snapshots and resolved entry",
                None,
            ));
        }
        Ok(())
    }
}

impl ModuleCompilation {
    pub fn validate_dependencies(&self) -> Result<(), SourceError> {
        let graph = &self.graph_snapshot.graph;
        if graph.entry(self.graph_snapshot.selection.as_deref())? != self.graph_snapshot.entry {
            return Err(graph.error("retained selected entry does not resolve", None));
        }
        let (id, name) = &self.graph_snapshot.entry;
        let declaration = graph.units[id]
            .syntax
            .declarations
            .iter()
            .find(|d| &d.name == name && d.kind == "processor");
        if declaration.is_none() {
            return Err(graph.error("retained entry binding is absent", None));
        }
        let expected = graph.report(&self.graph_snapshot.entry)?;
        if self.dependencies != expected {
            return Err(graph.error(
                "dependency report does not match retained source snapshots and resolved entry",
                None,
            ));
        }
        Ok(())
    }
}
