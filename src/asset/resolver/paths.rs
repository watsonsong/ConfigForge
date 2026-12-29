// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::AssetResolver;
use super::errors::{asset_error, asset_kind_error};
use crate::Result;
use crate::asset::model::{AssetCandidate, AssetSearchPath, EffectiveAssetKind, ResolvedAssetRef};
use crate::meta::{AssetExtensionPolicy, AssetInputKind, AssetPathStyle};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

impl EffectiveAssetKind {
    /// Check a schema literal without enumerating or probing filesystem candidates.
    pub(crate) fn check_literal(&self, raw: &str, mounts: &[&str]) -> Result<()> {
        let input = strip_asset_wrappers(raw.trim(), &self.strip_wrappers);
        let mounted = match self.path_style {
            AssetPathStyle::Relative => None,
            AssetPathStyle::Mounted => Some(input.as_str()),
            AssetPathStyle::MountedObject => match split_mounted_object(&input, self) {
                Some((package, _)) => Some(package),
                None if self.allow_auto_complete => None,
                None => {
                    return Err(asset_kind_error(
                        self,
                        format!(
                            "asset kind `{}` requires a mounted object reference",
                            self.name
                        ),
                        raw,
                        "mounted object reference",
                        "Use a package and object name.",
                    ));
                }
            },
        };
        let relative = if let Some(path) = mounted {
            let Some(rest) = mounts
                .iter()
                .find_map(|mount| strip_mount_prefix(path, mount))
            else {
                return Err(asset_kind_error(
                    self,
                    format!(
                        "asset kind `{}` input `{raw}` does not match any configured mount",
                        self.name
                    ),
                    raw,
                    "configured mount",
                    "Check the mount prefix.",
                ));
            };
            rest
        } else {
            input.as_str()
        };
        let path = asset_relative_path(relative)?;
        let candidates = candidate_relative_paths(self, &path)?;
        // A filesystem lookup is needed to choose among several expansions.
        // Only check naming and prefix rules for an unambiguous logical path.
        let [candidate] = candidates.as_slice() else {
            return Ok(());
        };
        if self.path_style != AssetPathStyle::Relative || self.base_dirs.len() > 1 {
            return Ok(());
        }
        let relative = if let Some(base) = self.base_dirs.first() {
            asset_relative_path(base)?.join(candidate)
        } else {
            candidate.clone()
        };
        let logical_ref = path_to_asset_string(&relative);
        let reference = ResolvedAssetRef {
            raw_input: raw.to_owned(),
            canonical_export_ref: logical_ref.clone(),
            logical_ref,
            search_path_id: String::new(),
            search_path_relative_path: relative,
            resolved_filesystem_path: PathBuf::new(),
            object_name: None,
            completion_applied: false,
        };
        super::rules::Patterns::new(std::iter::once(self)).validate_logical(
            self,
            &reference,
            &crate::meta::TargetTags::empty(),
        )
    }
}

impl AssetResolver {
    pub(super) fn resolve_with_kind(
        &self,
        kind: &EffectiveAssetKind,
        raw_input: &str,
    ) -> Result<ResolvedAssetRef> {
        if !matches!(kind.input, AssetInputKind::Path | AssetInputKind::String) {
            return Err(asset_error(
                format!("asset kind `{}` uses unsupported input mode", kind.name),
                format!("{:?}", kind.input),
                "path or string input mode",
                "Use path/string asset input for resolver-backed asset references.",
            ));
        }
        let stripped_input = strip_asset_wrappers(raw_input.trim(), &kind.strip_wrappers);
        match kind.path_style {
            AssetPathStyle::Relative => self.resolve_relative(kind, raw_input, &stripped_input),
            AssetPathStyle::Mounted => self.resolve_mounted(kind, raw_input, &stripped_input),
            AssetPathStyle::MountedObject => {
                self.resolve_mounted_object(kind, raw_input, &stripped_input)
            }
        }
    }

    fn resolve_relative(
        &self,
        kind: &EffectiveAssetKind,
        raw_input: &str,
        stripped_input: &str,
    ) -> Result<ResolvedAssetRef> {
        let relative_input = asset_relative_path(stripped_input)?;
        let candidates = self.generate_candidates(kind, &relative_input)?;
        let candidate = select_unique_candidate(&kind.name, stripped_input, candidates)?;
        let logical_ref = path_to_asset_string(&candidate.search_path_relative_path);
        Ok(ResolvedAssetRef {
            raw_input: raw_input.to_owned(),
            canonical_export_ref: logical_ref.clone(),
            logical_ref,
            search_path_id: candidate.search_path_id,
            search_path_relative_path: candidate.search_path_relative_path,
            resolved_filesystem_path: candidate.resolved_filesystem_path,
            object_name: None,
            completion_applied: false,
        })
    }

