// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Shared input contracts and the standalone Meta loading facade.
//! Project traversal and merging stay in the project module.
mod editor;
pub(crate) use editor::{Scalar, parse_editor};
mod graph;
mod visibility;
pub(crate) use graph::ModuleGraph;
pub(crate) use visibility::type_references;
mod cfs;
pub(crate) use cfs::{cfs_identifier, editor_tokens};
mod domain;
mod loader;
mod model;
mod toml_input;
pub use cfs::CfsFrontend;
mod yaml_input;
pub use yaml_input::YamlFrontend;

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, MetaModel, Result,
    diagnostic::code::CF_PROJECT_INVALID_CONFIG,
};
pub use model::{ProjectConfig, ProjectConfigMeta, TargetConfig, TargetExportConfig};
use std::{collections::BTreeMap, fs, ops::Range, path::Path};
pub use toml_input::TomlFrontend;

/// Half-open UTF-8 byte offsets into a single SourceFile.
pub type SourceSpan = Range<usize>;

/// A borrowed UTF-8 file and a line index shared by all diagnostics for that file.
pub struct SourceFile<'a> {
    pub path: &'a Path,
    text: &'a str,
    line_starts: Vec<usize>,
}

impl<'a> SourceFile<'a> {
    pub fn new(path: &'a Path, text: &'a str) -> Self {
        Self {
            path,
            text,
            line_starts: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
        }
    }

    pub fn text(&self) -> &'a str {
        self.text
    }

    /// Invalid spans retain the filename without inventing a source position.
    pub fn location(&self, span: SourceSpan) -> DiagnosticLocation {
        let mut location = DiagnosticLocation {
            source_path: (!self.path.as_os_str().is_empty()).then(|| self.path.to_owned()),
            ..Default::default()
        };
        if self.text.get(span.clone()).is_some() {
            let line = self
                .line_starts
                .partition_point(|start| *start <= span.start)
                - 1;
            location.source_row_number = Some(line + 1);
            location.source_column_number = Some(
                self.text[self.line_starts[line]..span.start]
                    .chars()
                    .count()
                    + 1,
            );
        }
        location
    }
}

/// A single unmerged file. Imports and paths are still relative to its source.
#[derive(Debug, Default)]
pub struct ProjectFragment {
    pub config: ProjectConfig,
}

#[derive(serde::Serialize)]
pub struct FrontendDescriptor {
    pub id: &'static str,
    /// Bare extensions without leading dots, matched ASCII case-insensitively.
    pub extensions: &'static [&'static str],
}

/// Parse a single document without following imports or linking symbols.
/// Return relative paths unchanged so the caller can resolve them once.
pub trait ConfigFrontend: Send + Sync {
    fn descriptor(&self) -> FrontendDescriptor;
    fn parse(&self, source: &SourceFile<'_>) -> Result<ProjectFragment>;
    /// The standalone Meta API has a stricter schema than a project fragment.
    fn parse_meta(&self, source: &SourceFile<'_>) -> Result<MetaModel>;
    /// Standalone Meta documents may import other Meta documents.
    fn parse_meta_document(
        &self,
        source: &SourceFile<'_>,
    ) -> Result<(Vec<std::path::PathBuf>, MetaModel)> {
        Ok((Vec::new(), self.parse_meta(source)?))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FormatPolicy {
    #[default]
    RegisteredOnly,
    AllowLegacyToml,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InputPolicy {
    #[default]
    Unrestricted,
    ProjectImports,
    ProjectInputs,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProjectLoadPolicy {
    pub format: FormatPolicy,
    pub input: InputPolicy,
}

pub struct FrontendRegistry {
    parsers: BTreeMap<&'static str, Box<dyn ConfigFrontend>>,
    extensions: BTreeMap<String, &'static str>,
}

fn invalid(path: Option<&Path>, message: String) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(Diagnostic::new(
        CF_PROJECT_INVALID_CONFIG,
        DiagnosticSeverity::Error,
        message,
        DiagnosticLocation {
            source_path: path.map(Path::to_owned),
            ..Default::default()
        },
    ))
}

impl Default for FrontendRegistry {
    fn default() -> Self {
        let mut registry = Self::new();
        registry
            .register(TomlFrontend)
            .expect("unique built-in TOML frontend");
        registry
            .register(CfsFrontend)
            .expect("unique built-in CFS frontend");
        registry
            .register(YamlFrontend)
            .expect("unique built-in YAML frontend");
        registry
    }
}

impl FrontendRegistry {
    pub fn descriptors(&self) -> impl Iterator<Item = FrontendDescriptor> + '_ {
        self.parsers.values().map(|frontend| frontend.descriptor())
    }

    /// Empty registry. Default includes TOML, YAML and CFS.
    pub fn new() -> Self {
        Self {
            parsers: BTreeMap::new(),
            extensions: BTreeMap::new(),
        }
    }

    /// Validate the entire descriptor before making any extension available.
    pub fn register(&mut self, frontend: impl ConfigFrontend + 'static) -> Result<()> {
        let FrontendDescriptor { id, extensions } = frontend.descriptor();
        if id.trim().is_empty() || extensions.is_empty() || self.parsers.contains_key(id) {
            return Err(invalid(
                None,
                format!("invalid or duplicate frontend id or missing extensions: {id}"),
            ));
        }
        let mut pending = BTreeMap::new();
        for ext in extensions {
            let key = ext.to_ascii_lowercase();
            if key.is_empty()
                || key.contains(['.', '/', '\\'])
                || key.chars().any(char::is_whitespace)
                || self.extensions.contains_key(&key)
                || pending.insert(key, id).is_some()
            {
                return Err(invalid(
                    None,
                    format!("invalid or duplicate frontend extension: {ext}"),
                ));
            }
        }
        self.extensions.append(&mut pending);
        self.parsers.insert(id, Box::new(frontend));
        Ok(())
    }

    fn read<T>(
        &self,
        path: &Path,
        format: FormatPolicy,
        parse: impl FnOnce(&dyn ConfigFrontend, &SourceFile<'_>) -> Result<T>,
    ) -> Result<T> {
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let id = self
            .extensions
            .get(&ext)
            .copied()
            .or_else(|| match format {
                FormatPolicy::RegisteredOnly => None,
                FormatPolicy::AllowLegacyToml => self.extensions.get("toml").copied(),
            })
            .ok_or_else(|| {
                invalid(
                    Some(path),
                    format!(
                        "unknown configuration format for {}; registered extensions: {}",
                        path.display(),
                        self.extensions
                            .keys()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )
            })?;
        let text = fs::read_to_string(path).map_err(|source| ConfigForgeError::ReadFile {
            import_chain: None,
            path: path.to_owned(),
            source,
        })?;
        parse(self.parsers[id].as_ref(), &SourceFile::new(path, &text))
    }

    pub(crate) fn parse_project(
        &self,
        path: &Path,
        format: FormatPolicy,
    ) -> Result<ProjectFragment> {
        self.read(path, format, |parser, source| parser.parse(source))
    }
    fn read_meta(&self, path: &Path, format: FormatPolicy) -> Result<ProjectConfig> {
        let (imports, model) = self.read(path, format, |parser, source| {
            parser.parse_meta_document(source)
        })?;
        Ok(ProjectConfig {
            imports,
            enums: model.enums,
            structs: model.structs,
            tables: model.tables,
            asset_kinds: model.asset_kinds,
            declaration_sources: model.declaration_sources,
            ..Default::default()
        })
    }
}
