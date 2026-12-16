// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeMap, BTreeSet};

use crate::meta::model::normalize_tag;
use crate::meta::{
    AssetKindMeta, MetaDiagnostic, MetaDiagnosticCode, MetaModel, enrich_diagnostics,
};

pub(super) fn validate_asset_kinds(model: &MetaModel, diagnostics: &mut Vec<MetaDiagnostic>) {
    for asset_kind in &model.asset_kinds {
        let start = diagnostics.len();
        validate_asset_kind_meta(model, asset_kind, diagnostics);
        enrich_diagnostics(
            &model.declaration_sources,
            &format!("asset_kinds/{}", asset_kind.name),
            &mut diagnostics[start..],
        );
    }
    validate_asset_kind_extends_cycles(model, diagnostics);
}

fn validate_asset_kind_meta(
    model: &MetaModel,
    asset_kind: &AssetKindMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let owner = format!("asset kind `{}`", asset_kind.name);
    if asset_kind.name.trim().is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidAssetKindDeclaration,
            "asset kind name must be non-empty",
        ));
    }
    if let Some(parent) = asset_kind.extends.as_deref() {
        if parent.trim().is_empty() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidAssetKindDeclaration,
                format!("{owner} extends must be non-empty when declared"),
            ));
        } else if parent == asset_kind.name {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidAssetKindDeclaration,
                format!("{owner} cannot extend itself"),
            ));
        } else if model.asset_kind(parent).is_none() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidAssetKindDeclaration,
                format!("{owner} extends unknown asset kind `{parent}`"),
            ));
        }
    }
    for (field, values) in [
        ("search_paths", &asset_kind.search_paths),
        ("base_dirs", &asset_kind.base_dirs),
        ("extensions", &asset_kind.extensions),
        ("strip_wrappers", &asset_kind.strip_wrappers),
        ("require_sidecars", &asset_kind.require_sidecars),
        ("allow_path_prefixes", &asset_kind.allow_path_prefixes),
        ("deny_path_prefixes", &asset_kind.deny_path_prefixes),
        ("deny_when_tags", &asset_kind.deny_when_tags),
        ("name_prefixes", &asset_kind.name_prefixes),
        ("name_suffixes", &asset_kind.name_suffixes),
        ("allow_patterns", &asset_kind.allow_patterns),
        ("deny_patterns", &asset_kind.deny_patterns),
    ] {
        for value in values {
            if value.trim().is_empty() {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidAssetKindDeclaration,
                    format!("{owner} {field} contains an empty value"),
                ));
            }
        }
    }
    for tag in &asset_kind.deny_when_tags {
        if normalize_tag(tag.clone()).as_deref() != Some(tag.as_str()) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidAssetKindDeclaration,
                format!("{owner} deny_when_tags value `{tag}` is invalid; tags must be non-empty and trimmed"),
            ));
        }
    }
    for pattern in asset_kind
        .allow_patterns
        .iter()
        .chain(asset_kind.deny_patterns.iter())
    {
        validate_regex_pattern(&owner, pattern, diagnostics);
    }
    let mut regex_rule_names = BTreeSet::new();
    for rule in &asset_kind.regex_rules {
        if rule.name.trim().is_empty() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidAssetKindDeclaration,
                format!("{owner} regex rule name must be non-empty"),
            ));
        }
        if !regex_rule_names.insert(rule.name.as_str()) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidAssetKindDeclaration,
                format!(
                    "{owner} regex rule `{}` is defined more than once",
                    rule.name
                ),
            ));
        }
        for tag in &rule.when_tags {
            if normalize_tag(tag.clone()).as_deref() != Some(tag.as_str()) {
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidAssetKindDeclaration,
                    format!("{owner} regex rule `{}` when_tags value `{tag}` is invalid; tags must be non-empty and trimmed", rule.name),
                ));
            }
        }
        validate_regex_pattern(
            &format!("{owner} regex rule `{}`", rule.name),
            &rule.pattern,
            diagnostics,
        );
    }
}

fn validate_asset_kind_extends_cycles(model: &MetaModel, diagnostics: &mut Vec<MetaDiagnostic>) {
    let parent_by_kind = model
        .asset_kinds
        .iter()
        .filter_map(|asset_kind| {
            asset_kind
                .extends
                .as_deref()
                .map(|parent| (asset_kind.name.as_str(), parent))
        })
        .collect::<BTreeMap<_, _>>();

    for asset_kind in &model.asset_kinds {
        let mut path = Vec::new();
        let mut visited = BTreeSet::new();
        let mut current = asset_kind.name.as_str();
        while let Some(parent) = parent_by_kind.get(current).copied() {
            if !visited.insert(current) {
                break;
            }
            path.push(current);
            if let Some(cycle_start) = path.iter().position(|kind| *kind == parent) {
                let mut cycle = path[cycle_start..].to_vec();
                cycle.push(parent);
                diagnostics.push(MetaDiagnostic::new(
                    MetaDiagnosticCode::InvalidAssetKindDeclaration,
                    format!("asset kind extends cycle detected: {}", cycle.join(" -> ")),
                ));
                break;
            }
            current = parent;
        }
    }
}

fn validate_regex_pattern(owner: &str, pattern: &str, diagnostics: &mut Vec<MetaDiagnostic>) {
    if let Err(error) = regex::Regex::new(pattern) {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidAssetKindDeclaration,
            format!("{owner} regex pattern `{pattern}` is invalid: {error}"),
        ));
    }
}
