// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use crate::{
    ArtifactProjectInfo, ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity,
    Result,
    diagnostic::code::{CF_BUILD_TARGET_NOT_FOUND, CF_PROJECT_INVALID_CONFIG},
    meta::MetaModel,
    path_util::lexical_normalize_path,
};

pub use crate::meta::{AssetSearchPathConfig, AssetsConfig};

pub use crate::frontend::{ProjectConfig, ProjectConfigMeta, TargetConfig, TargetExportConfig};
use crate::{FormatPolicy, FrontendRegistry, InputPolicy, ProjectLoadPolicy};

/// Shared frontend selection and import policy for every project operation.
#[derive(Clone, Copy)]
pub struct ProjectLoader<'a> {
    registry: &'a FrontendRegistry,
    policy: ProjectLoadPolicy,
}
impl<'a> ProjectLoader<'a> {
    pub fn new(registry: &'a FrontendRegistry) -> Self {
        Self {
            registry,
            policy: Default::default(),
        }
    }
    pub fn with_policy(mut self, policy: ProjectLoadPolicy) -> Self {
        self.policy = policy;
        self
    }
    pub fn allow_legacy_toml(mut self) -> Self {
        self.policy.format = FormatPolicy::AllowLegacyToml;
        self
    }
    /// Require relative imports resolving inside the entry file's directory.
    pub fn restrict_imports(mut self) -> Self {
        if self.policy.input == InputPolicy::Unrestricted {
            self.policy.input = InputPolicy::ProjectImports;
        }
        self
    }
    /// Restrict module imports and require project-local data and asset directories.
    pub fn isolate_inputs(mut self) -> Self {
        self.policy.input = InputPolicy::ProjectInputs;
        self
    }
    /// Disable the legacy fallback to TOML for unknown extensions.
    pub fn strict_formats(mut self) -> Self {
        self.policy.format = FormatPolicy::RegisteredOnly;
        self
    }
    pub fn load(self, path: impl AsRef<Path>) -> Result<ProjectConfig> {
        ProjectConfig::load_with_inputs(path.as_ref(), self).map(|(config, _)| config)
    }
}
impl ProjectConfig {
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_path_with_registry(path, &FrontendRegistry::default())
    }

    /// Resolve every file, including nested imports, through the same registry.
    pub fn from_path_with_registry(
        path: impl AsRef<Path>,
        registry: &FrontendRegistry,
    ) -> Result<Self> {
        ProjectLoader::new(registry).load(path)
    }

    pub(crate) fn load_with_inputs(
        path: &Path,
        loader: ProjectLoader<'_>,
    ) -> Result<(Self, BTreeSet<PathBuf>)> {
        let (merged, mut visited) = Self::load_fragments(path, None, loader)?;
        if let Some(root) = &merged.project.input {
            for table in &merged.tables {
                // Also protect inactive overrides and sources of other targets.
                for source in table
                    .source_paths()
                    .chain(table.override_sources.iter().map(|s| s.path.as_str()))
                {
                    visited.insert(lexical_normalize_path(&root.join(source)));
                }
            }
        }
        Ok((merged, visited))
    }

    pub(crate) fn inspect_imports(
        path: &Path,
        loader: ProjectLoader<'_>,
    ) -> Result<(Self, ImportAudit)> {
        let mut audit = ImportAudit::default();
        let (project, _) = Self::load_fragments(path, Some(&mut audit), loader)?;
        Ok((project, audit))
    }

    fn load_fragments(
        path: &Path,
        mut audit: Option<&mut ImportAudit>,
        loader: ProjectLoader<'_>,
    ) -> Result<(Self, BTreeSet<PathBuf>)> {
        let mut graph = crate::frontend::ModuleGraph::default();
        let entry = graph.discover(
            path,
            &|path| {
                Ok(loader
                    .registry
                    .parse_project(path, loader.policy.format)?
                    .config)
            },
            loader.policy.input,
        )?;
        let mut visited = BTreeSet::new();
        let root = graph.nodes[entry].path.parent().unwrap().to_owned();
        for node in &mut graph.nodes {
            if loader.policy.input == InputPolicy::ProjectInputs {
                validate_input_roots(&node.config, &node.path, &root)?;
            }
            visited.insert(node.path.clone());
            normalize_project_config_paths(
                &mut node.config,
                node.path.parent().unwrap_or(Path::new(".")),
            );
            if let Some(info) = audit.as_deref_mut() {
                info.files.push(node.path.clone());
                info.roots
                    .extend(input_roots(&node.config).map(|(_, p)| p.clone()));
                for target in &node.config.targets {
                    info.origins.insert(target.name.clone(), node.path.clone());
                }
            }
        }
        let roots = graph.nodes[entry].imports.clone();
        let (meta, settings) = graph.resolve(&roots, Some(entry))?;
        let merged = merge_project_configs(meta, settings);
        validate_unique_target_names(&merged.targets)?;
        validate_asset_search_paths(&merged.assets.search_paths)?;
        validate_asset_kind_search_path_refs(&merged)?;
        Ok((merged, visited))
    }

    pub(crate) fn target(&self, target_name: &str) -> Result<&TargetConfig> {
        self.targets
            .iter()
            .find(|target| target.name == target_name)
            .ok_or_else(|| target_not_found_error(target_name))
    }

    /// Extracts the project-embedded Meta declarations as an unvalidated raw model.
    ///
    /// Project config loading validates project-level shape and paths, but build orchestration
    /// must still call `MetaModel::link()` on this value before passing it to data, validation,
    /// exporter, or codegen modules.
    pub(crate) fn raw_meta_model(&self) -> MetaModel {
        MetaModel {
            declaration_sources: self.declaration_sources.clone(),
            enums: self.enums.clone(),
            structs: self.structs.clone(),
            tables: self.tables.clone(),
            asset_kinds: self.asset_kinds.clone(),
        }
    }
}

