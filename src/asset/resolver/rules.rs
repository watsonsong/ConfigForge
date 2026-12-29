// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::AssetResolver;
use super::errors::{asset_error, asset_kind_error, resolved_asset_error};
use super::paths::{path_to_asset_string, render_object_name};
use crate::asset::model::{EffectiveAssetKind, ResolvedAssetRef};
use crate::meta::{AssetRegexRuleMeta, AssetRegexTarget, TargetTags, ValidationSeverity};
use crate::{ConfigForgeError, Diagnostic, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use regex::Regex;
use std::sync::OnceLock;

type CompiledPattern = OnceLock<std::result::Result<Regex, regex::Error>>;

pub(super) struct Patterns(BTreeMap<String, CompiledPattern>);

impl Patterns {
    pub(super) fn new<'a>(kinds: impl Iterator<Item = &'a EffectiveAssetKind>) -> Self {
        let mut patterns = BTreeMap::new();
        for kind in kinds {
            for pattern in kind
                .allow_patterns
                .iter()
                .chain(&kind.deny_patterns)
                .cloned()
                .chain(kind.regex_rules.iter().map(rule_pattern))
            {
                patterns.entry(pattern).or_default();
            }
        }
        Self(patterns)
    }

    fn get(&self, pattern: &str) -> std::result::Result<&Regex, &regex::Error> {
        // Only reached rules may surface compilation errors. Share both successes and failures.
        self.0[pattern].get_or_init(|| Regex::new(pattern)).as_ref()
    }
}

fn rule_pattern(rule: &AssetRegexRuleMeta) -> String {
    if rule.case_sensitive == Some(false) {
        format!("(?i:{})", rule.pattern)
    } else {
        rule.pattern.clone()
    }
}

impl AssetResolver {
    pub(super) fn validate_resolved(
        &self,
        kind: &EffectiveAssetKind,
        resolved: &ResolvedAssetRef,
        target_tags: &TargetTags,
    ) -> Result<()> {
        let require_existing = kind
            .require_existing
            .or(self.require_existing)
            .unwrap_or(false);
        if require_existing && !resolved.resolved_filesystem_path.is_file() {
            return Err(resolved_asset_error(
                kind,
                resolved,
                format!(
                    "asset kind `{}` resolved `{}` to missing file `{}`",
                    kind.name,
                    resolved.raw_input,
                    resolved.resolved_filesystem_path.display()
                ),
                resolved.raw_input.as_str(),
                "existing asset file",
                "Create the asset file or disable require_existing for this asset kind/search.",
            ));
        }

        let case_sensitive = kind.case_sensitive.or(self.case_sensitive).unwrap_or(false);
        if case_sensitive && resolved.resolved_filesystem_path.exists() {
            let mut current = resolved.resolved_filesystem_path.clone();
            for _ in resolved.search_path_relative_path.components() {
                validate_case_sensitive_path(&current)?;
                current.pop();
            }
        }

        for sidecar_template in &kind.require_sidecars {
            let sidecar_path = sidecar_path_from_template(sidecar_template, resolved);
            if case_sensitive && sidecar_path.is_file() {
                validate_case_sensitive_path(&sidecar_path)?;
            }
            if !sidecar_path.is_file() {
                return Err(resolved_asset_error(
                    kind,
                    resolved,
                    format!(
                        "asset kind `{}` requires missing sidecar `{}` for `{}`",
                        kind.name,
                        sidecar_path.display(),
                        resolved.raw_input
                    ),
                    resolved.raw_input.as_str(),
                    "existing sidecar file",
                    "Create the required sidecar file or update require_sidecars.",
                ));
            }
        }

        self.patterns
            .validate_logical(kind, resolved, target_tags)?;

        Ok(())
    }
}

fn sidecar_path_from_template(template: &str, resolved: &ResolvedAssetRef) -> PathBuf {
    if template == "{path}" {
        return resolved.resolved_filesystem_path.clone();
    }
    if let Some(suffix) = template.strip_prefix("{path}") {
        return PathBuf::from(format!(
            "{}{}",
            resolved.resolved_filesystem_path.display(),
            suffix
        ));
    }
    PathBuf::from(template.replace(
        "{path}",
        &resolved.resolved_filesystem_path.display().to_string(),
    ))
}

fn asset_rule_name(resolved: &ResolvedAssetRef) -> String {
    resolved
        .object_name
        .clone()
        .unwrap_or_else(|| asset_stem(resolved))
}

fn asset_stem(resolved: &ResolvedAssetRef) -> String {
    resolved
        .search_path_relative_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned()
}

