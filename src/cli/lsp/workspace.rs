// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod bindings;
mod rename;
pub(super) use rename::Prepared;
mod features;
use super::{
    document::Document,
    hints,
    symbols::{self, Definition, Module},
};
pub(super) use features::{TOKEN_TYPES, similar};
use lsp_types::{Position, Range, Uri};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};
use url::Url;

pub(super) fn path(uri: &Uri) -> Option<PathBuf> {
    let url = Url::parse(uri.as_str()).ok()?;
    if url.host_str().is_some() {
        return None;
    }
    let p = url.to_file_path().ok()?;
    Some(resolve_file(p))
}

// Unsaved buffers have no file to canonicalize. Resolve their directory so
// the path uses the same Windows verbatim prefix as roots and saved imports.
fn resolve_file(p: PathBuf) -> PathBuf {
    if let Ok(existing) = p.canonicalize() {
        return existing;
    }
    if let (Some(parent), Some(name)) = (p.parent(), p.file_name())
        && let Ok(dir) = parent.canonicalize()
    {
        return dir.join(name);
    }
    p
}

fn file_uri(p: &Path) -> Option<Uri> {
    Url::from_file_path(p).ok()?.as_str().parse().ok()
}

fn entry(path: &Path) -> bool {
    path.file_stem().is_some_and(|n| n == "ConfigForge") && symbols::frontend(path).is_some()
}

#[derive(Default)]
pub(super) struct Workspace {
    roots: Vec<PathBuf>,
    entries: Vec<PathBuf>,
    modules: BTreeMap<Uri, Module>,
    edges: BTreeMap<Uri, BTreeSet<Uri>>,
    dependents: BTreeMap<Uri, BTreeSet<Uri>>,
    missing: BTreeMap<Uri, Vec<String>>,
    dirty: BTreeSet<Uri>,
}

impl Workspace {
    pub(super) fn component(&self, uri: &Uri) -> BTreeSet<Uri> {
        let mut seen = BTreeSet::new();
        let mut todo = vec![uri.clone()];
        while let Some(next) = todo.pop() {
            if seen.insert(next.clone()) {
                for graph in [&self.edges, &self.dependents] {
                    if let Some(neighbors) = graph.get(&next) {
                        todo.extend(neighbors.iter().cloned());
                    }
                }
            }
        }
        seen
    }