// Doctor records each reachable file once, including mutually importing files.
#[derive(Default)]
pub(crate) struct ImportAudit {
    pub(crate) origins: std::collections::BTreeMap<String, PathBuf>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) roots: BTreeSet<PathBuf>,
}

fn input_roots(config: &ProjectConfig) -> impl Iterator<Item = (&'static str, &PathBuf)> {
    config
        .project
        .input
        .iter()
        .map(|p| ("project.input", p))
        .chain(config.assets.root.iter().map(|p| ("assets.root", p)))
        .chain(
            config
                .assets
                .search_paths
                .iter()
                .map(|s| ("assets.search_paths.root", &s.root)),
        )
}

// Check every declaration before merging, including overridden settings.
fn validate_input_roots(config: &ProjectConfig, file: &Path, root: &Path) -> Result<()> {
    for (key, path) in input_roots(config) {
        let base = file.parent().unwrap();
        let valid = path.components().all(|c| {
            !matches!(
                c,
                std::path::Component::RootDir | std::path::Component::Prefix(_)
            )
        }) && base.join(path).canonicalize().is_ok_and(|real| {
            real.starts_with(root) && real.is_dir() && real == normalize_config_path(base, path)
        });
        if !valid {
            return Err(project_config_error(
                format!(
                    "{}: {key} must resolve to a relative directory inside the isolated project",
                    file.display()
                ),
                key,
                path.display().to_string(),
                "an existing project-local directory without symlink redirection",
            ));
        }
    }
    Ok(())
}

fn normalize_project_config_paths(config: &mut ProjectConfig, base_dir: &Path) {
    if let Some(input) = &mut config.project.input {
        *input = normalize_config_path(base_dir, input);
    }
    if let Some(root) = &mut config.assets.root {
        *root = normalize_config_path(base_dir, root);
        if !config
            .assets
            .search_paths
            .iter()
            .any(|search_path| search_path.name == "default")
        {
            config.assets.search_paths.push(AssetSearchPathConfig {
                name: "default".to_owned(),
                root: root.clone(),
                kind: "filesystem".to_owned(),
                mount: None,
            });
        }
    }
    for search_path in &mut config.assets.search_paths {
        search_path.root = normalize_config_path(base_dir, &search_path.root);
    }
    for target in &mut config.targets {
        for export in &mut target.exports {
            export.output = normalize_config_path(base_dir, &export.output);
        }
    }
}

fn normalize_config_path(base_dir: &Path, path: &Path) -> PathBuf {
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    };
    lexical_normalize_path(&resolved)
}

