// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::errors::asset_error;
use crate::Result;
use crate::asset::model::{AssetSearchPath, EffectiveAssetKind};
use crate::meta::{
    AssetExtensionPolicy, AssetInputKind, AssetKindMeta, AssetPathStyle, AssetSearchPathConfig,
    LinkedMetaModel,
};
use std::collections::BTreeSet;

impl AssetSearchPath {
    pub(super) fn from_config(config: &AssetSearchPathConfig) -> Self {
        Self {
            name: config.name.clone(),
            root: config.root.clone(),
            mount: config.mount.clone(),
        }
    }
}

pub(super) fn effective_asset_kind(
    asset_kind: &AssetKindMeta,
    meta: &LinkedMetaModel<'_>,
) -> Result<EffectiveAssetKind> {
    let mut chain = Vec::new();
    let mut current = asset_kind;
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(current.name.as_str()) {
            return Err(asset_error(
                format!(
                    "asset kind extends cycle detected while resolving `{}`",
                    asset_kind.name
                ),
                asset_kind.name.as_str(),
                "acyclic asset kind extends chain",
                "Remove the cycle from asset kind extends declarations.",
            ));
        }
        chain.push(current);
        let Some(parent) = current.extends.as_deref() else {
            break;
        };
        current = meta.asset_kind(parent).ok_or_else(|| {
            asset_error(
                format!(
                    "asset kind `{}` extends unknown asset kind `{parent}`",
                    current.name
                ),
                parent,
                "declared parent asset kind",
                "Declare the parent asset kind or remove the extends reference.",
            )
        })?;
    }

    let Some(root) = chain.pop() else {
        return Err(asset_error(
            format!("asset kind `{}` could not be resolved", asset_kind.name),
            asset_kind.name.as_str(),
            "asset kind inheritance chain",
            "Declare the asset kind before using it.",
        ));
    };
    let mut effective = EffectiveAssetKind::from_raw(root);
    while let Some(child) = chain.pop() {
        effective.apply_child(child);
    }
    Ok(effective)
}

impl EffectiveAssetKind {
    pub(crate) fn from_raw(raw: &AssetKindMeta) -> Self {
        Self {
            name: raw.name.clone(),
            extends: raw.extends.clone(),
            search_paths: raw.search_paths.clone(),
            base_dirs: raw.base_dirs.clone(),
            extensions: raw.extensions.clone(),
            input: raw.input.unwrap_or(AssetInputKind::Path),
            path_style: raw.path_style.unwrap_or(AssetPathStyle::Relative),
            extension_policy: raw
                .extension_policy
                .unwrap_or(AssetExtensionPolicy::Required),
            strip_wrappers: raw.strip_wrappers.clone(),
            object_separator: raw
                .object_separator
                .clone()
                .unwrap_or_else(|| ".".to_owned()),
            object_name: raw.object_name.clone(),
            case_sensitive: raw.case_sensitive,
            require_existing: raw.require_existing,
            require_sidecars: raw.require_sidecars.clone(),
            allow_path_prefixes: raw.allow_path_prefixes.clone(),
            deny_path_prefixes: raw.deny_path_prefixes.clone(),
            deny_when_tags: raw.deny_when_tags.clone(),
            name_prefixes: raw.name_prefixes.clone(),
            name_suffixes: raw.name_suffixes.clone(),
            allow_patterns: raw.allow_patterns.clone(),
            deny_patterns: raw.deny_patterns.clone(),
            regex_rules: raw.regex_rules.clone(),
            allow_auto_complete: raw.allow_auto_complete,
        }
    }

    pub(crate) fn apply_child(&mut self, child: &AssetKindMeta) {
        self.name = child.name.clone();
        self.extends = child.extends.clone();
        if !child.search_paths.is_empty() {
            self.search_paths = child.search_paths.clone();
        }
        if !child.base_dirs.is_empty() {
            self.base_dirs = child.base_dirs.clone();
        }
        if !child.extensions.is_empty() {
            self.extensions = child.extensions.clone();
        }
        if let Some(input) = child.input {
            self.input = input;
        }
        if let Some(path_style) = child.path_style {
            self.path_style = path_style;
        }
        if let Some(extension_policy) = child.extension_policy {
            self.extension_policy = extension_policy;
        }
        if !child.strip_wrappers.is_empty() {
            self.strip_wrappers = child.strip_wrappers.clone();
        }
        if let Some(object_separator) = &child.object_separator {
            self.object_separator = object_separator.clone();
        }
        if let Some(object_name) = &child.object_name {
            self.object_name = Some(object_name.clone());
        }
        if child.case_sensitive.is_some() {
            self.case_sensitive = child.case_sensitive;
        }
        if child.require_existing.is_some() {
            self.require_existing = child.require_existing;
        }
        append_non_empty(&mut self.require_sidecars, &child.require_sidecars);
        append_non_empty(&mut self.allow_path_prefixes, &child.allow_path_prefixes);
        append_non_empty(&mut self.deny_path_prefixes, &child.deny_path_prefixes);
        append_non_empty(&mut self.deny_when_tags, &child.deny_when_tags);
        append_non_empty(&mut self.name_prefixes, &child.name_prefixes);
        append_non_empty(&mut self.name_suffixes, &child.name_suffixes);
        append_non_empty(&mut self.allow_patterns, &child.allow_patterns);
        append_non_empty(&mut self.deny_patterns, &child.deny_patterns);
        if !child.regex_rules.is_empty() {
            self.regex_rules.extend(child.regex_rules.clone());
        }
        self.allow_auto_complete |= child.allow_auto_complete;
    }
}

fn append_non_empty(target: &mut Vec<String>, source: &[String]) {
    if !source.is_empty() {
        target.extend(source.iter().cloned());
    }
}