    fn resolve_mounted(
        &self,
        kind: &EffectiveAssetKind,
        raw_input: &str,
        stripped_input: &str,
    ) -> Result<ResolvedAssetRef> {
        let (search_path, relative_input) = self.mounted_relative(kind, stripped_input)?;
        let candidates =
            self.generate_candidates_for_search_path(kind, search_path, &relative_input)?;
        let candidate = select_unique_candidate(&kind.name, stripped_input, candidates)?;
        let logical_ref = mounted_ref(search_path, &candidate.search_path_relative_path);
        Ok(ResolvedAssetRef {
            raw_input: raw_input.to_owned(),
            canonical_export_ref: logical_ref.clone(),
            logical_ref,
            search_path_id: candidate.search_path_id,
            search_path_relative_path: candidate.search_path_relative_path,
            resolved_filesystem_path: candidate.resolved_filesystem_path,
            object_name: None,
            completion_applied: false,
        })
    }

    fn resolve_mounted_object(
        &self,
        kind: &EffectiveAssetKind,
        raw_input: &str,
        stripped_input: &str,
    ) -> Result<ResolvedAssetRef> {
        if let Some((package_ref, object_name)) = split_mounted_object(stripped_input, kind) {
            let (search_path, relative_input) = self.mounted_relative(kind, package_ref)?;
            let candidates =
                self.generate_candidates_for_search_path(kind, search_path, &relative_input)?;
            let candidate = select_unique_candidate(&kind.name, stripped_input, candidates)?;
            let canonical_export_ref = mounted_object_ref(
                search_path,
                &without_extension(&candidate.search_path_relative_path),
                object_name,
                &kind.object_separator,
            );
            Ok(ResolvedAssetRef {
                raw_input: raw_input.to_owned(),
                canonical_export_ref: canonical_export_ref.clone(),
                logical_ref: canonical_export_ref,
                search_path_id: candidate.search_path_id,
                search_path_relative_path: candidate.search_path_relative_path,
                resolved_filesystem_path: candidate.resolved_filesystem_path,
                object_name: Some(object_name.to_owned()),
                completion_applied: stripped_input != raw_input.trim(),
            })
        } else {
            if !kind.allow_auto_complete {
                return Err(asset_kind_error(
                    kind,
                    format!(
                        "asset kind `{}` requires a mounted object ref, but `{stripped_input}` is not one",
                        kind.name
                    ),
                    stripped_input,
                    "mounted object ref",
                    "Use the configured mounted object reference format or enable auto-completion.",
                ));
            }
            let relative_input = asset_relative_path(stripped_input)?;
            let candidates = self.generate_candidates(kind, &relative_input)?;
            let candidate = select_unique_candidate(&kind.name, stripped_input, candidates)?;
            let package_relative = without_extension(&candidate.search_path_relative_path);
            let stem = package_relative
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    asset_kind_error(
                        kind,
                        format!(
                            "asset kind `{}` cannot derive object name for `{stripped_input}`",
                            kind.name
                        ),
                        stripped_input,
                        "path with file stem",
                        "Use an asset path that contains a file name stem.",
                    )
                })?;
            let object_name = render_object_name(kind.object_name.as_deref(), stem);
            let search_path = self.search_path(&candidate.search_path_id)?;
            let canonical_export_ref = mounted_object_ref(
                search_path,
                &package_relative,
                &object_name,
                &kind.object_separator,
            );
            Ok(ResolvedAssetRef {
                raw_input: raw_input.to_owned(),
                canonical_export_ref: canonical_export_ref.clone(),
                logical_ref: canonical_export_ref,
                search_path_id: candidate.search_path_id,
                search_path_relative_path: candidate.search_path_relative_path,
                resolved_filesystem_path: candidate.resolved_filesystem_path,
                object_name: Some(object_name),
                completion_applied: true,
            })
        }
    }

    fn mounted_relative<'a>(
        &'a self,
        kind: &EffectiveAssetKind,
        input: &str,
    ) -> Result<(&'a AssetSearchPath, PathBuf)> {
        for search_path in self.search_paths_for_kind(kind)? {
            let Some(mount) = search_path.mount.as_deref() else {
                continue;
            };
            if let Some(relative) = strip_mount_prefix(input, mount) {
                return Ok((search_path, asset_relative_path(relative)?));
            }
        }

        Err(asset_kind_error(
            kind,
            format!(
                "asset kind `{}` input `{input}` does not match any configured mount",
                kind.name
            ),
            input,
            "input under one configured mount",
            "Check the asset mount prefix and search path configuration.",
        ))
    }

    fn generate_candidates(
        &self,
        kind: &EffectiveAssetKind,
        relative_input: &Path,
    ) -> Result<Vec<AssetCandidate>> {
        let mut candidates = Vec::new();
        for search_path in self.search_paths_for_kind(kind)? {
            candidates.extend(self.generate_candidates_for_search_path(
                kind,
                search_path,
                relative_input,
            )?);
        }
        Ok(candidates)
    }

    fn generate_candidates_for_search_path(
        &self,
        kind: &EffectiveAssetKind,
        search_path: &AssetSearchPath,
        relative_input: &Path,
    ) -> Result<Vec<AssetCandidate>> {
        let base_dirs = if kind.base_dirs.is_empty() {
            vec![PathBuf::new()]
        } else {
            kind.base_dirs
                .iter()
                .map(|base_dir| asset_relative_path(base_dir))
                .collect::<Result<Vec<_>>>()?
        };
        let candidate_inputs = candidate_relative_paths(kind, relative_input)?;
        let mut seen = BTreeSet::new();
        let mut candidates = Vec::new();
        for base_dir in base_dirs {
            for candidate_input in &candidate_inputs {
                let search_path_relative_path = if base_dir.as_os_str().is_empty() {
                    candidate_input.clone()
                } else {
                    base_dir.join(candidate_input)
                };
                ensure_relative_asset_path(&search_path_relative_path)?;
                if seen.insert((search_path.name.clone(), search_path_relative_path.clone())) {
                    candidates.push(AssetCandidate {
                        search_path_id: search_path.name.clone(),
                        resolved_filesystem_path: search_path.root.join(&search_path_relative_path),
                        search_path_relative_path,
                    });
                }
            }
        }
        Ok(candidates)
    }

    fn search_paths_for_kind(&self, kind: &EffectiveAssetKind) -> Result<Vec<&AssetSearchPath>> {
        if kind.search_paths.is_empty() {
            return Ok(self.search_paths.values().collect());
        }
        kind.search_paths
            .iter()
            .map(|name| self.search_path(name))
            .collect()
    }

    fn search_path(&self, name: &str) -> Result<&AssetSearchPath> {
        self.search_paths.get(name).ok_or_else(|| {
            asset_error(
                format!("asset search path `{name}` not found"),
                name,
                "declared asset search path",
                "Declare the search path in project assets.search_paths or remove the reference.",
            )
        })
    }
}
fn strip_asset_wrappers(input: &str, wrappers: &[String]) -> String {
    for wrapper in wrappers {
        let Some((prefix, suffix)) = wrapper.split_once("{value}") else {
            continue;
        };
        if input.starts_with(prefix)
            && input.ends_with(suffix)
            && input.len() >= prefix.len() + suffix.len()
        {
            let end = input.len() - suffix.len();
            return input[prefix.len()..end].to_owned();
        }
    }
    input.to_owned()
}

