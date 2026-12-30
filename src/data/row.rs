// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    borrow::Borrow,
    collections::BTreeMap,
    ops::{Bound, Index, RangeBounds},
    sync::Arc,
};

/// Raw field paths in lexical order, shared by rows with the same source header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataRow {
    keys: Arc<Vec<String>>,
    values: Arc<Vec<String>>,
}

/// Original cell spelling, independent of subsequent raw row edits.
/// A cell keeps the whole row alive. Derived text (e.g. JSON children) owns its bytes.
#[derive(Clone)]
pub struct RawText(Storage);

#[derive(Clone)]
enum Storage {
    Cell(Arc<Vec<String>>, usize),
    Owned(Box<str>),
}

impl From<String> for RawText {
    fn from(value: String) -> Self {
        Self(Storage::Owned(value.into_boxed_str()))
    }
}

impl std::ops::Deref for RawText {
    type Target = str;
    fn deref(&self) -> &str {
        match &self.0 {
            Storage::Cell(values, i) => &values[*i],
            Storage::Owned(text) => text,
        }
    }
}

impl std::fmt::Debug for RawText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}

impl PartialEq for RawText {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
impl Eq for RawText {}

/// Precompute the permutation once. Readers still parse cells in physical order.
pub(super) struct RowLayout {
    keys: Arc<Vec<String>>,
    swaps: Vec<(usize, usize)>,
}

impl RowLayout {
    pub(super) fn new(names: impl Iterator<Item = String>) -> Self {
        let mut names = names.enumerate().collect::<Vec<_>>();
        names.sort_unstable_by(|a, b| a.1.cmp(&b.1));
        let (mut order, keys): (Vec<_>, Vec<_>) = names.into_iter().unzip();
        let mut swaps = Vec::new();
        for i in 0..order.len() {
            while order[i] != i {
                let j = order[i];
                order.swap(i, j);
                swaps.push((i, j));
            }
        }
        swaps.reverse();
        Self {
            keys: Arc::new(keys),
            swaps,
        }
    }

    pub(super) fn row(&self, mut values: Vec<String>) -> DataRow {
        assert_eq!(values.len(), self.keys.len());
        for &(i, j) in &self.swaps {
            values.swap(i, j);
        }
        DataRow {
            keys: self.keys.clone(),
            values: Arc::new(values),
        }
    }
}

impl DataRow {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn keys(&self) -> std::slice::Iter<'_, String> {
        self.keys.iter()
    }

