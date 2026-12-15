// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{CodeModel, CodeTable};

/// Eager constructors and preload accessors must visit the same target-visible
/// tables in model order. Linking is a separate pass, never a load dependency.
pub(crate) struct LoadingPlan<'a> {
    tables: &'a [CodeTable],
}

impl CodeModel {
    pub(crate) fn loading_plan(&self) -> LoadingPlan<'_> {
        LoadingPlan {
            tables: &self.tables,
        }
    }
}

impl<'a> LoadingPlan<'a> {
    pub(crate) fn tables(&self) -> &'a [CodeTable] {
        self.tables
    }

    /// Positional constructors must agree with both eager and preloaded arguments.
    pub(crate) fn arguments(&self) -> impl Iterator<Item = (&'a CodeTable, bool)> {
        let count = self.tables.len();
        self.tables
            .iter()
            .enumerate()
            .map(move |(i, table)| (table, i + 1 == count))
    }
}

/// Synchronous cache misses use the language's ordinary early exit (Result,
/// throw, etc.). Only a fully validated value can be published. An early exit
/// leaves the slot empty so the next access retries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LazyLoadStep {
    LoadAndValidate,
    Publish,
}

impl LazyLoadStep {
    pub(crate) const ON_MISS: [Self; 2] = [Self::LoadAndValidate, Self::Publish];
}
