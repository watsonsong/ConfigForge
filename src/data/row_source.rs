// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{DataSourcePlan, RowSourceInfo, RowSourceTrace, SourceRole};

/// Metadata common to records read from one physical source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowSourceMetadata {
    pub source_index: usize,
    pub source_sheet: Option<String>,
    pub source_path: PathBuf,
    pub fragments: Vec<String>,
    pub source_role: SourceRole,
}

/// A stored row keeps its physical number even for sparse worksheets.
/// Editing shared fields through DerefMut detaches only the edited row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowSource {
    metadata: Arc<RowSourceMetadata>,
    pub source_row_number: usize,
    pub replaces: Option<Box<RowSourceTrace>>,
}

impl RowSourceMetadata {
    pub(super) fn base(path: &Path, sheet: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            source_index: 0,
            source_sheet: sheet.map(str::to_owned),
            source_path: path.to_owned(),
            fragments: Vec::new(),
            source_role: SourceRole::Base,
        })
    }

    pub(super) fn planned(index: usize, source: &DataSourcePlan) -> Arc<Self> {
        Arc::new(Self {
            source_index: index,
            source_sheet: source.sheet.clone(),
            source_path: source.path.clone(),
            fragments: source.fragments.clone(),
            source_role: source.role,
        })
    }

    pub(super) fn row(self: &Arc<Self>, source_row_number: usize) -> RowSource {
        RowSource {
            metadata: self.clone(),
            source_row_number,
            replaces: None,
        }
    }
}

impl Deref for RowSource {
    type Target = RowSourceMetadata;
    fn deref(&self) -> &Self::Target {
        &self.metadata
    }
}

impl DerefMut for RowSource {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.metadata)
    }
}

impl RowSource {
    pub fn trace(&self) -> RowSourceTrace {
        RowSourceTrace {
            source_index: self.source_index,
            source_sheet: self.source_sheet.clone(),
            source_path: self.source_path.clone(),
            source_row_number: self.source_row_number,
        }
    }

    // Custom providers can supply different metadata for every row. Share only
    // adjacent exact matches, keeping path spelling intact for diagnostics.
    pub(super) fn from_infos(infos: Vec<RowSourceInfo>) -> Vec<Self> {
        let mut rows: Vec<Self> = Vec::with_capacity(infos.len());
        for info in infos {
            rows.push(Self::from_info(info, rows.last()));
        }
        rows
    }

    fn from_info(info: RowSourceInfo, previous: Option<&Self>) -> Self {
        let fields = RowSourceMetadata {
            source_index: info.source_index,
            source_sheet: info.source_sheet,
            source_path: info.source_path,
            fragments: info.fragments,
            source_role: info.source_role,
        };
        let metadata = match previous {
            Some(row)
                if row.source_path.as_os_str() == fields.source_path.as_os_str()
                    && *row.metadata == fields =>
            {
                row.metadata.clone()
            }
            _ => Arc::new(fields),
        };
        Self {
            metadata,
            source_row_number: info.source_row_number,
            replaces: info.replaces.map(Box::new),
        }
    }
}

impl From<RowSourceInfo> for RowSource {
    fn from(info: RowSourceInfo) -> Self {
        Self::from_info(info, None)
    }
}

impl From<&RowSource> for RowSourceInfo {
    fn from(row: &RowSource) -> Self {
        Self {
            source_index: row.source_index,
            source_sheet: row.source_sheet.clone(),
            source_path: row.source_path.clone(),
            source_row_number: row.source_row_number,
            fragments: row.fragments.clone(),
            source_role: row.source_role,
            replaces: row.replaces.as_deref().cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_detach_only_the_changed_row() {
        let shared = RowSourceMetadata::base(Path::new("data.xlsx"), Some("Items"));
        let original = shared.row(3);
        let mut edited = shared.row(19);
        assert!(Arc::ptr_eq(&original.metadata, &edited.metadata));
        assert!(original.replaces.is_none());
        edited.source_path = "patch.xlsx".into();
        edited.fragments.push("bonus".into());
        edited.source_sheet = Some("Patch".into());
        edited.replaces = Some(Box::new(original.trace()));
        assert_eq!(original.source_path, Path::new("data.xlsx"));
        assert!(original.fragments.is_empty());
        assert_eq!(original.source_sheet.as_deref(), Some("Items"));
        assert_eq!(edited.source_row_number, 19);
        let owned = RowSourceInfo::from(&edited);
        assert_eq!(owned.replaces, Some(original.trace()));
        assert_eq!(RowSource::from(owned), edited);
        assert_eq!(size_of::<RowSource>(), 3 * size_of::<usize>());
    }

    #[test]
    fn explicit_sources_share_only_exact_metadata_and_retain_individual_history() {
        let template = RowSourceMetadata::base(Path::new("data/items.csv"), None);
        let first = RowSourceInfo::from(&template.row(7));
        let mut second = first.clone();
        second.source_row_number = 14;
        second.replaces = Some(first.trace());
        let mut third = second.clone();
        third.source_path = "data/./items.csv".into();
        let mut fourth = third.clone();
        fourth.source_index = 2;
        let infos = vec![first, second, third, fourth];
        let rows = RowSource::from_infos(infos.clone());
        assert!(Arc::ptr_eq(&rows[0].metadata, &rows[1].metadata));
        assert!(!Arc::ptr_eq(&rows[1].metadata, &rows[2].metadata));
        assert!(!Arc::ptr_eq(&rows[2].metadata, &rows[3].metadata));
        assert_eq!(
            rows[2].source_path.as_os_str(),
            infos[2].source_path.as_os_str()
        );
        assert_eq!(
            rows.iter().map(RowSourceInfo::from).collect::<Vec<_>>(),
            infos
        );
    }
}
