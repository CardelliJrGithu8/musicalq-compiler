use super::{
    definitions, load_module, normalize_path, provider_error, DefinitionBinding,
    DefinitionInspection, ModuleBundle, ModuleGraph, ProvidedSource, ProviderError,
    ProviderErrorKind, ResolutionEdits, SourceError, SourceLocation, SourceProvider, Span,
};
use crate::syntax;
use std::collections::BTreeMap;

pub(crate) struct RenameInspection {
    pub(crate) definition: DefinitionInspection,
    pub(crate) edits: Vec<(String, Span)>,
}

type Address = (String, usize, usize);
type Bindings = BTreeMap<Address, Address>;

struct AliasAudit {
    selections: Bindings,
    identities: BTreeMap<Address, (String, String)>,
}

fn address(location: SourceLocation) -> Address {
    (
        location.module_id,
        location.raw_span.start,
        location.raw_span.end,
    )
}

struct Overlay<'a> {
    original: &'a ModuleGraph,
    requests: BTreeMap<String, &'a str>,
    changed: BTreeMap<String, Vec<u8>>,
}

impl SourceProvider for Overlay<'_> {
    fn read(&self, request: &str, limit: usize) -> Result<ProvidedSource, ProviderError> {
        let id = self.requests.get(request).ok_or_else(|| {
            provider_error(
                ProviderErrorKind::Missing,
                "rename would change the import graph",
            )
        })?;
        let bytes = self
            .changed
            .get(*id)
            .unwrap_or(&self.original.units[*id].raw);
        if bytes.len() > limit {
            return Err(provider_error(
                ProviderErrorKind::TooLarge,
                "renamed source exceeds its byte limit",
            ));
        }
        Ok(ProvidedSource {
            canonical_id: (*id).into(),
            display_path: (*id).into(),
            bytes: bytes.clone(),
        })
    }
}

struct RenameOffsets<'a> {
    module: &'a str,
    edits: &'a [Span],
    change: isize,
}

impl RenameOffsets<'_> {
    fn point(&self, point: usize) -> Option<usize> {
        let count = self.edits.partition_point(|span| span.end <= point);
        if self.edits.get(count).is_some_and(|span| span.start < point) {
            return None;
        }
        point.checked_add_signed(self.change * count as isize)
    }

    fn map(&self, (module, start, end): Address) -> Option<Address> {
        if module == self.module {
            Some((module, self.point(start)?, self.point(end)?))
        } else {
            Some((module, start, end))
        }
    }
}

fn renamed_bytes(raw: &[u8], edits: &[Span], new_name: &str, change: isize) -> Option<Vec<u8>> {
    let length = raw
        .len()
        .checked_add_signed(change * edits.len() as isize)
        .filter(|length| *length <= super::MAX_SOURCE_BYTES)?;
    let mut candidate = Vec::with_capacity(length);
    let mut end = 0;
    for span in edits {
        candidate.extend_from_slice(&raw[end..span.start]);
        candidate.extend_from_slice(new_name.as_bytes());
        end = span.end;
    }
    candidate.extend_from_slice(&raw[end..]);
    Some(candidate)
}

fn preserves_graph_bindings(
    before: Bindings,
    after: &Bindings,
    edits: &BTreeMap<String, Vec<Span>>,
    change: isize,
) -> bool {
    let translate = |(module, start, end): Address| {
        let offsets = RenameOffsets {
            module: &module,
            edits: edits.get(&module).map_or(&[], Vec::as_slice),
            change,
        };
        let bounds = (offsets.point(start)?, offsets.point(end)?);
        Some((module, bounds.0, bounds.1))
    };
    before.len() == after.len() && before.into_iter().all(|(origin, target)| {
        let (Some(origin), Some(target)) = (translate(origin), translate(target)) else {
            return false;
        };
        after.get(&origin) == Some(&target)
    })
}

fn identifier_at_end(raw: &[u8], start: usize, end: usize, name: &str) -> Option<Span> {
    let member = end
        .checked_sub(name.len())
        .filter(|member| *member >= start)?;
    (raw.get(member..end) == Some(name.as_bytes())).then_some(Span { start: member, end })
}

