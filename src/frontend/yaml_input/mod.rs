// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

pub(super) mod syntax;
use super::{
    ConfigFrontend, FrontendDescriptor, ProjectFragment, SourceFile, domain, domain::error,
};
use crate::{MetaModel, Result};
use std::path::PathBuf;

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