fn asset_relative_path(path: &str) -> Result<PathBuf> {
    let normalized = path.replace('\\', "/");
    if Path::new(&normalized).is_absolute() || normalized.starts_with('/') {
        return Err(asset_error(
            format!("asset path `{path}` must be relative"),
            path,
            "relative asset path",
            "Use an asset path relative to its configured search path.",
        ));
    }
    let trimmed = normalized.trim_matches('/');
    let relative = PathBuf::from(trimmed);
    ensure_relative_asset_path(&relative)?;
    Ok(relative)
}

fn ensure_relative_asset_path(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err(asset_error(
            "asset path must be non-empty".to_owned(),
            "empty path",
            "non-empty relative asset path",
            "Provide a non-empty asset reference value.",
        ));
    }
    if path.is_absolute() {
        return Err(asset_error(
            format!("asset path `{}` must be relative", path.display()),
            path.display().to_string(),
            "relative asset path",
            "Use an asset path relative to its configured search path.",
        ));
    }
    for component in path.components() {
        if matches!(
            component,
            Component::ParentDir | Component::Prefix(_) | Component::RootDir
        ) {
            return Err(asset_error(
                format!(
                    "asset path `{}` must not escape its search path",
                    path.display()
                ),
                path.display().to_string(),
                "relative path without parent/root components",
                "Remove parent directory or root components from the asset path.",
            ));
        }
    }
    Ok(())
}

