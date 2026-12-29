// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod normalize;
mod shorthand;
mod syntax;
use super::{ConfigFrontend, FrontendDescriptor, ProjectConfig, ProjectFragment, SourceFile};
use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, MetaModel, Result,
    diagnostic::code::CF_PROJECT_INVALID_CONFIG,
};
use std::path::PathBuf;
use yaml_rust2::scanner::Marker;

pub struct YamlFrontend;

impl ConfigFrontend for YamlFrontend {
    fn descriptor(&self) -> FrontendDescriptor {
        FrontendDescriptor {
            id: "yaml",
            extensions: &["yaml", "yml"],
        }
    }

    fn parse(&self, source: &SourceFile<'_>) -> Result<ProjectFragment> {
        Ok(ProjectFragment {
            config: normalize::document(source, false)?,
        })
    }

    fn parse_meta(&self, source: &SourceFile<'_>) -> Result<MetaModel> {
        let (imports, model) = self.parse_meta_document(source)?;
        if !imports.is_empty() {
            return Err(super::invalid(
                Some(source.path),
                "use parse_meta_document for imports".into(),
            ));
        }
        Ok(model)
    }

    fn parse_meta_document(&self, source: &SourceFile<'_>) -> Result<(Vec<PathBuf>, MetaModel)> {
        let c = normalize::document(source, true)?;
        Ok((
            c.imports,
            MetaModel {
                enums: c.enums,
                structs: c.structs,
                tables: c.tables,
                asset_kinds: c.asset_kinds,
                declaration_sources: c.declaration_sources,
            },
        ))
    }
}

fn location(source: &SourceFile<'_>, at: Marker) -> DiagnosticLocation {
    DiagnosticLocation {
        source_path: Some(source.path.to_owned()),
        source_row_number: Some(at.line()),
        source_column_number: Some(at.col() + 1),
        ..Default::default()
    }
}

fn error(
    source: &SourceFile<'_>,
    at: Marker,
    msg: impl Into<String>,
    related: Option<Marker>,
) -> ConfigForgeError {
    let mut d = Diagnostic::new(
        CF_PROJECT_INVALID_CONFIG,
        DiagnosticSeverity::Error,
        msg.into(),
        location(source, at),
    );
    if let Some(other) = related {
        d.related_locations.push(location(source, other))
    }
    ConfigForgeError::from_diagnostic(d)
}
