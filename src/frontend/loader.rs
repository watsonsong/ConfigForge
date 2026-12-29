// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use crate::{
    ConfigForgeError, FrontendRegistry, Result,
    meta::{MetaModel, meta_diagnostics_to_report},
};

impl MetaModel {
    /// Parses a TOML Meta document and validates it before returning the owned raw model.
    ///
    /// The returned [`MetaModel`] is still the serde-owned raw schema, but loading has
    /// already run `link()` to catch link-time and structural diagnostics. Callers that
    /// already have a raw model from another source should use [`MetaModel::finish_loading`]
    /// to apply the same contract, or [`MetaModel::link`] when they need a borrowed linked view.
    pub fn from_toml_str(input: &str) -> Result<Self> {
        super::toml_input::parse_str(input)?.finish_loading()
    }

    /// Loads a Meta file from disk and validates it before returning the owned raw model.
    ///
    /// See [`MetaModel::from_toml_str`] for the raw-vs-linked lifecycle contract.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_paths([path])
    }

    /// Loads, merges, and validates multiple Meta files before returning the owned raw model.
    ///
    /// Explicit paths define declaration order, not visibility. Resolve each file’s direct
    /// imports before merging. Validation then runs on the merged
    /// model so duplicate names and cross-file references are checked as one schema.
    pub fn from_paths<I, P>(paths: I) -> Result<Self>
    where
        I: IntoIterator<Item = P>,
        P: AsRef<Path>,
    {
        Self::from_paths_with_registry(paths, &FrontendRegistry::default())
    }

    /// Parse standalone files independently, then merge and link once.
    pub fn from_paths_with_registry<I: IntoIterator<Item = P>, P: AsRef<Path>>(
        paths: I,
        registry: &FrontendRegistry,
    ) -> Result<Self> {
        Self::from_paths_with_policy(paths, registry, Default::default())
    }

    /// Apply one policy to every standalone file and its imports.
    pub fn from_paths_with_policy<I: IntoIterator<Item = P>, P: AsRef<Path>>(
        paths: I,
        registry: &FrontendRegistry,
        policy: super::ProjectLoadPolicy,
    ) -> Result<Self> {
        let mut graph = super::ModuleGraph::default();
        let mut roots = Vec::new();
        for path in paths {
            roots.push(graph.discover(
                path.as_ref(),
                &|path| registry.read_meta(path, policy.format),
                policy.input,
            )?);
        }
        let (meta, _) = graph.resolve(&roots, None)?;
        meta.finish_loading()
    }

    /// Validates an already constructed raw Meta model and returns it unchanged on success.
    ///
    /// This is useful for callers that assemble `MetaModel` programmatically but still want
    /// the same load-time validation performed by `from_toml_str` / `from_path`.
    pub fn finish_loading(self) -> Result<Self> {
        finish_loading_model(self)
    }
}

fn finish_loading_model(model: MetaModel) -> Result<MetaModel> {
    if let Err(diagnostics) = model.link() {
        return Err(ConfigForgeError::MetaValidation(
            meta_diagnostics_to_report(diagnostics),
        ));
    }
    Ok(model)
}