fn candidate_relative_paths(
    kind: &EffectiveAssetKind,
    relative_input: &Path,
) -> Result<Vec<PathBuf>> {
    let has_extension = relative_input.extension().is_some();
    match kind.extension_policy {
        AssetExtensionPolicy::Required => {
            if has_extension || kind.extensions.is_empty() {
                Ok(vec![relative_input.to_path_buf()])
            } else {
                Ok(kind
                    .extensions
                    .iter()
                    .map(|extension| with_asset_extension(relative_input, extension))
                    .collect())
            }
        }
        AssetExtensionPolicy::Forbidden => {
            if has_extension {
                return Err(asset_error(
                    format!(
                        "asset path `{}` must not include an extension",
                        relative_input.display()
                    ),
                    relative_input.display().to_string(),
                    "asset path without extension",
                    "Remove the extension from the asset reference for this asset kind.",
                ));
            }
            if kind.extensions.is_empty() {
                Ok(vec![relative_input.to_path_buf()])
            } else {
                Ok(kind
                    .extensions
                    .iter()
                    .map(|extension| with_asset_extension(relative_input, extension))
                    .collect())
            }
        }
        AssetExtensionPolicy::Optional => {
            if has_extension || kind.extensions.is_empty() {
                Ok(vec![relative_input.to_path_buf()])
            } else {
                let mut candidates = vec![relative_input.to_path_buf()];
                candidates.extend(
                    kind.extensions
                        .iter()
                        .map(|extension| with_asset_extension(relative_input, extension)),
                );
                Ok(candidates)
            }
        }
    }
}

fn with_asset_extension(path: &Path, extension: &str) -> PathBuf {
    let mut extension = extension.trim_start_matches('.').to_owned();
    if extension.is_empty() {
        return path.to_path_buf();
    }
    let mut candidate = path.to_path_buf();
    candidate.set_extension(std::mem::take(&mut extension));
    candidate
}

fn select_unique_candidate(
    kind_name: &str,
    input: &str,
    candidates: Vec<AssetCandidate>,
) -> Result<AssetCandidate> {
    let existing = candidates
        .iter()
        .filter(|candidate| candidate.resolved_filesystem_path.exists())
        .cloned()
        .collect::<Vec<_>>();
    let candidates = if existing.is_empty() {
        candidates
    } else {
        existing
    };
    match candidates.as_slice() {
        [] => Err(asset_error(
            format!("asset kind `{kind_name}` produced no candidates for `{input}`"),
            input,
            "at least one asset resolution candidate",
            "Check asset kind search_paths, base_dirs, extensions, and input path.",
        )),
        [candidate] => Ok(candidate.clone()),
        _ => Err(asset_error(
            format!(
                "asset kind `{kind_name}` resolved `{input}` ambiguously to {} candidates",
                candidates.len()
            ),
            input,
            "exactly one asset resolution candidate",
            "Narrow asset kind search_paths/base_dirs/extensions or provide a more specific path.",
        )),
    }
}

fn split_mounted_object<'a>(
    input: &'a str,
    kind: &EffectiveAssetKind,
) -> Option<(&'a str, &'a str)> {
    let (package, object) = input.rsplit_once(kind.object_separator.as_str())?;
    if package.is_empty() || object.is_empty() {
        return None;
    }
    Some((package, object))
}

fn strip_mount_prefix<'a>(input: &'a str, mount: &str) -> Option<&'a str> {
    if input == mount {
        return Some("");
    }
    input
        .strip_prefix(mount)
        .and_then(|relative| relative.strip_prefix('/').or(Some(relative)))
}

fn mounted_ref(search_path: &AssetSearchPath, relative_path: &Path) -> String {
    let relative = path_to_asset_string(relative_path);
    match search_path.mount.as_deref() {
        Some(mount) if !mount.is_empty() => format!("{}/{}", mount.trim_end_matches('/'), relative),
        _ => relative,
    }
}

fn mounted_object_ref(
    search_path: &AssetSearchPath,
    package_relative_path: &Path,
    object_name: &str,
    object_separator: &str,
) -> String {
    format!(
        "{}{}{}",
        mounted_ref(search_path, package_relative_path),
        object_separator,
        object_name
    )
}

pub(super) fn render_object_name(template: Option<&str>, stem: &str) -> String {
    template
        .map(|template| template.replace("{stem}", stem))
        .unwrap_or_else(|| stem.to_owned())
}

fn without_extension(path: &Path) -> PathBuf {
    let mut path = path.to_path_buf();
    path.set_extension("");
    path
}

pub(super) fn path_to_asset_string(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}