impl ModuleGraph {
    fn global_bindings(
        &self,
        cache: &mut Option<ResolutionEdits>,
    ) -> Result<Bindings, SourceError> {
        let namespace = self.namespace(None);
        let mut declarations = BTreeMap::new();
        for (id, unit) in &self.units {
            for declaration in &unit.syntax.declarations {
                let generated = &namespace[&(id.clone(), declaration.name.clone())];
                let location = self.source_map.local(id, declaration.name_span).unwrap();
                declarations.insert(generated, address(location));
            }
        }
        let mut bindings = Bindings::new();
        for (id, edits) in self.resolution_edits(cache)? {
            for (span, generated) in edits {
                let target = declarations
                    .get(generated)
                    .ok_or_else(|| self.at(id, *span, "unverified resolved declaration"))?;
                let origin = address(self.source_map.local(id, *span).unwrap());
                if bindings
                    .insert(origin, target.clone())
                    .is_some_and(|prior| prior != *target)
                {
                    return Err(self.at(id, *span, "ambiguous resolved declaration"));
                }
            }
        }
        Ok(bindings)
    }

    fn preview_exported_declaration(
        &self,
        definition: &mut DefinitionInspection,
        offset: usize,
        new_name: &str,
        cache: &mut Option<ResolutionEdits>,
    ) -> Result<Option<Vec<(String, Span)>>, SourceError> {
        let Some(binding) = definition.binding.as_mut() else {
            return Ok(None);
        };
        let label = match binding.kind.as_str() {
            "fn" => "function",
            "const" => "constant",
            "table" => "table",
            _ => return Ok(None),
        };
        let target_unit = &self.units[&binding.target.module_id];
        if !target_unit.syntax.declarations.iter().any(|item| {
            Some(item.name_span) == binding.target.normalized_span && item.export_span.is_some()
        }) {
            return Ok(None);
        }
        let raw_start = binding.origin.raw_span.start;
        let raw_end = binding.origin.raw_span.end;
        let origin_unit = &self.units[&binding.origin.module_id];
        let Some(origin) = identifier_at_end(&origin_unit.raw, raw_start, raw_end, &binding.name)
            .filter(|span| span.start <= offset && offset < span.end)
        else {
            return Ok(None);
        };
        let selection = binding.target.clone();
        let fail = |message: &str| self.error(message, Some(selection.clone()));
        let target = address(binding.target.clone());
        let before = self.global_bindings(cache)?;
        if before.get(&address(binding.origin.clone())) != Some(&target)
            || before.get(&target) != Some(&target)
        {
            return Err(fail(&format!("the exported {label} binding cannot be verified")));
        }
        let id = &binding.origin.module_id;
        let start = self.source_map.normalized_offset(id, origin.start).unwrap();
        let end = self.source_map.normalized_offset(id, origin.end).unwrap();
        binding.origin = self.source_map.local(id, Span { start, end }).unwrap();
        if binding.name == new_name {
            return Ok(Some(Vec::new()));
        }

        let mut edits = BTreeMap::<String, Vec<Span>>::new();
        for ((id, start, end), declaration) in &before {
            if declaration == &target {
                let span = identifier_at_end(&self.units[id].raw, *start, *end, &binding.name)
                    .ok_or_else(|| {
                        fail(&format!("the exported {label} edit locations cannot be verified"))
                    })?;
                let file = edits.entry(id.clone()).or_default();
                if file
                    .last()
                    .is_some_and(|previous| previous.end > span.start)
                {
                    return Err(fail(&format!("the exported {label} edits overlap")));
                }
                file.push(span);
            }
        }
        let change = new_name.len() as isize - binding.name.len() as isize;
        let mut changed = BTreeMap::new();
        for (id, spans) in &edits {
            let raw = renamed_bytes(&self.units[id].raw, spans, new_name, change)
                .ok_or_else(|| fail("renamed source exceeds its byte limit"))?;
            changed.insert(id.clone(), raw);
        }
        let checked = self
            .rename_overlay(changed)
            .and_then(|bundle| {
                let graph = &bundle.graph;
                if !graph.has_imports() {
                    graph.check_original_names()?;
                }
                graph.global_bindings(&mut None)
            })
            .map_err(|error| {
                self.error(
                    format!("rename candidate refused: {}", error.message),
                    Some(binding.target.clone()),
                )
            })?;
        if !preserves_graph_bindings(before, &checked, &edits, change) {
            return Err(fail("rename would change a module binding"));
        }
        Ok(Some(
            edits
                .into_iter()
                .flat_map(|(id, spans)| spans.into_iter().map(move |span| (id.clone(), span)))
                .collect(),
        ))
    }

