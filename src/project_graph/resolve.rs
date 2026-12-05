use super::{identity, types::*};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path};

pub(super) fn link(files: &mut [ParsedFile], package: Option<&str>, graph: &mut ProjectGraph) {
    let inventory: BTreeSet<_> = files.iter().map(|file| file.path.clone()).collect();
    for file in files.iter_mut() {
        for directive in &mut file.directives {
            let target = resolve_uri(&file.path, &directive.uri, package);
            directive.target = target.filter(|path| inventory.contains(path));
            if directive.target.is_none() {
                let external = directive.uri.contains(':');
                graph.diagnostics.push(diagnostic(
                    if external {
                        "external_dependency"
                    } else {
                        "unresolved_dependency"
                    },
                    &file.path,
                    &directive.uri,
                    directive.span.clone(),
                    "Dependency is outside the selected project inventory",
                ));
            }
            if directive.conditional {
                graph.diagnostics.push(diagnostic(
                    "conditional_dependency",
                    &file.path,
                    &directive.uri,
                    directive.span.clone(),
                    "Conditional URI observed; runtime selection is not inferred",
                ));
            }
        }
    }
    let index = Index::new(files);
    for (position, file) in files.iter().enumerate() {
        for directive in &file.directives {
            if let Some(target) = &directive.target {
                graph.edges.push(edge(
                    directive.kind,
                    &index.file_ids[position],
                    &index.file_id(target),
                    file,
                    directive.span.clone(),
                    EvidenceKind::Inferred,
                ));
            }
        }
        let mut library = None;
        for relation in &file.relations {
            let owner = index.by_id[position].get(relation.from.as_str()).copied();
            let shadowed = index.named(position, &relation.target).iter().any(|d| {
                let shadows = if relation.kind == EdgeKind::Calls {
                    matches!(d.kind, NodeKind::Variable | NodeKind::Parameter)
                } else {
                    d.kind == NodeKind::TypeParameter
                };
                shadows
                    && (d.owner == relation.from
                        || owner.is_some_and(|owner| d.owner == owner.owner))
            });
            let candidates = if shadowed || relation.target.starts_with("<receiver>") {
                Vec::new()
            } else {
                let library = library.get_or_insert_with(|| index.library_files(&file.path));
                index.candidates(position, library, relation, owner)
            };
            match candidates.as_slice() {
                [target] => graph.edges.push(edge(
                    relation.kind,
                    &relation.from,
                    &target.id,
                    file,
                    relation.span.clone(),
                    EvidenceKind::Inferred,
                )),
                _ => graph.diagnostics.push(diagnostic(
                    if candidates.is_empty() {
                        "unresolved_symbol"
                    } else {
                        "ambiguous_symbol"
                    },
                    &file.path,
                    &relation.target,
                    relation.span.clone(),
                    "No unique visible declaration; no relationship asserted",
                )),
            }
        }
    }
}
type ByName<'a> = HashMap<&'a str, Vec<&'a Declaration>>;
/// Lookups that replace per-relation scans of every file. Each map keeps source order, and
/// path lookups resolve to the first file with that path, as a linear `find` would.
struct Index<'a> {
    files: &'a [ParsedFile],
    by_path: HashMap<&'a str, usize>,
    file_ids: Vec<String>,
    /// Part target path to the files declaring it as a part, in file order.
    part_parents: HashMap<&'a str, Vec<usize>>,
    /// Declarations owned directly by each file, by name.
    top_level: Vec<ByName<'a>>,
    by_name: Vec<ByName<'a>>,
    by_id: Vec<HashMap<&'a str, &'a Declaration>>,
}
impl<'a> Index<'a> {
    fn new(files: &'a [ParsedFile]) -> Self {
        let mut by_path = HashMap::new();
        let mut part_parents: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut file_ids = Vec::with_capacity(files.len());
        let mut top_level = Vec::with_capacity(files.len());
        let mut by_name = Vec::with_capacity(files.len());
        let mut by_id = Vec::with_capacity(files.len());
        for (position, file) in files.iter().enumerate() {
            by_path.entry(file.path.as_str()).or_insert(position);
            let mut targets = HashSet::new();
            for directive in &file.directives {
                if let (EdgeKind::Part, Some(target)) = (directive.kind, &directive.target) {
                    if targets.insert(target.as_str()) {
                        part_parents.entry(target).or_default().push(position);
                    }
                }
            }
            let file_id = identity(&["file", &file.path]);
            let mut owned: ByName = HashMap::new();
            let mut named: ByName = HashMap::new();
            let mut ids = HashMap::new();
            for declaration in &file.declarations {
                if declaration.owner == file_id {
                    owned
                        .entry(&declaration.name)
                        .or_default()
                        .push(declaration);
                }
                named
                    .entry(&declaration.name)
                    .or_default()
                    .push(declaration);
                ids.entry(declaration.id.as_str()).or_insert(declaration);
            }
            file_ids.push(file_id);
            top_level.push(owned);
            by_name.push(named);
            by_id.push(ids);
        }
        Self {
            files,
            by_path,
            file_ids,
            part_parents,
            top_level,
            by_name,
            by_id,
        }
    }
    fn file_id(&self, path: &str) -> String {
        self.by_path.get(path).map_or_else(
            || identity(&["file", path]),
            |&position| self.file_ids[position].clone(),
        )
    }
    fn named(&self, position: usize, name: &str) -> &[&'a Declaration] {
        self.by_name[position].get(name).map_or(&[], Vec::as_slice)
    }
    fn parents(&self, path: &str) -> &[usize] {
        self.part_parents.get(path).map_or(&[], Vec::as_slice)
    }
    fn candidates(
        &self,
        position: usize,
        library: &[usize],
        relation: &Relation,
        owner: Option<&Declaration>,
    ) -> Vec<&'a Declaration> {
        let file = &self.files[position];
        let (prefix, name) = relation
            .target
            .split_once('.')
            .map_or((None, relation.target.as_str()), |(prefix, name)| {
                (Some(prefix), name)
            });
        let callable = relation.kind == EdgeKind::Calls;
        let valid_kind = |d: &&Declaration| {
            if callable {
                matches!(d.kind, NodeKind::Function | NodeKind::Method)
            } else {
                matches!(
                    d.kind,
                    NodeKind::Class | NodeKind::Mixin | NodeKind::Enum | NodeKind::TypeAlias
                )
            }
        };
        if prefix.is_none() {
            let local: Vec<_> = self
                .named(position, name)
                .iter()
                .copied()
                .filter(valid_kind)
                .filter(|d| {
                    callable
                        && d.owner != self.file_ids[position]
                        && (d.owner == relation.from
                            || owner.is_some_and(|owner| d.owner == owner.owner))
                })
                .collect();
            if !local.is_empty() {
                return local;
            }
        }
        let mut visible = Vec::new();
        if prefix.is_none() {
            self.collect_library(&file.path, name, &mut HashSet::new(), &mut visible, false);
            visible.retain(valid_kind);
            if !visible.is_empty() {
                return visible;
            }
        }
        for directive in library
            .iter()
            .flat_map(|&scope| self.files[scope].directives.iter())
        {
            if directive.kind != EdgeKind::Imports
                || directive.prefix.as_deref() != prefix
                || !admits(directive, name)
            {
                continue;
            }
            if let Some(target) = &directive.target {
                self.collect_library(target, name, &mut HashSet::new(), &mut visible, true);
            }
        }
        visible.retain(valid_kind);
        visible.sort_by(|a, b| a.id.cmp(&b.id));
        visible.dedup_by(|a, b| a.id == b.id);
        visible
    }
    /// Files of the library containing `start`: the file, its parts, and their parents.
    fn library_files(&self, start: &str) -> Vec<usize> {
        let mut visited = HashSet::new();
        let mut queue = vec![start];
        let mut result = Vec::new();
        while let Some(path) = queue.pop() {
            if !visited.insert(path) {
                continue;
            }
            let Some(&position) = self.by_path.get(path) else {
                continue;
            };
            let file = &self.files[position];
            result.push(position);
            queue.extend(
                file.directives
                    .iter()
                    .filter(|d| d.kind == EdgeKind::Part)
                    .filter_map(|d| d.target.as_deref()),
            );
            queue.extend(
                self.parents(path)
                    .iter()
                    .map(|&parent| self.files[parent].path.as_str()),
            );
        }
        result
    }
    fn collect_library<'p>(
        &'p self,
        path: &'p str,
        name: &str,
        visited: &mut HashSet<&'p str>,
        result: &mut Vec<&'a Declaration>,
        imported: bool,
    ) {
        if !visited.insert(path) || (imported && name.starts_with('_')) {
            return;
        }
        let Some(&position) = self.by_path.get(path) else {
            return;
        };
        let file = &self.files[position];
        if let Some(owned) = self.top_level[position].get(name) {
            result.extend(owned.iter().copied());
        }
        // Parts belong to the declaring library, including its private declarations.
        for &parent in self.parents(path) {
            self.collect_library(&self.files[parent].path, name, visited, result, imported);
        }
        for directive in &file.directives {
            if !(directive.kind == EdgeKind::Part
                || (imported && directive.kind == EdgeKind::Exports))
                || !admits(directive, name)
            {
                continue;
            }
            if let Some(target) = &directive.target {
                self.collect_library(target, name, visited, result, imported);
            }
        }
    }
}
fn admits(directive: &Directive, name: &str) -> bool {
    !directive.conditional
        && directive
            .show
            .as_ref()
            .is_none_or(|values| values.iter().any(|value| value == name))
        && !directive.hide.iter().any(|value| value == name)
}
fn resolve_uri(file: &str, uri: &str, package: Option<&str>) -> Option<String> {
    let path = if let Some(uri) = uri.strip_prefix("package:") {
        let (name, path) = uri.split_once('/')?;
        if Some(name) != package {
            return None;
        }
        Path::new("lib").join(path)
    } else {
        if uri.contains(':') || uri.contains('\\') || uri.contains('$') || uri.starts_with('/') {
            return None;
        }
        Path::new(file).parent()?.join(uri)
    };
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(value) => parts.push(value.to_str()?),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }
    Some(parts.join("/"))
}
pub(super) fn edge(
    kind: EdgeKind,
    from: &str,
    to: &str,
    file: &ParsedFile,
    span: SourceSpan,
    evidence: EvidenceKind,
) -> GraphEdge {
    let id = identity(&[
        "edge",
        &format!("{kind:?}"),
        from,
        to,
        &span.start_byte.to_string(),
    ]);
    GraphEdge {
        id,
        kind,
        from: from.into(),
        to: to.into(),
        evidence,
        path: file.path.clone(),
        source_digest: file.digest.clone(),
        span,
    }
}
pub(super) fn diagnostic(
    kind: &str,
    path: &str,
    target: &str,
    span: SourceSpan,
    message: &str,
) -> GraphDiagnostic {
    GraphDiagnostic {
        kind: kind.into(),
        path: path.into(),
        target: target.into(),
        span,
        message: message.into(),
    }
}
