// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Read-only editor suggestions. Never rename a file or create a sidecar.
use super::AssetResolver;
use crate::{Diagnostic, TargetTags};
use std::{fs, path::Path};

impl AssetResolver {
    pub(crate) fn advise(
        &self,
        d: &mut Diagnostic,
        tags: &TargetTags,
        similar: fn(&str, &str) -> bool,
    ) {
        let Some(raw) = d.context.get("asset_input").cloned() else {
            return;
        };
        let Some(kind) = d
            .context
            .get("asset_kind")
            .and_then(|name| self.effective_kind(name))
        else {
            return;
        };
        let Ok(resolved) = self.resolve_with_kind(kind, &raw) else {
            return;
        };
        let path = &resolved.resolved_filesystem_path;
        d.context
            .insert("asset_file".into(), path.display().to_string());
        // Only replace directly represented relative paths. Inverting a mount,
        // wrapper or auto-completed object name would require guessing.
        let relative = &resolved.search_path_relative_path;
        if relative.to_str() != Some(raw.as_str()) {
            return;
        }
        let Some(search) = self.search_paths.get(&resolved.search_path_id) else {
            return;
        };
        let Some(candidate) = spelling(&search.root, relative, similar) else {
            return;
        };
        if candidate == raw {
            return;
        }
        if let Ok(fixed) = self.resolve_for_target(&kind.name, &candidate, tags)
            && fixed.resolved_filesystem_path.is_file()
        {
            d.context.insert("replacement".into(), candidate);
        }
    }
}

fn spelling(root: &Path, relative: &Path, similar: fn(&str, &str) -> bool) -> Option<String> {
    let mut dir = root.to_owned();
    let mut corrected = Vec::new();
    let mut parts = relative.iter().peekable();
    while let Some(part) = parts.next() {
        let expected = part.to_str()?;
        let leaf = parts.peek().is_none();
        let mut near = vec![];
        let mut case = vec![];
        let mut exact = false;
        for (i, entry) in fs::read_dir(&dir).ok()?.enumerate() {
            if i >= 4096 {
                return None;
            }
            let entry = entry.ok()?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name == expected {
                exact = true;
                break;
            }
            if name.eq_ignore_ascii_case(expected) {
                case.push(name)
            } else if leaf && similar(expected, &name) && entry.file_type().ok()?.is_file() {
                near.push(name)
            }
        }
        let chosen = if exact {
            expected.to_owned()
        } else if case.len() == 1 {
            case.pop()?
        } else if case.is_empty() && near.len() == 1 {
            near.pop()?
        } else {
            return None;
        };
        dir.push(&chosen);
        if dir.symlink_metadata().ok()?.file_type().is_symlink() {
            return None;
        }
        corrected.push(chosen);
    }
    Some(corrected.join("/"))
}