impl Patterns {
    pub(super) fn validate_logical(
        &self,
        kind: &EffectiveAssetKind,
        resolved: &ResolvedAssetRef,
        target_tags: &TargetTags,
    ) -> Result<()> {
        let name = asset_rule_name(resolved);
        if !kind.name_prefixes.is_empty()
            && !kind
                .name_prefixes
                .iter()
                .any(|prefix| name.starts_with(prefix))
        {
            return Err(resolved_asset_error(
                kind,
                resolved,
                format!(
                    "asset kind `{}` name `{name}` does not match required prefixes {:?}",
                    kind.name, kind.name_prefixes
                ),
                name.clone(),
                format!("prefix in {:?}", kind.name_prefixes),
                "Rename the asset to use an allowed prefix or update name_prefixes.",
            ));
        }
        if !kind.name_suffixes.is_empty()
            && !kind
                .name_suffixes
                .iter()
                .any(|suffix| name.ends_with(suffix))
        {
            return Err(resolved_asset_error(
                kind,
                resolved,
                format!(
                    "asset kind `{}` name `{name}` does not match required suffixes {:?}",
                    kind.name, kind.name_suffixes
                ),
                name.clone(),
                format!("suffix in {:?}", kind.name_suffixes),
                "Rename the asset to use an allowed suffix or update name_suffixes.",
            ));
        }

        if let Some(template) = kind.object_name.as_deref()
            && let Some(object_name) = resolved.object_name.as_deref()
        {
            let stem = asset_stem(resolved);
            let expected = render_object_name(Some(template), &stem);
            if object_name != expected {
                return Err(resolved_asset_error(
                    kind,
                    resolved,
                    format!(
                        "asset kind `{}` object name `{object_name}` must be `{expected}`",
                        kind.name
                    ),
                    object_name,
                    expected,
                    "Use the configured object_name template output.",
                ));
            }
        }

        if !kind.allow_path_prefixes.is_empty()
            && !kind
                .allow_path_prefixes
                .iter()
                .any(|prefix| resolved.logical_ref.starts_with(prefix))
        {
            return Err(resolved_asset_error(
                kind,
                resolved,
                format!(
                    "asset kind `{}` logical ref `{}` is outside allowed prefixes {:?}",
                    kind.name, resolved.logical_ref, kind.allow_path_prefixes
                ),
                resolved.logical_ref.as_str(),
                format!("prefix in {:?}", kind.allow_path_prefixes),
                "Move the asset under an allowed logical prefix or update allow_path_prefixes.",
            ));
        }
        let deny_rules_enabled = kind.deny_when_tags.is_empty()
            || kind
                .deny_when_tags
                .iter()
                .any(|tag| target_tags.contains(tag));
        if deny_rules_enabled {
            if let Some(prefix) = kind
                .deny_path_prefixes
                .iter()
                .find(|prefix| resolved.logical_ref.starts_with(prefix.as_str()))
            {
                return Err(resolved_asset_error(
                    kind,
                    resolved,
                    format!(
                        "asset kind `{}` logical ref `{}` is denied by prefix `{prefix}`",
                        kind.name, resolved.logical_ref
                    ),
                    resolved.logical_ref.as_str(),
                    format!("not under denied prefix `{prefix}`"),
                    "Move the asset outside the denied prefix or adjust deny_path_prefixes.",
                ));
            }
            self.validate_simple_patterns(kind, resolved)?;
        } else {
            self.validate_allow_patterns(kind, resolved)?;
        }

        Ok(())
    }

    fn validate_simple_patterns(
        &self,
        kind: &EffectiveAssetKind,
        resolved: &ResolvedAssetRef,
    ) -> Result<()> {
        self.validate_allow_patterns(kind, resolved)?;
        for pattern in &kind.deny_patterns {
            let regex = self.get(pattern).map_err(|source| {
                asset_kind_error(
                    kind,
                    format!(
                        "asset kind `{}` deny pattern `{pattern}` is invalid: {source}",
                        kind.name
                    ),
                    pattern.as_str(),
                    "valid regex pattern",
                    "Fix the deny pattern regex in Meta.",
                )
            })?;
            if regex.is_match(&resolved.logical_ref) {
                return Err(resolved_asset_error(
                    kind,
                    resolved,
                    format!(
                        "asset kind `{}` logical ref `{}` is denied by pattern `{pattern}`",
                        kind.name, resolved.logical_ref
                    ),
                    resolved.logical_ref.as_str(),
                    format!("not matching deny pattern `{pattern}`"),
                    "Move or rename the asset so it does not match the deny pattern.",
                ));
            }
        }
        Ok(())
    }