    fn import_alias_audit(
        &self,
        module: &str,
        cache: &mut Option<ResolutionEdits>,
    ) -> Result<AliasAudit, SourceError> {
        let unit = &self.units[module];
        let tokens = syntax::formatting_tokens(&unit.normalized)
            .map_err(|error| self.at(module, error.span, error.message))?;
        let raw_address = |span| address(self.source_map.local(module, span).unwrap());
        let mut selections = Bindings::new();
        let mut identities = BTreeMap::new();
        let mut declarations = BTreeMap::new();
        for (import, edge) in unit.syntax.imports.iter().zip(&unit.edges) {
            let location = raw_address(import.alias_span);
            declarations.insert(import.alias.as_str(), location.clone());
            selections.insert(location.clone(), location.clone());
            identities.insert(location, (edge.target_id.clone(), String::new()));
        }
        let resolved = self.resolution_edits(cache)?;
        let namespace: BTreeMap<_, _> = self
            .namespace(None)
            .into_iter()
            .map(|(identity, lowered)| (lowered, identity))
            .collect();
        for (span, lowered) in &resolved[module] {
            let identity = namespace
                .get(lowered)
                .ok_or_else(|| self.at(module, *span, "unverified resolved import symbol"))?;
            if identities
                .insert(raw_address(*span), identity.clone())
                .is_some_and(|previous| &previous != identity)
            {
                return Err(self.at(module, *span, "ambiguous resolved import symbol"));
            }
            let index = tokens.partition_point(|token| token.start < span.start);
            let Some([prefix, dot, member]) = tokens.get(index..index + 3) else {
                continue;
            };
            if prefix.start != span.start
                || member.end != span.end
                || &unit.normalized[dot.start..dot.end] != "."
            {
                continue;
            }
            let alias = &unit.normalized[prefix.start..prefix.end];
            if let Some(declaration) = declarations.get(alias) {
                selections.insert(raw_address(*prefix), declaration.clone());
            }
        }
        Ok(AliasAudit {
            selections,
            identities,
        })
    }

    fn preview_import_alias(
        &self,
        module: &str,
        offset: usize,
        new_name: &str,
        definition: &mut DefinitionInspection,
        cache: &mut Option<ResolutionEdits>,
    ) -> Result<Option<Vec<Span>>, SourceError> {
        let unit = &self.units[module];
        if unit.edges.is_empty() {
            return Ok(None);
        }
        let before = self.import_alias_audit(module, cache)?;
        let Some((origin, target)) = before
            .selections
            .iter()
            .find(|((_, start, end), _)| *start <= offset && offset < *end)
        else {
            return Ok(None);
        };
        let origin = self
            .source_map
            .local(
                module,
                Span {
                    start: self.source_map.normalized_offset(module, origin.1).unwrap(),
                    end: self.source_map.normalized_offset(module, origin.2).unwrap(),
                },
            )
            .unwrap();
        let import = unit
            .syntax
            .imports
            .iter()
            .find(|import| {
                address(self.source_map.local(module, import.alias_span).unwrap()) == *target
            })
            .unwrap();
        let declaration = self.source_map.local(module, import.alias_span).unwrap();
        let fail = |message| self.error(message, Some(declaration.clone()));
        let mut edits = Vec::new();
        if import.alias != new_name {
            for ((_, start, end), binding) in &before.selections {
                if binding == target {
                    if unit.raw.get(*start..*end) != Some(import.alias.as_bytes()) {
                        return Err(fail("the import alias edit locations cannot be verified"));
                    }
                    edits.push(Span {
                        start: *start,
                        end: *end,
                    });
                }
            }
            let change = new_name.len() as isize - import.alias.len() as isize;
            let candidate = renamed_bytes(&unit.raw, &edits, new_name, change)
                .ok_or_else(|| fail("renamed source exceeds its byte limit"))?;
            let checked = self
                .rename_overlay(BTreeMap::from([(module.into(), candidate)]))
                .and_then(|bundle| bundle.graph.import_alias_audit(module, &mut None))
                .map_err(|error| {
                    self.error(
                        format!("rename candidate refused: {}", error.message),
                        Some(declaration.clone()),
                    )
                })?;
            let offsets = RenameOffsets {
                module,
                edits: &edits,
                change,
            };
            let aliases_match = before.selections.len() == checked.selections.len()
                && before.selections.into_iter().all(|(at, binding)| {
                    offsets
                        .map(at)
                        .and_then(|at| checked.selections.get(&at))
                        .is_some_and(|actual| offsets.map(binding).as_ref() == Some(actual))
                });
            let symbols_match = before.identities.len() == checked.identities.len()
                && before.identities.into_iter().all(|(at, identity)| {
                    offsets.map(at).and_then(|at| checked.identities.get(&at)) == Some(&identity)
                });
            if !aliases_match || !symbols_match {
                return Err(fail("rename would change a resolved import binding"));
            }
        }
        definition.binding = Some(DefinitionBinding {
            origin,
            target: declaration,
            name: import.alias.clone(),
            kind: "import_alias".into(),
        });
        Ok(Some(edits))
    }