fn merge_project_configs(meta: MetaModel, fragments: Vec<ProjectConfig>) -> ProjectConfig {
    let mut merged = ProjectConfig {
        declaration_sources: meta.declaration_sources,
        enums: meta.enums,
        structs: meta.structs,
        tables: meta.tables,
        asset_kinds: meta.asset_kinds,
        ..Default::default()
    };
    for mut fragment in fragments {
        if fragment.project.name.is_some() {
            merged.project.name = fragment.project.name.take();
        }
        if fragment.project.input.is_some() {
            merged.project.input = fragment.project.input.take();
        }
        if fragment.project.desc.is_some() {
            merged.project.desc = fragment.project.desc.take();
        }
        if fragment.project.copyright.is_some() {
            merged.project.copyright = fragment.project.copyright.take();
        }
        if fragment.assets.case_sensitive.is_some() {
            merged.assets.case_sensitive = fragment.assets.case_sensitive.take();
        }
        if fragment.assets.require_existing.is_some() {
            merged.assets.require_existing = fragment.assets.require_existing.take();
        }
        if fragment.assets.root.is_some() {
            merged.assets.root = fragment.assets.root.take();
        }
        merged
            .assets
            .search_paths
            .append(&mut fragment.assets.search_paths);
        merged.targets.append(&mut fragment.targets);
    }

    merged
}

pub(crate) fn validate_asset_search_paths(search_paths: &[AssetSearchPathConfig]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for search_path in search_paths {
        if !seen.insert(search_path.name.as_str()) {
            return Err(project_config_error(
                format!("duplicate asset search path `{}`", search_path.name),
                "project.assets",
                search_path.name.clone(),
                "unique assets.search_paths.name",
            ));
        }
        if search_path.kind != "filesystem" {
            return Err(project_config_error(
                format!(
                    "unsupported asset search path kind `{}` for `{}`; only `filesystem` is supported",
                    search_path.kind, search_path.name
                ),
                "project.assets",
                search_path.kind.clone(),
                "filesystem",
            ));
        }
    }

    Ok(())
}

pub(crate) fn validate_asset_kind_search_path_refs(config: &ProjectConfig) -> Result<()> {
    let search_path_names = config
        .assets
        .search_paths
        .iter()
        .map(|search_path| search_path.name.as_str())
        .collect::<BTreeSet<_>>();
    for asset_kind in &config.asset_kinds {
        for search_path in &asset_kind.search_paths {
            if !search_path_names.contains(search_path.as_str()) {
                return Err(project_config_error(
                    format!(
                        "unknown asset search path `{search_path}` referenced by asset kind `{}`",
                        asset_kind.name
                    ),
                    "project.asset_kinds",
                    search_path.clone(),
                    "declared assets.search_paths.name",
                ));
            }
        }
    }

    Ok(())
}

pub(crate) fn validate_unique_target_names(targets: &[TargetConfig]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for target in targets {
        if !seen.insert(target.name.as_str()) {
            return Err(project_config_error(
                format!("duplicate target `{}`", target.name),
                "project.targets",
                target.name.clone(),
                "unique targets.name",
            ));
        }
    }

    Ok(())
}

impl From<&ProjectConfigMeta> for ArtifactProjectInfo {
    fn from(project: &ProjectConfigMeta) -> Self {
        Self {
            name: project.name.clone(),
            desc: project.desc.clone(),
            copyright: project.copyright.clone(),
        }
    }
}

fn target_not_found_error(target_name: &str) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_BUILD_TARGET_NOT_FOUND,
            DiagnosticSeverity::Error,
            format!("target `{target_name}` not found"),
            DiagnosticLocation::default(),
        )
        .with_source("project.target")
        .with_domain("build")
        .with_target(target_name)
        .with_current_value(target_name)
        .with_expected("declared target name")
        .with_hint("Check the CLI --target value and the declared target names."),
    )
}

