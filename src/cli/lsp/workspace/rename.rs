// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod bindings;
use super::super::members::Space;
use super::{Document, Module, Workspace, path};
use crate::{PrimitiveFieldType, frontend::cfs_identifier};
use bindings::Bindings;
use lsp_types::{Position, Range, Uri};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
};

#[derive(PartialEq)]
pub(in crate::cli::lsp) struct Prepared {
    origin: Uri,
    pub(in crate::cli::lsp) range: Range,
    pub(in crate::cli::lsp) name: String,
    space: Space,
    ranges: BTreeMap<Uri, Vec<Range>>,
    snapshot: Vec<(Uri, Option<i32>, [u8; 32])>,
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

    pub(in crate::cli::lsp) fn prepare(
        &self,
        uri: &Uri,
        p: Position,
        docs: &HashMap<Uri, Document>,
    ) -> Option<Prepared> {
        let mut snapshot = vec![];
        for file in self.component(uri) {
            let m = self.get(&file)?;
            if m.invalid || m.incomplete_ranges || !self.missing.get(&file)?.is_empty() {
                return None;
            }
            let version = docs.get(&file).map(|d| d.version);
            snapshot.push((file, version, m.digest));
        }
        let bindings = Bindings::collect(
            &snapshot
                .iter()
                .map(|(file, _, _)| (file, &self.modules[file]))
                .collect(),
        );
        let site = bindings.at(uri, p)?;
        Some(Prepared {
            origin: uri.clone(),
            range: site.range?,
            name: site.name.clone(),
            space: site.space.clone(),
            ranges: bindings.ranges(self, &site.space, &site.name)?,
            snapshot,
        })
    }

    pub(in crate::cli::lsp) fn rename(
        &self,
        uri: &Uri,
        p: Position,
        new: &str,
        docs: &HashMap<Uri, Document>,
        prior: Option<&Prepared>,
    ) -> Result<Value, &'static str> {
        let current = self
            .prepare(uri, p, docs)
            .ok_or("Cannot prove a unique binding in this import graph")?;
        if let Some(old) = prior
            && &old.origin == uri
            && old != &current
        {
            return Err("The project changed after prepareRename. Retry the rename.");
        }
        if !cfs_identifier(new)
            || matches!(new, "true" | "false" | "null")
            || (current.space == Space::Type
                && (PrimitiveFieldType::parse(new).is_some()
                    || matches!(new, "MetaModel" | "LinkedMetaModel")))
        {
            return Err("Choose a non-reserved ConfigForge identifier");
        }
        let old = &current.name;
        if old == new {
            return Ok(json!({"documentChanges":[]}));
        }
        let mut changes = vec![];
        let mut previews = BTreeMap::new();
        let mut modules = current
            .snapshot
            .iter()
            .map(|(file, _, _)| (file, &self.modules[file]))
            .collect::<BTreeMap<_, _>>();
        if Bindings::collect(&modules).conflicts(&current.space, old, new) {
            return Err("This name conflicts with an existing declaration or reference");
        }
        for (file, version, digest) in &current.snapshot {
            let file_path = path(file).unwrap_or_default();
            let disk;
            let text = if let Some(d) = docs.get(file) {
                d.text.as_str()
            } else {
                disk =
                    fs::read_to_string(&file_path).map_err(|_| "Cannot read indexed document")?;
                if <[u8; 32]>::from(Sha256::digest(disk.as_bytes())) != *digest {
                    return Err(
                        "An indexed file changed on disk. Refresh the workspace before renaming.",
                    );
                }
                disk.as_str()
            };
            let Some(ranges) = current.ranges.get(file) else {
                continue;
            };
            // Copy unchanged text once, advancing UTF-16 and byte cursors together.
            let mut preview = String::with_capacity(text.len());
            let mut edits = vec![];
            let mut cursor = 0;
            let mut pos = Position::default();
            for r in ranges {
                let before = cursor;
                while pos < r.start {
                    let ch = text[cursor..].chars().next().ok_or("Stale schema offset")?;
                    cursor += ch.len_utf8();
                    if ch == '\n' {
                        pos = Position::new(pos.line + 1, 0);
                    } else {
                        pos.character += ch.len_utf16() as u32;
                    }
                }
                if pos != r.start
                    || !text[cursor..].starts_with(old.as_str())
                    || r.end
                        != Position::new(
                            pos.line,
                            pos.character + old.encode_utf16().count() as u32,
                        )
                {
                    return Err("Stale schema reference");
                }
                preview.push_str(&text[before..cursor]);
                preview.push_str(new);
                cursor += old.len();
                pos = r.end;
                edits.push(json!({"range":r,"newText":new}));
            }
            preview.push_str(&text[cursor..]);
            // A valid identifier may be reinterpreted as a scalar by another frontend.
            let cfs = docs.get(file).is_some_and(|d| d.cfs);
            let checked = Module::parse(&file_path, &preview, cfs);
            if checked.invalid || checked.incomplete_ranges {
                return Err("The new name does not preserve bindings in every format");
            }
            previews.insert(file, checked);
            changes.push(json!({"textDocument":{"uri":file,"version":version},"edits":edits}));
        }
        modules.extend(previews.iter().map(|(&file, m)| (file, m)));
        let after = Bindings::collect(&modules);
        let ranges = after
            .ranges(self, &current.space, new)
            .ok_or("Ambiguous binding after rename")?;
        if ranges.len() != current.ranges.len()
            || ranges
                .iter()
                .any(|(file, rs)| current.ranges.get(file).map(Vec::len) != Some(rs.len()))
        {
            return Err("The new name does not preserve bindings in every format");
        }
        Ok(json!({"documentChanges":changes}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_stale_disk_edits_without_waiting_for_watch_event() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let child = root.join("Types.yml");
        fs::write(&child, "enums: {State: [Idle]}").unwrap();
        let uri = super::super::file_uri(&root.join("ConfigForge.cfs")).unwrap();
        let text = "import \"Types.yml\";\nstruct Foo { mode: State; }";
        let docs = HashMap::from([(uri.clone(), Document::new(text.into(), 1, true))]);
        let mut ws = Workspace::default();
        ws.refresh(&docs);
        let position = Position::new(1, 20);
        let before = ws.prepare(&uri, position, &docs).unwrap();
        fs::write(&child, "# edit\nenums: {State: [Idle]}").unwrap();
        let result = ws.rename(&uri, position, "Mode", &docs, Some(&before));
        assert!(result.unwrap_err().contains("changed on disk"));
    }
}
