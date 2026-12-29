// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use super::ProjectConfig;
use crate::{ConfigForgeError, MetaModel, Result};

pub(crate) struct Module {
    pub path: PathBuf,
    pub imports: Vec<usize>,
    pub config: ProjectConfig,
}

/// Node IDs are discovery order. Neither symbol visibility nor declaration
/// order depends on whether a file happened to be parsed earlier.
#[derive(Default)]
pub(crate) struct ModuleGraph {
    pub nodes: Vec<Module>,
    ids: BTreeMap<PathBuf, usize>,
    completed: Vec<usize>,
}

impl ModuleGraph {
    pub fn discover(
        &mut self,
        path: &Path,
        read: &impl Fn(&Path) -> Result<ProjectConfig>,
        restricted: bool,
    ) -> Result<usize> {
        let mut chain = Vec::new();
        self.visit(path, read, restricted, &mut chain)
            .map_err(|err| {
                if chain.len() < 2 {
                    return err;
                }
                let route = chain
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" -> ");
                let mut diagnostics = err.diagnostics();
                for d in &mut diagnostics {
                    d.message = format!("Import chain {route}: {}", d.message);
                }
                ConfigForgeError::ValidationReport(crate::DiagnosticReport { diagnostics })
            })
    }

    fn visit(
        &mut self,
        path: &Path,
        read: &impl Fn(&Path) -> Result<ProjectConfig>,
        restricted: bool,
        chain: &mut Vec<PathBuf>,
    ) -> Result<usize> {
        chain.push(path.to_owned());
        let path = fs::canonicalize(path).map_err(|source| ConfigForgeError::ReadFile {
            path: path.to_owned(),
            source,
        })?;
        if restricted && chain.len() > 1 && !path.starts_with(chain[0].parent().unwrap()) {
            return Err(super::invalid(
                Some(&path),
                "import outside project directory".into(),
            ));
        }
        if let Some(&id) = self.ids.get(&path) {
            chain.pop();
            return Ok(id);
        }
        let mut config = read(&path)?;
        let imports = std::mem::take(&mut config.imports);
        let id = self.nodes.len();
        self.ids.insert(path.clone(), id);
        self.nodes.push(Module {
            path: path.clone(),
            imports: Vec::new(),
            config,
        });
        let base = path.parent().unwrap_or(Path::new("."));
        *chain.last_mut().unwrap() = path.clone();
        for import in imports {
            if restricted
                && (import.has_root()
                    || matches!(
                        import.components().next(),
                        Some(std::path::Component::Prefix(_))
                    ))
            {
                chain.push(import.clone());
                return Err(super::invalid(
                    Some(&import),
                    "expected relative import within project directory".into(),
                ));
            }
            let child = self.visit(&base.join(import), read, restricted, chain)?;
            self.nodes[id].imports.push(child);
        }
        chain.pop();
        self.completed.push(id);
        Ok(id)
    }

    /// Reserve explicit slots first. Only previously unlisted dependencies
    /// are appended in breadth-first order. A project root keeps its inline
    /// declarations last, even if a child imports the root.
    fn declaration_order(&self, roots: &[usize], entry: Option<usize>) -> Vec<usize> {
        let mut seen = vec![false; self.nodes.len()];
        if let Some(id) = entry {
            seen[id] = true;
        }
        let mut order = Vec::new();
        let mut enqueue = |ids: &[usize], out: &mut Vec<usize>| {
            for &id in ids {
                if !std::mem::replace(&mut seen[id], true) {
                    out.push(id)
                }
            }
        };
        enqueue(roots, &mut order);
        let mut i = 0;
        while i < order.len() {
            enqueue(&self.nodes[order[i]].imports, &mut order);
            i += 1;
        }
        order.extend(entry);
        order
    }

    /// Validate before erasing module boundaries. The declaration stream
    /// and project settings stream use separate orders, even for a cycle.
    pub fn resolve(
        mut self,
        roots: &[usize],
        entry: Option<usize>,
    ) -> Result<(MetaModel, Vec<ProjectConfig>)> {
        super::visibility::check(&self.nodes)?;
        let mut meta = MetaModel::default();
        for id in self.declaration_order(roots, entry) {
            let config = &mut self.nodes[id].config;
            for (key, locations) in std::mem::take(&mut config.declaration_sources) {
                meta.declaration_sources
                    .entry(key)
                    .or_default()
                    .extend(locations);
            }
            meta.enums.append(&mut config.enums);
            meta.structs.append(&mut config.structs);
            meta.tables.append(&mut config.tables);
            meta.asset_kinds.append(&mut config.asset_kinds);
        }
        let settings = self
            .completed
            .into_iter()
            .map(|id| std::mem::take(&mut self.nodes[id].config))
            .collect();
        Ok((meta, settings))
    }
}