    pub fn initialize(&mut self, params: &Value) {
        let folder_uris = params["workspaceFolders"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|folder| &folder["uri"]);
        let paths = |v: &Value| path(&serde_json::from_value(v.clone()).ok()?);
        self.roots = folder_uris.filter_map(paths).collect();
        if self.roots.is_empty() {
            self.roots.extend(paths(&params["rootUri"]));
        }
        self.roots
            .sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        self.entries = params["initializationOptions"]["projects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(paths)
            .filter(|p| self.root(p).is_some() && symbols::frontend(p).is_some())
            .collect();
        // Let clients pass worktree-relative paths without constructing file URIs in WASM.
        for name in params["initializationOptions"]["projectPaths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let relative = Path::new(name);
            if !relative.components().all(|part| {
                matches!(
                    part,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            }) || symbols::frontend(relative).is_none()
            {
                continue;
            }
            for root in &self.roots {
                let entry = resolve_file(root.join(relative));
                if entry.starts_with(root) {
                    self.entries.push(entry);
                }
            }
        }
        if self.entries.is_empty() {
            for root in &self.roots {
                for ext in ["toml", "yaml", "yml", "cfs"] {
                    self.entries.push(root.join(format!("ConfigForge.{ext}")));
                }
            }
        }
    }

    fn root(&self, p: &Path) -> Option<&Path> {
        self.roots
            .iter()
            .find(|root| p.starts_with(root))
            .map(PathBuf::as_path)
    }

    pub fn invalidate(&mut self, uri: &Uri) {
        self.modules.remove(uri);
        self.dirty.insert(uri.clone());
    }

    // Ordinary typing cannot change reachability unless the import list changes.
    pub fn edit(&mut self, uri: &Uri, doc: &Document) -> bool {
        let Some(previous) = self.modules.get_mut(uri) else {
            return false;
        };
        let p = path(uri).unwrap_or_default();
        let next = Module::parse(&p, &doc.text, doc.cfs);
        let imports_changed = previous.imports != next.imports;
        *previous = next;
        self.dirty.insert(uri.clone());
        imports_changed
    }

    pub fn watched(&mut self, uri: &Uri, docs: &HashMap<Uri, Document>) {
        if let Some(p) = path(uri)
            && let Some(key) = file_uri(&p)
            && !docs.contains_key(&key)
        {
            self.invalidate(&key);
        }
    }

    // Traverse reachable configuration files only. Reuse parsed modules across edits.
    pub fn refresh(&mut self, docs: &HashMap<Uri, Document>) {
        let open: BTreeMap<_, _> = docs
            .keys()
            .filter_map(|u| Some((path(u)?, u.clone())))
            .collect();
        let uri_for = |p: &Path| open.get(p).cloned().or_else(|| file_uri(p));
        let mut queue = Vec::new();
        for p in &self.entries {
            let resolved = resolve_file(p.clone());
            if self.root(&resolved) == self.root(p)
                && let Some(uri) = uri_for(&resolved)
            {
                queue.push((uri, resolved));
            }
        }
        for (uri, doc) in docs {
            let p = path(uri).unwrap_or_default();
            if doc.cfs || entry(&p) {
                queue.push((uri.clone(), p));
            }
        }
        let mut seen = BTreeSet::new();
        let mut edges = BTreeMap::new();
        let mut missing = BTreeMap::new();
        while let Some((uri, p)) = queue.pop() {
            if !seen.insert(uri.clone()) {
                continue;
            }
            if !self.modules.contains_key(&uri) {
                let module = if let Some(doc) = docs.get(&uri) {
                    Module::parse(&p, &doc.text, doc.cfs)
                } else {
                    if !p.is_file() {
                        continue;
                    }
                    let Ok(text) = fs::read_to_string(&p) else {
                        continue;
                    };
                    Module::parse(&p, &text, false)
                };
                self.modules.insert(uri.clone(), module);
                self.dirty.insert(uri.clone());
            }
            let mut deps = BTreeSet::new();
            let mut errors = vec![];
            for import in &self.modules[&uri].imports {
                let target = p.parent().and_then(|parent| {
                    if import.is_absolute() || symbols::frontend(import).is_none() {
                        return None;
                    }
                    let candidate = parent.join(import);
                    let dest = resolve_file(candidate);
                    if !self.roots.is_empty()
                        && (self.root(&p).is_none() || self.root(&dest) != self.root(&p))
                    {
                        return None;
                    }
                    if !open.contains_key(&dest) && !dest.is_file() {
                        return None;
                    }
                    Some((uri_for(&dest)?, dest))
                });
                if let Some((key, dest)) = target {
                    if key != uri && deps.insert(key.clone()) {
                        queue.push((key, dest));
                    }
                } else {
                    errors.push(import.display().to_string());
                }
            }
            if self.edges.get(&uri) != Some(&deps) || self.missing.get(&uri) != Some(&errors) {
                self.dirty.insert(uri.clone());
            }
            edges.insert(uri.clone(), deps);
            missing.insert(uri, errors);
        }
        self.modules.retain(|u, _| seen.contains(u));
        // Removing an edge can split a project-wide search path scope.
        for (file, old) in &self.edges {
            if edges.get(file) != Some(old) {
                self.dirty.extend(old.iter().cloned());
            }
        }
        self.dependents.clear();
        for (owner, deps) in &edges {
            for dependency in deps {
                self.dependents
                    .entry(dependency.clone())
                    .or_default()
                    .insert(owner.clone());
            }
        }
        self.edges = edges;
        self.missing = missing;
    }

    pub fn affected(&mut self) -> BTreeSet<Uri> {
        let changed = std::mem::take(&mut self.dirty);
        let mut affected = BTreeSet::new();
        for uri in changed {
            if !affected.contains(&uri) {
                affected.extend(self.component(&uri));
            }
        }
        affected
    }

    pub fn get(&self, uri: &Uri) -> Option<&Module> {
        self.modules.get(uri)
    }

    fn visible<'a>(&'a self, uri: &'a Uri) -> impl Iterator<Item = (&'a Uri, &'a Definition)> {
        std::iter::once(uri)
            .chain(self.edges.get(uri).into_iter().flatten())
            .flat_map(|owner| {
                self.modules
                    .get(owner)
                    .into_iter()
                    .flat_map(move |m| m.definitions.iter().map(move |d| (owner, d)))
            })
    }

    fn resolve<'a>(&'a self, uri: &'a Uri, name: &str) -> Option<(&'a Uri, &'a Definition)> {
        let mut binding = None;
        for owner in std::iter::once(uri).chain(self.edges.get(uri).into_iter().flatten()) {
            if let Some(m) = self.get(owner)
                && let Some(index) = m.by_name.get(name)
            {
                if binding.is_some() {
                    return None;
                }
                binding = Some((owner, &m.definitions[(*index)?]));
            }
        }
        binding
    }

    pub fn navigation(&self, method: &str, uri: &Uri, p: Position, include: bool) -> Option<Value> {
        let Some(name) = self.get(uri)?.name_at(p) else {
            return self.member_navigation(method, uri, p, include);
        };
        let (owner, d) = self.resolve(uri, name)?;
        let location = json!({"uri":owner,"range":d.range});
        Some(match method {
            "textDocument/definition" => location,
            "textDocument/hover" => json!({"contents":{"kind":"plaintext","value":d.description}}),
            _ => {
                let mut locations = vec![];
                if include {
                    locations.push(location);
                }
                for source in
                    std::iter::once(owner).chain(self.dependents.get(owner).into_iter().flatten())
                {
                    let m = &self.modules[source];
                    if self
                        .resolve(source, name)
                        .is_some_and(|(target, _)| target == owner)
                    {
                        for usage in m.usages.iter().filter(|u| u.name == name) {
                            locations.push(json!({"uri":source,"range":usage.range}));
                        }
                    }
                }
                Value::Array(locations)
            }
        })
    }

