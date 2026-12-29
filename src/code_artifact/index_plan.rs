// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::CodeIndex;

/// Build strategy for backends that finalize ordered entries after collecting rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IndexBuildPlan {
    Ordered { check_duplicates: bool },
    InsertUnique,
    GroupRows,
}

impl CodeIndex {
    pub(crate) fn build_plan(&self) -> IndexBuildPlan {
        match (self.ordered, self.unique) {
            (true, check_duplicates) => IndexBuildPlan::Ordered { check_duplicates },
            (false, true) => IndexBuildPlan::InsertUnique,
            (false, false) => IndexBuildPlan::GroupRows,
        }
    }
}

pub(crate) fn ordered_builds(indexes: &[CodeIndex]) -> impl Iterator<Item = (&CodeIndex, bool)> {
    indexes.iter().filter_map(|index| match index.build_plan() {
        IndexBuildPlan::Ordered { check_duplicates } => Some((index, check_duplicates)),
        _ => None,
    })
}

pub(crate) fn grouped_builds(indexes: &[CodeIndex]) -> impl Iterator<Item = &CodeIndex> {
    indexes
        .iter()
        .filter(|index| index.build_plan() == IndexBuildPlan::GroupRows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_uniqueness_is_checked_after_collection_and_groups_exclude_ordered_indexes() {
        let indexes = [(true, false), (false, true), (true, true), (false, false)].map(
            |(ordered, unique)| CodeIndex {
                name: String::new(),
                order_by: Vec::new(),
                weight: None,
                ordered,
                unique,
                primary: false,
                fields: vec![],
                ..Default::default()
            },
        );
        assert_eq!(indexes[1].build_plan(), IndexBuildPlan::InsertUnique);
        assert_eq!(
            ordered_builds(&indexes).collect::<Vec<_>>(),
            [(&indexes[0], false), (&indexes[2], true)]
        );
        assert_eq!(grouped_builds(&indexes).collect::<Vec<_>>(), [&indexes[3]]);
    }
}
