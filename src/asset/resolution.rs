// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;

use super::AssetResolver;
use crate::{Diagnostic, meta::TargetTags};

pub(crate) struct AssetResolution {
    pub(crate) canonical: Option<String>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

/// One configuration and tag set per validation. Locations belong to occurrences,
/// so only resolver diagnostics are shared, including negative lookups.
pub(crate) struct AssetResolutionCache<'a> {
    resolver: AssetResolver,
    tags: &'a TargetTags,
    entries: HashMap<(String, String), AssetResolution>,
}

impl<'a> AssetResolutionCache<'a> {
    pub(crate) fn new(resolver: AssetResolver, tags: &'a TargetTags) -> Self {
        Self {
            resolver,
            tags,
            entries: HashMap::new(),
        }
    }

    pub(crate) fn tags(&self) -> &'a TargetTags {
        self.tags
    }

    pub(crate) fn resolve(&mut self, kind: &str, value: &str) -> &AssetResolution {
        self.entries
            .entry((kind.to_owned(), value.to_owned()))
            .or_insert_with(|| {
                match self
                    .resolver
                    .resolve_for_target_with_diagnostics(kind, value, self.tags)
                {
                    Ok((asset, diagnostics)) => AssetResolution {
                        canonical: Some(asset.canonical_export_ref),
                        diagnostics,
                    },
                    Err(error) => AssetResolution {
                        canonical: None,
                        diagnostics: error.diagnostics(),
                    },
                }
            })
    }
}
