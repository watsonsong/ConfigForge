// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::wire::{PresenceSlot, write_optional_bitmap};
use crate::{Result, meta::LinkedFieldMeta};

/// Rows store present values in lexical order. For a complete row
/// the permutation back to wire order and the presence bits are invariant.
pub(super) struct CompleteLayout<'a> {
    names: Vec<&'a str>,
    pub(super) positions: Vec<usize>,
    pub(super) bitmap: Vec<u8>,
}

impl<'a> CompleteLayout<'a> {
    pub(super) fn plan(fields: &[&'a LinkedFieldMeta<'_>]) -> Result<Option<Self>> {
        if fields.is_empty() {
            return Ok(None);
        }
        let mut names = fields
            .iter()
            .map(|f| f.meta.name.as_str())
            .collect::<Vec<_>>();
        names.sort_unstable();
        let positions = fields
            .iter()
            .map(|f| {
                names
                    .binary_search(&f.meta.name.as_str())
                    .expect("field from this layout")
            })
            .collect();
        let mut bitmap = Vec::new();
        write_optional_bitmap(
            &mut bitmap,
            fields.iter().map(|f| PresenceSlot::field(f, true)),
        )?;
        Ok(Some(Self {
            names,
            positions,
            bitmap,
        }))
    }

    pub(super) fn matches<'b>(&self, keys: impl ExactSizeIterator<Item = &'b str>) -> bool {
        keys.len() == self.names.len() && keys.eq(self.names.iter().copied())
    }
}
