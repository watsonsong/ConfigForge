// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod normalize;
mod shorthand;
use super::{ProjectConfig, SourceFile};
use crate::{
    ConfigForgeError, ConfigValue as Value, Diagnostic, DiagnosticLocation, DiagnosticSeverity,
    MetaModel, diagnostic::code::CF_PROJECT_INVALID_CONFIG,
};
pub(super) use normalize::{document, editor_document};

#[derive(Clone, Copy)]
pub(super) struct Marker {
    pub line: usize,
    pub column: usize,
}
pub(in crate::frontend) struct Node {
    pub at: Marker,
    pub data: Data,
}

pub(in crate::frontend) enum Data {
    Scalar(Value),
    List(Vec<Node>),
    Map(Vec<(String, Marker, Node)>),
}

pub(super) fn location(source: &SourceFile<'_>, at: Marker) -> DiagnosticLocation {
    DiagnosticLocation {
        source_path: Some(source.path.to_owned()),
        source_row_number: Some(at.line),
        source_column_number: Some(at.column),
        ..Default::default()
    }
}

pub(super) fn error(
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
pub(super) fn meta(c: ProjectConfig) -> (Vec<std::path::PathBuf>, MetaModel) {
    (
        c.imports,
        MetaModel {
            enums: c.enums,
            structs: c.structs,
            tables: c.tables,
            asset_kinds: c.asset_kinds,
            declaration_sources: c.declaration_sources,
        },
    )
}
