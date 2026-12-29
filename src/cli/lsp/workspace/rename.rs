// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Document, Module, Workspace, path};
use crate::{PrimitiveFieldType, frontend::cfs_identifier};
use lsp_types::{Position, Range, Uri};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
};

#[derive(PartialEq)]
pub(in crate::cli::lsp) struct Prepared {
    origin: Uri,
    pub(in crate::cli::lsp) range: Range,
    pub(in crate::cli::lsp) name: String,
    owner: Uri,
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
        let module = self.get(uri)?;
        let name = module.name_at(p)?;
        let (owner, _) = self.resolve(uri, name)?;
        let mut snapshot = vec![];
        for file in self.component(owner) {
            let m = self.get(&file)?;
            if m.invalid || m.incomplete_ranges || !self.missing.get(&file)?.is_empty() {
                return None;
            }
            if (m.by_name.contains_key(name) || m.usages.iter().any(|u| u.name == name))
                && !self
                    .resolve(&file, name)
                    .is_some_and(|(target, _)| target == owner)
            {
                return None;
            }
            let version = docs.get(&file).map(|d| d.version);
            snapshot.push((file, version, m.digest));
        }
        Some(Prepared {
            origin: uri.clone(),
            range: module.range_at(p)?,
            name: name.into(),
            owner: owner.clone(),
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
            .ok_or("Cannot prove a unique type binding in this import graph")?;
        if let Some(old) = prior
            && &old.origin == uri
            && old != &current
        {
            return Err("The project changed after prepareRename. Retry the rename.");
        }
        if !cfs_identifier(new)
            || PrimitiveFieldType::parse(new).is_some()
            || matches!(
                new,
                "MetaModel" | "LinkedMetaModel" | "true" | "false" | "null"
            )
        {
            return Err("Choose a non-reserved ConfigForge type identifier");
        }
        let old = &current.name;
        if old == new {
            return Ok(json!({"documentChanges":[]}));
        }
        let mut changes = vec![];
        for (file, version, digest) in &current.snapshot {
            let m = &self.modules[file];
            if m.by_name.contains_key(new) || m.usages.iter().any(|u| u.name == new) {
                return Err("This name conflicts with an existing declaration or reference");
            }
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
            let mut ranges = vec![];
            if file == &current.owner {
                ranges.push(m.definitions[m.by_name[old].ok_or("Ambiguous declaration")?].range);
            }
            ranges.extend(m.usages.iter().filter(|u| &u.name == old).map(|u| u.range));
            if ranges.is_empty() {
                continue;
            }
            ranges.sort_by_key(|r| r.start);
            // Copy unchanged text once, advancing UTF-16 and byte cursors together.
            let mut preview = String::with_capacity(text.len());
            let mut edits = vec![];
            let mut cursor = 0;
            let mut pos = Position::default();
            for r in ranges {
                let before = cursor;
                while pos < r.start {
                    let ch = text[cursor..].chars().next().ok_or("Stale type offset")?;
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
                    return Err("Stale type reference");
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
            let count = checked.definitions.iter().filter(|d| d.name == new).count()
                + checked.usages.iter().filter(|u| u.name == new).count();
            if checked.invalid || checked.incomplete_ranges || count != edits.len() {
                return Err("The new name does not preserve type bindings in every format");
            }
            changes.push(json!({"textDocument":{"uri":file,"version":version},"edits":edits}));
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