    fn audit_lexical_bindings(
        &self,
        module: &str,
        names: [&str; 2],
        bindings: &mut Bindings,
    ) -> Result<(), SourceError> {
        let audit = definitions::binding_audit(self, module, names);
        if let Some(location) = audit.collision {
            return Err(self.error(
                "rename binding collides with an active declaration",
                Some(location),
            ));
        }
        for (origin, target) in audit.bindings {
            let target = address(target);
            if bindings
                .insert(address(origin.clone()), target.clone())
                .is_some_and(|previous| previous != target)
            {
                return Err(self.error("ambiguous rename binding", Some(origin)));
            }
        }
        Ok(())
    }

    fn rename_bindings(&self, module: &str, names: [&str; 2]) -> Result<Bindings, SourceError> {
        let mut bindings = Bindings::new();
        self.audit_lexical_bindings(module, names, &mut bindings)?;
        let (_, resolved) = self.resolved(None)?;
        let namespace = self.namespace(None);
        let globals: BTreeMap<_, _> = namespace
            .iter()
            .filter(|((_, name), _)| names.contains(&name.as_str()))
            .map(|((id, name), generated)| (generated, (id, name)))
            .collect();
        for (span, generated) in &resolved[module] {
            let Some(&(id, name)) = globals.get(generated) else {
                continue;
            };
            let mut declarations = self.units[id]
                .syntax
                .declarations
                .iter()
                .filter(|item| &item.name == name);
            let target = declarations
                .next()
                .filter(|_| declarations.next().is_none())
                .ok_or_else(|| self.at(module, *span, "ambiguous module-level rename binding"))?;
            let origin = self.source_map.local(module, *span).unwrap();
            let target = self.source_map.local(id, target.name_span).unwrap();
            bindings
                .entry(address(origin))
                .or_insert_with(|| address(target));
        }
        Ok(bindings)
    }

    fn argument_bindings(&self, names: [&str; 2]) -> Result<Bindings, SourceError> {
        let mut bindings = self.global_bindings(&mut None)?;
        for module in self.units.keys() {
            self.audit_lexical_bindings(module, names, &mut bindings)?;
        }
        Ok(bindings)
    }

