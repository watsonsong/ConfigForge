// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::path::{Component, Path, PathBuf};

pub(crate) fn lexical_normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match normalized.components().next_back() {
                Some(Component::Normal(_)) => {
                    normalized.pop();
                }
                Some(Component::ParentDir) | None => {
                    if !path.has_root() {
                        normalized.push(component.as_os_str());
                    }
                }
                Some(Component::Prefix(_)) | Some(Component::RootDir) | Some(Component::CurDir) => {
                }
            },
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }
    normalized
}

pub(crate) fn path_is_within_root(path: &Path, root: &Path) -> bool {
    path == root || path.starts_with(root)
}

pub(crate) fn filesystem_path_is_within_root(path: &Path, root: &Path) -> bool {
    let root_key = filesystem_aware_path_key(root).unwrap_or_else(|| root.to_path_buf());
    let path_key = filesystem_aware_path_key(path).unwrap_or_else(|| path.to_path_buf());
    path_is_within_root(&path_key, &root_key)
}

pub(crate) fn filesystem_aware_path_key(path: &Path) -> Option<PathBuf> {
    let mut suffix = Vec::new();
    let mut ancestor = path;
    let mut key = loop {
        // On Windows an existence check before canonicalizing an existing
        // input opens the same path twice. Keep the cheaper Unix stat for
        // missing directory trees.
        #[cfg(windows)]
        match ancestor.canonicalize() {
            Ok(path) => break path,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) if !ancestor.exists() => {}
            Err(_) => return None,
        }
        #[cfg(not(windows))]
        if ancestor.exists() {
            break ancestor.canonicalize().ok()?;
        }
        suffix.push(ancestor.file_name()?.to_owned());
        ancestor = ancestor.parent()?;
    };
    for component in suffix.iter().rev() {
        key.push(component);
    }
    Some(lexical_normalize_path(&key))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    #[test]
    fn lexical_normalize_path_collapses_current_and_parent_components() {
        assert_eq!(
            lexical_normalize_path(Path::new("out/./data/sub/../items.json")),
            PathBuf::from("out/data/items.json")
        );
    }

    #[test]
    fn lexical_normalize_path_preserves_leading_parent_components() {
        assert_eq!(
            lexical_normalize_path(Path::new("../../data/../meta")),
            PathBuf::from("../../meta")
        );
    }

    #[test]
    fn lexical_normalize_path_keeps_absolute_root_when_parent_escapes() {
        assert_eq!(
            lexical_normalize_path(Path::new("/../tmp/./data/..")),
            PathBuf::from("/tmp")
        );
    }
}