fn project_config_error(
    message: String,
    source: &'static str,
    current_value: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_PROJECT_INVALID_CONFIG,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation::default(),
        )
        .with_source(source)
        .with_domain("project")
        .with_current_value(current_value)
        .with_expected(expected)
        .with_hint("Check project, assets, asset_kinds, and targets in the project settings."),
    )
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;

    fn expect_single_diagnostic(error: ConfigForgeError) -> Diagnostic {
        let ConfigForgeError::ValidationReport(report) = error else {
            panic!("expected structured diagnostic report");
        };
        assert_eq!(report.diagnostics.len(), 1);
        report.diagnostics.into_iter().next().unwrap()
    }

    #[test]
    fn parses_messagepack_export_type_and_alias() {
        let config: TargetExportConfig = toml::from_str(
            r#"
                output = "Generated/Data"
                type = "messagepack"
            "#,
        )
        .expect("messagepack export should parse");
        assert_eq!(config.type_id, "messagepack");

        let alias_config: TargetExportConfig = toml::from_str(
            r#"
                output = "Generated/Data"
                type = "msgpack"
            "#,
        )
        .expect("msgpack alias should parse");
        assert_eq!(alias_config.type_id, "msgpack");
    }

    #[test]
    fn project_config_rejects_duplicate_target_names() {
        let error = validate_unique_target_names(&[
            TargetConfig {
                name: "client".to_owned(),
                tags: Vec::new(),
                exports: Vec::new(),
            },
            TargetConfig {
                name: "client".to_owned(),
                tags: Vec::new(),
                exports: Vec::new(),
            },
        ])
        .unwrap_err();

        let diagnostic = expect_single_diagnostic(error);
        assert_eq!(diagnostic.code, CF_PROJECT_INVALID_CONFIG);
        assert!(diagnostic.message.contains("duplicate target `client`"));
        assert_eq!(diagnostic.source.as_deref(), Some("project.targets"));
        assert_eq!(diagnostic.domain.as_deref(), Some("project"));
        assert_eq!(diagnostic.current_value.as_deref(), Some("client"));
        assert_eq!(diagnostic.expected.as_deref(), Some("unique targets.name"));
    }

    #[test]
    fn project_config_normalizes_asset_search_path_roots() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let project_path = temp_dir.path().join("ConfigForge.toml");
        fs::write(
            &project_path,
            r#"
                [assets]
                case_sensitive = true
                require_existing = true

                [[assets.search_paths]]
                name = "game"
                root = "Content/./UI/.."
                mount = "/Game"
            "#,
        )
        .expect("write project config");

        let config = ProjectConfig::from_path(&project_path).expect("project config should load");

        assert_eq!(config.assets.case_sensitive, Some(true));
        assert_eq!(config.assets.require_existing, Some(true));
        assert_eq!(config.assets.search_paths.len(), 1);
        let search_path = &config.assets.search_paths[0];
        assert_eq!(search_path.name, "game");
        assert_eq!(search_path.kind, "filesystem");
        assert_eq!(search_path.mount.as_deref(), Some("/Game"));
        assert_eq!(
            search_path.root,
            fs::canonicalize(temp_dir.path())
                .expect("canonical temp dir")
                .join("Content")
        );
    }

    #[test]
    fn project_config_assets_root_adds_default_search_path() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let project_path = temp_dir.path().join("ConfigForge.toml");
        fs::write(
            &project_path,
            r#"
                [assets]
                root = "Assets/../Content"
            "#,
        )
        .expect("write project config");

        let config = ProjectConfig::from_path(&project_path).expect("project config should load");

        let expected_root = fs::canonicalize(temp_dir.path())
            .expect("canonical temp dir")
            .join("Content");
        assert_eq!(config.assets.root, Some(expected_root.clone()));
        assert_eq!(config.assets.search_paths.len(), 1);
        let search_path = &config.assets.search_paths[0];
        assert_eq!(search_path.name, "default");
        assert_eq!(search_path.root, expected_root);
    }

    #[test]
    fn project_config_rejects_duplicate_asset_search_path_names() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let project_path = temp_dir.path().join("ConfigForge.toml");
        fs::write(
            &project_path,
            r#"
                [[assets.search_paths]]
                name = "game"
                root = "Content"

                [[assets.search_paths]]
                name = "game"
                root = "Plugins"
            "#,
        )
        .expect("write project config");

        let error = ProjectConfig::from_path(&project_path).unwrap_err();

        let diagnostic = expect_single_diagnostic(error);
        assert_eq!(diagnostic.code, CF_PROJECT_INVALID_CONFIG);
        assert!(
            diagnostic
                .message
                .contains("duplicate asset search path `game`")
        );
        assert_eq!(diagnostic.source.as_deref(), Some("project.assets"));
        assert_eq!(diagnostic.domain.as_deref(), Some("project"));
        assert_eq!(diagnostic.current_value.as_deref(), Some("game"));
        assert_eq!(
            diagnostic.expected.as_deref(),
            Some("unique assets.search_paths.name")
        );
    }

    #[test]
    fn project_config_rejects_unsupported_asset_search_path_kind() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let project_path = temp_dir.path().join("ConfigForge.toml");
        fs::write(
            &project_path,
            r#"
                [[assets.search_paths]]
                name = "registry"
                root = "Content"
                kind = "unreal_registry"
            "#,
        )
        .expect("write project config");

        let error = ProjectConfig::from_path(&project_path).unwrap_err();

        let diagnostic = expect_single_diagnostic(error);
        assert_eq!(diagnostic.code, CF_PROJECT_INVALID_CONFIG);
        assert!(
            diagnostic
                .message
                .contains("unsupported asset search path kind `unreal_registry`")
        );
        assert_eq!(diagnostic.source.as_deref(), Some("project.assets"));
        assert_eq!(diagnostic.domain.as_deref(), Some("project"));
        assert_eq!(diagnostic.current_value.as_deref(), Some("unreal_registry"));
        assert_eq!(diagnostic.expected.as_deref(), Some("filesystem"));
    }

    #[test]
    fn project_config_rejects_unknown_asset_kind_search_path_ref() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let project_path = temp_dir.path().join("ConfigForge.toml");
        fs::write(
            &project_path,
            r#"
                [[asset_kinds]]
                name = "ui_icon"
                search_paths = ["missing"]
            "#,
        )
        .expect("write project config");

        let error = ProjectConfig::from_path(&project_path).unwrap_err();

        let diagnostic = expect_single_diagnostic(error);
        assert_eq!(diagnostic.code, CF_PROJECT_INVALID_CONFIG);
        assert!(
            diagnostic
                .message
                .contains("unknown asset search path `missing` referenced by asset kind `ui_icon`")
        );
        assert_eq!(diagnostic.source.as_deref(), Some("project.asset_kinds"));
        assert_eq!(diagnostic.domain.as_deref(), Some("project"));
        assert_eq!(diagnostic.current_value.as_deref(), Some("missing"));
        assert_eq!(
            diagnostic.expected.as_deref(),
            Some("declared assets.search_paths.name")
        );
    }

    #[test]
    fn target_config_rejects_legacy_data_and_code_fields() {
        let data_error = toml::from_str::<TargetConfig>(
            r#"
                name = "client"

                [[data]]
                output = "Generated/Data"
                type = "json"
            "#,
        )
        .unwrap_err();
        assert!(data_error.to_string().contains("unknown field `data`"));

        let code_error = toml::from_str::<TargetConfig>(
            r#"
                name = "client"

                [[code]]
                output = "Generated/Code"
                type = "rust"
            "#,
        )
        .unwrap_err();
        assert!(code_error.to_string().contains("unknown field `code`"));
    }

    #[test]
    fn standard_project_config_includes_java_client_target() {
        let config = ProjectConfig::from_path(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/standard_project/ConfigForge.toml"),
        )
        .expect("standard project config should load");
        let client = config.target("client").expect("client target");
        let java = client
            .exports
            .iter()
            .find(|export| export.type_id == "java")
            .expect("java client target should exist");

        assert_eq!(
            java.output,
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .canonicalize()
                .expect("canonical manifest directory")
                .join("tests/fixtures/standard_project/out/client_code/java")
        );
        assert_eq!(
            java.options.get("file_name").and_then(toml::Value::as_str),
            Some("ReferenceGameConfig")
        );
        let java_options = java
            .options
            .get("java")
            .and_then(toml::Value::as_table)
            .expect("java options");
        assert_eq!(
            java_options
                .get("root_class_name")
                .and_then(toml::Value::as_str),
            Some("ReferenceGameConfig")
        );
    }
}
