// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::ExportValidationView;
use crate::{
    data::DataSet,
    meta::{LinkedMetaModel, TargetTags},
};

pub struct ValidationContext<'meta, 'data> {
    pub linked_meta: &'meta LinkedMetaModel<'meta>,
    pub target_tags: Option<TargetTags>,
    pub full_data_set: &'data DataSet,
    pub export_view: ExportValidationView<'meta, 'data>,
}

impl<'meta, 'data> ValidationContext<'meta, 'data> {
    pub fn new(
        linked_meta: &'meta LinkedMetaModel<'meta>,
        target_tags: Option<TargetTags>,
        full_data_set: &'data DataSet,
        export_view: ExportValidationView<'meta, 'data>,
    ) -> Self {
        Self {
            linked_meta,
            target_tags,
            full_data_set,
            export_view,
        }
    }
}