    fn preview_argument(
        &self,
        binding: &DefinitionBinding,
        new_name: &str,
    ) -> Result<Vec<(String, Span)>, SourceError> {
        let fail = |message: &str| self.error(message, Some(binding.target.clone()));
        let unit = &self.units[&binding.target.module_id];
        let processor = unit.syntax.ast.processors.iter().any(|processor| {
            processor.args.iter().any(|arg| Some(arg.span) == binding.target.normalized_span)
        });
        let kind = if processor { "processor" } else { "function" };
        let target = address(binding.target.clone());
        let names = [binding.name.as_str(), new_name];
        let before = self.argument_bindings(names)?;
        if before.get(&target) != Some(&target)
            || before.get(&address(binding.origin.clone())) != Some(&target)
        {
            return Err(fail(&format!("the {kind} argument binding cannot be verified")));
        }
        if binding.name == new_name {
            return Ok(Vec::new());
        }
        if let Some(declaration) = unit.syntax.declarations.iter()
            .find(|item| item.name == new_name && (processor || item.kind == "const"))
        {
            let label = if declaration.kind == "const" { "constant" } else { "declaration" };
            return Err(fail(&format!("rename binding collides with a module {label}")));
        }
        let mut edits = BTreeMap::<String, Vec<Span>>::new();
        for ((module, start, end), resolved) in &before {
            if resolved != &target {
                continue;
            }
            let file = edits.entry(module.clone()).or_default();
            if file.last().is_some_and(|previous| previous.end > *start)
                || self.units[module].raw.get(*start..*end) != Some(binding.name.as_bytes())
            {
                return Err(fail(&format!("the {kind} argument edit locations cannot be verified")));
            }
            file.push(Span { start: *start, end: *end });
        }
        let change = new_name.len() as isize - binding.name.len() as isize;
        let mut changed = BTreeMap::new();
        for (module, spans) in &edits {
            let raw = renamed_bytes(&self.units[module].raw, spans, new_name, change)
                .ok_or_else(|| fail("renamed source exceeds its byte limit"))?;
            changed.insert(module.clone(), raw);
        }
        let checked = self.rename_overlay(changed)
            .and_then(|bundle| bundle.graph.argument_bindings(names))
            .map_err(|error| self.error(format!("rename candidate refused: {}", error.message), Some(binding.target.clone())))?;
        if !preserves_graph_bindings(before, &checked, &edits, change) {
            return Err(fail(&format!("rename would change a {kind} argument binding")));
        }
        Ok(edits.into_iter().flat_map(|(id, spans)| spans.into_iter().map(move |span| (id.clone(), span))).collect())
    }

    fn rename_overlay(
        &self,
        changed: BTreeMap<String, Vec<u8>>,
    ) -> Result<ModuleBundle, SourceError> {
        let mut requests = BTreeMap::from([(self.root.clone(), self.root.as_str())]);
        for (id, unit) in &self.units {
            for (import, edge) in unit.syntax.imports.iter().zip(&unit.edges) {
                let request = normalize_path(id, &import.path)
                    .map_err(|error| self.at(id, import.path_span, error.message))?;
                if requests
                    .insert(request, &edge.target_id)
                    .is_some_and(|previous| previous != edge.target_id)
                {
                    return Err(self.at(
                        id,
                        import.path_span,
                        "inconsistent saved import identity",
                    ));
                }
            }
        }
        load_module(
            &Overlay {
                original: self,
                requests,
                changed,
            },
            &self.root,
        )
    }

    fn inspect_rename(
        &self,
        module: &str,
        offset: usize,
        new_name: &str,
    ) -> Result<RenameInspection, SourceError> {
        let mut chars = new_name.bytes();
        if new_name.len() > 64
            || !chars
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            || !chars.all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || syntax::reserved_binding(new_name)
        {
            return Err(self.error(
                "new name must be a non-reserved MusicalQLang identifier",
                None,
            ));
        }
        let mut resolved = None;
        let mut definition = self.inspect_definition_in(module, offset, &mut resolved)?;
        if let Some(binding) = definition.binding.as_ref().filter(|binding| binding.kind == "argument") {
            let edits = self.preview_argument(binding, new_name)?;
            return Ok(RenameInspection { definition, edits });
        }
        let Some(binding) = definition
            .binding
            .as_ref()
            .filter(|binding| matches!(binding.kind.as_str(), "local" | "loop_index"))
        else {
            if let Some(edits) =
                self.preview_exported_declaration(&mut definition, offset, new_name, &mut resolved)?
            {
                return Ok(RenameInspection { definition, edits });
            }
            let edits = self.preview_import_alias(
                module,
                offset,
                new_name,
                &mut definition,
                &mut resolved,
            )?;
            if edits.is_none() {
                definition.binding = None;
            }
            return Ok(RenameInspection {
                definition,
                edits: edits
                    .unwrap_or_default()
                    .into_iter()
                    .map(|span| (module.into(), span))
                    .collect(),
            });
        };
        let fail = |message| self.error(message, Some(binding.target.clone()));
        let old_name = binding.name.as_str();
        let names = [old_name, new_name];
        let target = address(binding.target.clone());
        let before = self.rename_bindings(module, names)?;
        if before.get(&target) != Some(&target)
            || before.get(&address(binding.origin.clone())) != Some(&target)
        {
            return Err(fail("the requested lexical binding cannot be verified"));
        }
        if old_name == new_name {
            return Ok(RenameInspection {
                definition,
                edits: Vec::new(),
            });
        }

        let mut edits = Vec::new();
        let raw = &self.units[module].raw;
        let mut end = 0;
        for ((id, start, stop), resolved) in &before {
            if resolved != &target {
                continue;
            }
            if id != module || *start < end || raw.get(*start..*stop) != Some(old_name.as_bytes()) {
                return Err(fail("the lexical edit locations cannot be verified"));
            }
            end = *stop;
            edits.push(Span { start: *start, end });
        }
        if self.units[module]
            .syntax
            .ast
            .constants
            .iter()
            .any(|constant| constant.name == new_name)
        {
            return Err(fail("rename binding collides with a module constant"));
        }

        let change = new_name.len() as isize - old_name.len() as isize;
        let candidate = renamed_bytes(raw, &edits, new_name, change)
            .ok_or_else(|| fail("renamed source exceeds its byte limit"))?;
        let checked = self
            .rename_overlay(BTreeMap::from([(module.into(), candidate)]))
            .and_then(|bundle| bundle.graph.rename_bindings(module, names))
            .map_err(|error| {
                self.error(
                    format!("rename candidate refused: {}", error.message),
                    Some(binding.target.clone()),
                )
            })?;

        let offsets = RenameOffsets {
            module,
            edits: &edits,
            change,
        };
        if before.len() != checked.len()
            || before.into_iter().any(|(origin, target)| {
                let (Some(origin), Some(target)) = (offsets.map(origin), offsets.map(target))
                else {
                    return true;
                };
                checked.get(&origin) != Some(&target)
            })
        {
            return Err(fail("rename would change a resolved binding"));
        }
        Ok(RenameInspection {
            definition,
            edits: edits
                .into_iter()
                .map(|span| (module.into(), span))
                .collect(),
        })
    }
}