    fn validate_allow_patterns(
        &self,
        kind: &EffectiveAssetKind,
        resolved: &ResolvedAssetRef,
    ) -> Result<()> {
        if kind.allow_patterns.is_empty() {
            return Ok(());
        }
        for pattern in &kind.allow_patterns {
            let regex = self.get(pattern).map_err(|source| {
                asset_kind_error(
                    kind,
                    format!(
                        "asset kind `{}` allow pattern `{pattern}` is invalid: {source}",
                        kind.name
                    ),
                    pattern.as_str(),
                    "valid regex pattern",
                    "Fix the allow pattern regex in Meta.",
                )
            })?;
            if regex.is_match(&resolved.logical_ref) {
                return Ok(());
            }
        }
        Err(resolved_asset_error(
            kind,
            resolved,
            format!(
                "asset kind `{}` logical ref `{}` does not match any allow pattern",
                kind.name, resolved.logical_ref
            ),
            resolved.logical_ref.as_str(),
            format!("one allow pattern in {:?}", kind.allow_patterns),
            "Move or rename the asset so it matches an allow pattern.",
        ))
    }
}

impl AssetResolver {
    pub(super) fn validate_regex_rules(
        &self,
        kind: &EffectiveAssetKind,
        resolved: &ResolvedAssetRef,
        target_tags: &TargetTags,
    ) -> Result<Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        for rule in &kind.regex_rules {
            if !rule.when_tags.is_empty()
                && !rule.when_tags.iter().any(|tag| target_tags.contains(tag))
            {
                continue;
            }
            let pattern = rule_pattern(rule);
            let regex = self.patterns.get(&pattern).map_err(|source| {
                asset_kind_error(
                    kind,
                    format!(
                        "asset kind `{}` regex rule `{}` pattern is invalid: {source}",
                        kind.name, rule.name
                    ),
                    pattern.as_str(),
                    "valid regex pattern",
                    "Fix the regex rule pattern in Meta.",
                )
            })?;
            let value = regex_target_value(
                rule.target.unwrap_or(AssetRegexTarget::LogicalRef),
                resolved,
            );
            let matched = regex.is_match(&value);
            let passes = if rule.invert { !matched } else { matched };
            if !passes {
                let error = resolved_asset_error(
                    kind,
                    resolved,
                    rule.message.clone().unwrap_or_else(|| {
                        format!(
                            "asset kind `{}` regex rule `{}` failed for `{value}`",
                            kind.name, rule.name
                        )
                    }),
                    value,
                    format!("regex rule `{}` passes", rule.name),
                    "Update the asset reference or relax the regex rule.",
                );
                let mut rule_diagnostics = error.diagnostics();
                for diagnostic in &mut rule_diagnostics {
                    diagnostic.severity = rule.severity;
                    diagnostic.target = Some(target_tags.iter().collect::<Vec<_>>().join(","));
                }
                diagnostics.extend(rule_diagnostics);
            }
        }
        if diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == ValidationSeverity::Error)
        {
            Err(ConfigForgeError::from_diagnostics(diagnostics))
        } else {
            Ok(diagnostics)
        }
    }
}
fn regex_target_value(target: AssetRegexTarget, resolved: &ResolvedAssetRef) -> String {
    match target {
        AssetRegexTarget::RawInput => resolved.raw_input.clone(),
        AssetRegexTarget::LogicalRef => resolved.logical_ref.clone(),
        AssetRegexTarget::SearchPathRelative => {
            path_to_asset_string(&resolved.search_path_relative_path)
        }
        AssetRegexTarget::FileName => resolved
            .search_path_relative_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned(),
        AssetRegexTarget::Stem => asset_stem(resolved),
        AssetRegexTarget::ObjectName => resolved.object_name.clone().unwrap_or_default(),
        AssetRegexTarget::ExportRef => resolved.canonical_export_ref.clone(),
    }
}

fn validate_case_sensitive_path(path: &Path) -> Result<()> {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return Ok(());
    };
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    let entries = std::fs::read_dir(parent).map_err(|source| ConfigForgeError::ReadFile {
        import_chain: None,
        path: parent.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| ConfigForgeError::ReadFile {
            import_chain: None,
            path: parent.to_path_buf(),
            source,
        })?;
        if entry.file_name().to_str() == Some(file_name) {
            return Ok(());
        }
    }
    Err(asset_error(
        format!(
            "asset path `{}` does not match filesystem case",
            path.display()
        ),
        path.display().to_string(),
        "path casing matching filesystem entry",
        "Update the asset reference casing to match the filesystem.",
    ))
}