    pub fn values(&self) -> std::slice::Iter<'_, String> {
        self.values.iter()
    }

    pub fn iter(&self) -> <&Self as IntoIterator>::IntoIter {
        self.into_iter()
    }

    fn position(&self, key: &str) -> Result<usize, usize> {
        self.keys.binary_search_by(|k| k.as_str().cmp(key))
    }

    pub fn get(&self, key: &str) -> Option<&String> {
        self.position(key).ok().map(|i| &self.values[i])
    }

    pub(super) fn non_empty_cell(&self, key: &str) -> Option<RawText> {
        self.non_empty_cell_at(key, None)
    }

    pub(super) fn non_empty_cell_at(&self, key: &str, slot: Option<usize>) -> Option<RawText> {
        // Target filtering, sparse rows and expanded fields can shift the
        // sorted slot. Never read it unless the full key matches this row.
        let index = match slot {
            Some(i) if self.keys.get(i).is_some_and(|name| name == key) => i,
            _ => self.position(key).ok()?,
        };
        (!self.values[index].trim().is_empty())
            .then(|| RawText(Storage::Cell(self.values.clone(), index)))
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut String> {
        self.position(key)
            .ok()
            .map(|i| &mut Arc::make_mut(&mut self.values)[i])
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_ok()
    }

    pub fn insert(&mut self, key: String, value: String) -> Option<String> {
        match self.position(&key) {
            Ok(i) => Some(std::mem::replace(
                &mut Arc::make_mut(&mut self.values)[i],
                value,
            )),
            Err(i) => {
                Arc::make_mut(&mut self.keys).insert(i, key);
                Arc::make_mut(&mut self.values).insert(i, value);
                None
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        let i = self.position(key).ok()?;
        Arc::make_mut(&mut self.keys).remove(i);
        Some(Arc::make_mut(&mut self.values).remove(i))
    }

    pub fn range<Q: Ord + ?Sized, R: RangeBounds<Q>>(
        &self,
        bounds: R,
    ) -> <&Self as IntoIterator>::IntoIter
    where
        String: Borrow<Q>,
    {
        let lower = |q: &Q| self.keys.partition_point(|k| k.borrow() < q);
        let upper = |q: &Q| self.keys.partition_point(|k| k.borrow() <= q);
        let start = match bounds.start_bound() {
            Bound::Unbounded => 0,
            Bound::Included(q) => lower(q),
            Bound::Excluded(q) => upper(q),
        };
        let end = match bounds.end_bound() {
            Bound::Unbounded => self.len(),
            Bound::Included(q) => upper(q),
            Bound::Excluded(q) => lower(q),
        };
        self.keys[start..end].iter().zip(&self.values[start..end])
    }
}

impl Index<&str> for DataRow {
    type Output = String;
    fn index(&self, key: &str) -> &String {
        self.get(key).expect("missing raw field")
    }
}

impl FromIterator<(String, String)> for DataRow {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> Self {
        Self::from(iter.into_iter().collect::<BTreeMap<_, _>>())
    }
}

impl From<BTreeMap<String, String>> for DataRow {
    fn from(map: BTreeMap<String, String>) -> Self {
        let (keys, values) = map.into_iter().unzip();
        Self {
            keys: Arc::new(keys),
            values: Arc::new(values),
        }
    }
}

impl<const N: usize> From<[(String, String); N]> for DataRow {
    fn from(entries: [(String, String); N]) -> Self {
        entries.into_iter().collect()
    }
}

impl<'a> IntoIterator for &'a DataRow {
    type Item = (&'a String, &'a String);
    type IntoIter = std::iter::Zip<std::slice::Iter<'a, String>, std::slice::Iter<'a, String>>;
    fn into_iter(self) -> Self::IntoIter {
        self.keys().zip(self.values())
    }
}

impl IntoIterator for DataRow {
    type Item = (String, String);
    type IntoIter = std::iter::Zip<std::vec::IntoIter<String>, std::vec::IntoIter<String>>;
    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.keys)
            .into_iter()
            .zip(Arc::unwrap_or_clone(self.values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_preserves_only_the_selected_spelling_in_debug_and_equality() {
        let mut row = DataRow::from([
            ("a".into(), "neighbor".into()),
            ("b".into(), " 01 ".into()),
            ("c".into(), "  ".into()),
        ]);
        assert!(row.non_empty_cell("missing").is_none());
        assert!(row.non_empty_cell("c").is_none());
        let text = row.non_empty_cell("b").unwrap();
        let snapshot = text.clone();
        row.remove("a");
        row.get_mut("b").unwrap().clear();
        row.insert("aa".into(), "new".into());
        assert_eq!(text, RawText::from(" 01 ".to_owned()));
        assert_eq!(format!("{snapshot:?}"), "\" 01 \"");
        assert_eq!(&*text, " 01 ");
        assert!(std::mem::size_of::<Option<RawText>>() <= std::mem::size_of::<Option<String>>());
    }

    #[test]
    fn physical_order_and_mutations_preserve_field_alignment() {
        let layout = RowLayout::new(["z", "a", "b", "道具[1]"].into_iter().map(str::to_owned));
        let mut first = layout.row(vec!["01".into(), " ".into(), "".into(), "42".into()]);
        let second = layout.row(vec!["02".into(), "a".into(), "b".into(), "99".into()]);
        assert_eq!(first.keys().collect::<Vec<_>>(), ["a", "b", "z", "道具[1]"]);
        assert_eq!(first.values().collect::<Vec<_>>(), [" ", "", "01", "42"]);
        assert_eq!(
            first.insert("b".into(), "default".into()),
            Some(String::new())
        );
        first.get_mut("a").unwrap().push('x');
        assert!(Arc::ptr_eq(&first.keys, &second.keys));
        first.insert("c".into(), "new".into());
        assert!(!Arc::ptr_eq(&first.keys, &second.keys));
        assert_eq!(first.remove("a").as_deref(), Some(" x"));
        assert_eq!(first["z"], "01");
        assert_eq!(second["a"], "a");
        assert_eq!(second["b"], "b");
        assert!(!second.contains_key("c"));
        assert_eq!(
            first.into_iter().collect::<BTreeMap<_, _>>()["道具[1]"],
            "42"
        );
    }

    #[test]
    fn range_matches_sorted_map_for_unicode_and_missing_bounds() {
        use Bound::*;
        let row = DataRow::from([
            ("a".into(), "1".into()),
            ("b".into(), "2".into()),
            ("a".into(), "3".into()),
            ("道具".into(), "4".into()),
        ]);
        let map = row.clone().into_iter().collect::<BTreeMap<_, _>>();
        assert_eq!(row["a"], "3");
        assert_eq!(row.iter().count(), 3);
        for bounds in [
            (Unbounded, Included("b")),
            (Excluded("a"), Excluded("道具")),
            (Included("c"), Unbounded),
        ] {
            assert!(row.range::<str, _>(bounds).eq(map.range::<str, _>(bounds)));
        }
    }
}