impl ModuleBundle {
    pub(crate) fn inspect_rename(
        &self,
        module: &str,
        offset: usize,
        new_name: &str,
    ) -> Result<RenameInspection, SourceError> {
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .name("musicalqlang-rename-preview".into())
                .stack_size(crate::COMPILE_STACK_BYTES)
                .spawn_scoped(scope, || {
                    self.graph.inspect_rename(module, offset, new_name)
                })
                .map_err(|error| {
                    self.graph
                        .error(format!("could not start rename inspection: {error}"), None)
                })?;
            worker
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }

    pub(crate) fn verify_rename_snapshot(
        &self,
        provider: &impl SourceProvider,
        entry: &str,
    ) -> Result<(), SourceError> {
        let current = load_module(provider, entry).map_err(|error| {
            self.graph.error(
                format!(
                    "could not recheck the saved rename graph: {}",
                    error.message
                ),
                None,
            )
        })?;
        let a = &self.graph;
        let b = &current.graph;
        if a.root != b.root
            || a.order != b.order
            || a.units.iter().any(|(id, unit)| {
                b.units
                    .get(id)
                    .is_none_or(|other| unit.raw != other.raw || unit.edges != other.edges)
            })
        {
            return Err(a.error("saved rename graph changed during inspection", None));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_modules::FilesystemProvider;
    use std::{
        fs,
        path::Path,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn saved_graph_readback_detects_equivalent_source_with_changed_raw_bytes() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".work")
            .join(format!("rename-readback-{}-{stamp}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let entry = "import \"closed.aud\" as Closed; processor Main { output y: sample; process { let amount = Closed.Scale(0.5); y = amount; } }";
        let closed = "export fn Scale(x: f32) -> f32 { return x; }\n";
        fs::write(root.join("main.aud"), entry).unwrap();
        fs::write(root.join("closed.aud"), closed).unwrap();
        let provider = FilesystemProvider::new(&root).unwrap();
        let bundle = load_module(&provider, "main.aud").unwrap();
        let candidate = bundle
            .inspect_rename("main.aud", entry.find("amount").unwrap(), "scaled")
            .unwrap();
        assert_eq!(candidate.edits.len(), 2);
        bundle
            .verify_rename_snapshot(&provider, "main.aud")
            .unwrap();
        fs::write(root.join("closed.aud"), closed.replace('\n', "\r\n")).unwrap();
        let error = bundle
            .verify_rename_snapshot(&provider, "main.aud")
            .unwrap_err();
        assert_eq!(
            error.message,
            "saved rename graph changed during inspection"
        );
        assert_eq!(fs::read(root.join("main.aud")).unwrap(), entry.as_bytes());
    }
}