    pub fn completion(&self, uri: &Uri, doc: &Document, offset: usize) -> Value {
        let probe = path(uri).and_then(|p| symbols::probe(&p, &doc.text, offset, doc.cfs));
        if let Some(probe) = &probe
            && probe.member
        {
            return self.member_items(uri, probe);
        }
        let mut names = BTreeSet::new();
        let mut ambiguous = BTreeSet::new();
        for (_, d) in self.visible(uri) {
            if !names.insert(d.name.clone()) {
                ambiguous.insert(&d.name);
            }
        }
        for name in ambiguous {
            names.remove(name);
        }
        if doc.cfs {
            if self.modules[uri].invalid {
                names.extend(doc.names.iter().cloned());
            }
            hints::complete(&doc.text[..offset], &names.into_iter().collect::<Vec<_>>())
        } else if let Some(probe) = probe {
            if self.modules[uri].invalid {
                names.extend(probe.module.definitions.into_iter().map(|d| d.name));
            }
            let mut items = hints::types(&names.into_iter().collect::<Vec<_>>(), false, false);
            if (!probe.open.is_empty() || !probe.close.is_empty())
                && let Some(list) = items.as_array_mut()
            {
                for item in list {
                    if let Some(label) = item["label"].as_str() {
                        item["insertText"] = json!(format!("{}{label}{}", probe.open, probe.close));
                    }
                }
            }
            items
        } else {
            Value::Null
        }
    }

    pub fn diagnostics(&self, uri: &Uri) -> Vec<Value> {
        let m = &self.modules[uri];
        let mut results = m.diagnostics.clone();
        let mut report = |range: Range, message: String| {
            results.push(json!({
                "source":"ConfigForge","severity":1,"range":range,"message":message
            }))
        };
        for import in &self.missing[uri] {
            report(
                Range::default(),
                format!("Cannot load import '{import}' within this workspace"),
            );
        }
        if !m.invalid {
            for d in &m.definitions {
                if self.resolve(uri, &d.name).is_none() {
                    report(d.range, format!("Duplicate type '{}'", d.name));
                }
            }
            for u in &m.usages {
                if self.resolve(uri, &u.name).is_none() {
                    let reason = if self.visible(uri).any(|(_, d)| d.name == u.name) {
                        "Ambiguous"
                    } else {
                        "Unknown or not directly imported"
                    };
                    report(u.range, format!("{reason} type '{}'", u.name));
                }
            }
            for finding in self.asset_checks(uri, None) {
                report(finding.range, finding.message);
            }
            for check in self.member_checks(uri, None) {
                if let Some(reason) = &check.issue {
                    report(
                        check.range,
                        format!("{} {} '{}'", reason.message, check.label(), check.name),
                    );
                }
            }
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsaved_file_keeps_its_workspace_path_when_saved() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let file = root.join("New project.cfs");
        let uri = file_uri(&file).unwrap();
        let unsaved = path(&uri).unwrap();
        assert_eq!(unsaved.parent(), Some(root.as_path()));
        fs::write(&file, "").unwrap();
        assert_eq!(path(&uri).unwrap(), unsaved);
    }

    #[test]
    fn watched_files_refresh_only_affected_bindings_and_match_fresh_index() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let child = root.join("Types.yaml");
        fs::write(&child, "enums: {State: [Ready]}").unwrap();
        let main = file_uri(&root.join("ConfigForge.cfs")).unwrap();
        let unrelated = file_uri(&root.join("Other.cfs")).unwrap();
        let docs = HashMap::from([
            (
                main.clone(),
                Document::new(
                    "import \"Types.yaml\"; struct Test { value: State; }".into(),
                    1,
                    true,
                ),
            ),
            (
                unrelated.clone(),
                Document::new("enum State { Other }".into(), 1, true),
            ),
        ]);
        let mut ws = Workspace::default();
        ws.refresh(&docs);
        assert!(ws.diagnostics(&main).is_empty());
        ws.affected();
        for content in [
            Some("enums: {Mode: [Busy]}"),
            None,
            Some("enums: {State: [New]}"),
        ] {
            if let Some(text) = content {
                fs::write(&child, text).unwrap();
            } else {
                fs::remove_file(&child).unwrap();
            }
            ws.watched(&file_uri(&child).unwrap(), &docs);
            ws.refresh(&docs);
            let affected = ws.affected();
            assert!(affected.contains(&main));
            assert!(!affected.contains(&unrelated));
            let mut fresh = Workspace::default();
            fresh.refresh(&docs);
            assert_eq!(ws.diagnostics(&main), fresh.diagnostics(&main));
            assert_eq!(
                ws.resolve(&main, "State").is_some(),
                content.is_some_and(|s| s.contains("State"))
            );
        }
    }
}
