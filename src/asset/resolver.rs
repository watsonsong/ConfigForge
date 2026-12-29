// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod advice;
mod errors;
mod kinds;
mod paths;
mod rules;

use crate::asset::model::{AssetSearchPath, EffectiveAssetKind, ResolvedAssetRef};
use crate::meta::{AssetsConfig, LinkedMetaModel, TargetTags};
use crate::{Diagnostic, Result};
use errors::asset_error;
use kinds::effective_asset_kind;
use rules::Patterns;
use std::collections::BTreeMap;

pub struct AssetResolver {
    search_paths: BTreeMap<String, AssetSearchPath>,
    effective_kinds: BTreeMap<String, EffectiveAssetKind>,
    patterns: Patterns,
    case_sensitive: Option<bool>,
    require_existing: Option<bool>,
}

impl AssetResolver {
    pub fn new(meta: &LinkedMetaModel<'_>, assets: &AssetsConfig) -> Result<Self> {
        let search_paths = assets
            .search_paths
            .iter()
            .map(|search_path| {
                (
                    search_path.name.clone(),
                    AssetSearchPath::from_config(search_path),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut effective_kinds = BTreeMap::new();
        for asset_kind in &meta.model.asset_kinds {
            let effective = effective_asset_kind(asset_kind, meta)?;
            effective_kinds.insert(effective.name.clone(), effective);
        }

        Ok(Self {
            search_paths,
            patterns: Patterns::new(effective_kinds.values()),
            effective_kinds,
            case_sensitive: assets.case_sensitive,
            require_existing: assets.require_existing,
        })
    }

    pub fn effective_kind(&self, name: &str) -> Option<&EffectiveAssetKind> {
        self.effective_kinds.get(name)
    }

    pub fn resolve(&self, asset_kind: &str, raw_input: &str) -> Result<ResolvedAssetRef> {
        self.resolve_for_target(asset_kind, raw_input, &TargetTags::empty())
    }

    pub fn resolve_for_target(
        &self,
        asset_kind: &str,
        raw_input: &str,
        target_tags: &TargetTags,
    ) -> Result<ResolvedAssetRef> {
        self.resolve_for_target_with_diagnostics(asset_kind, raw_input, target_tags)
            .map(|(resolved, _)| resolved)
    }

    pub fn resolve_for_target_with_diagnostics(
        &self,
        asset_kind: &str,
        raw_input: &str,
        target_tags: &TargetTags,
    ) -> Result<(ResolvedAssetRef, Vec<Diagnostic>)> {
        let kind = self.effective_kind(asset_kind).ok_or_else(|| {
            asset_error(
                format!("unknown asset kind `{asset_kind}`"),
                asset_kind,
                "declared asset kind",
                "Declare the asset kind in Meta or update the field asset_kind reference.",
            )
        })?;
        let resolved = self.resolve_with_kind(kind, raw_input)?;
        self.validate_resolved(kind, &resolved, target_tags)?;
        let diagnostics = self.validate_regex_rules(kind, &resolved, target_tags)?;
        Ok((resolved, diagnostics))
    }
}
