// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod lexer;
pub(crate) use lexer::{editor_tokens, identifier as cfs_identifier};
pub(super) mod syntax;
use super::{
    ConfigFrontend, FrontendDescriptor, ProjectFragment, SourceFile, domain, domain::error,
};
use crate::{MetaModel, Result};
use std::path::PathBuf;

pub struct CfsFrontend;

impl ConfigFrontend for CfsFrontend {
    fn descriptor(&self) -> FrontendDescriptor {
        FrontendDescriptor {
            id: "cfs",
            extensions: &["cfs"],
        }
    }

    fn parse(&self, source: &SourceFile<'_>) -> Result<ProjectFragment> {
        Ok(ProjectFragment {
            config: domain::document(source, syntax::parse(source)?, false)?,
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
        let c = domain::document(source, syntax::parse(source)?, true)?;
        Ok(domain::meta(c))
    }
}

// Keep the shared Meta model and all non-CFS frontends in their native spelling.
const WIDTHS: &[(&str, &str)] = &[
    ("i32", "int32"),
    ("u32", "uint32"),
    ("i64", "int64"),
    ("u64", "uint64"),
];

pub(crate) fn cfs_scalar(model: &str) -> &str {
    WIDTHS
        .iter()
        .find(|(_, full)| *full == model)
        .map_or(model, |(short, _)| short)
}

pub(crate) fn cfs_type_reserved(name: &str) -> bool {
    name == "list" || model_scalar(name) != name
}

fn model_scalar(source: &str) -> &str {
    WIDTHS
        .iter()
        .find(|(short, _)| *short == source)
        .map_or(source, |(_, full)| full)
}
