// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    borrow::Borrow,
    collections::BTreeMap,
    ops::{Bound, Index, RangeBounds},
    sync::Arc,
};

/// Raw field paths in lexical order, shared by rows with the same source header.
#[derive(Clone, Default, Eq)]
pub struct DataRow {
    keys: Arc<Vec<String>>,
    values: Arc<Vec<String>>,
    offset: usize,
}

impl PartialEq for DataRow {
    fn eq(&self, other: &Self) -> bool {
        self.keys == other.keys && self.slice() == other.slice()
    }
}

impl std::fmt::Debug for DataRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataRow")
            .field("keys", &self.keys)
            .field("values", &self.slice())
            .finish()
    }
}

/// Original cell spelling, independent of subsequent raw row edits.
/// A cell keeps its bounded block of rows alive. Derived text (e.g. JSON children) owns its bytes.
#[derive(Clone)]
pub struct RawText(Storage);

#[derive(Clone)]
enum Storage {
    Cell(Arc<Vec<String>>, usize),
    Owned(Box<str>),
    // Fit short derived tokens into the space already needed by Cell.
    Inline([u8; 22], u8),
}

impl RawText {
    pub(super) fn derived(text: &str) -> Self {
        let mut bytes = [0; 22];
        if text.len() > bytes.len() {
            return Self(Storage::Owned(text.into()));
        }
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Self(Storage::Inline(bytes, text.len() as u8))
    }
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
            Storage::Inline(bytes, len) => {
                std::str::from_utf8(&bytes[..*len as usize]).expect("copied UTF-8 token")
            }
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
    block: Vec<String>,
    text_bytes: usize,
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
            block: Vec::new(),
            text_bytes: 0,
        }
    }

    // Limit retention by both number of cells and text size. Wide or oversized
    // rows keep their own allocation. Never clone a block on a single edit.
    pub(super) fn push(
        &mut self,
        rows: &mut Vec<DataRow>,
        values: impl Iterator<Item = String>,
        bytes: usize,
    ) {
        let width = self.keys.len();
        let count = (1024 / width).clamp(1, 64);
        if self.text_bytes + bytes > 65536 {
            self.flush(rows);
        }
        if self.block.is_empty() {
            self.block
                .reserve_exact(if bytes > 65536 { width } else { count * width });
        }
        let start = self.block.len();
        self.block.extend(values);
        assert_eq!(self.block.len() - start, width);
        for &(i, j) in &self.swaps {
            self.block.swap(start + i, start + j);
        }
        self.text_bytes += bytes;
        if self.block.len() >= count * width || self.text_bytes >= 65536 {
            self.flush(rows);
        }
    }

    pub(super) fn flush(&mut self, rows: &mut Vec<DataRow>) {
        if self.block.is_empty() {
            return;
        }
        self.text_bytes = 0;
        let mut block = std::mem::take(&mut self.block);
        block.shrink_to_fit();
        let values = Arc::new(block);
        for offset in (0..values.len()).step_by(self.keys.len()) {
            rows.push(DataRow {
                keys: self.keys.clone(),
                values: values.clone(),
                offset,
            });
        }
    }
}

impl DataRow {
    pub fn new() -> Self {
        Self::default()
    }

    fn slice(&self) -> &[String] {
        &self.values[self.offset..self.offset + self.keys.len()]
    }

    fn detach(&mut self) -> &mut Vec<String> {
        if self.keys.len() != self.values.len() {
            self.values = Arc::new(self.slice().to_vec());
            self.offset = 0;
        }
        Arc::make_mut(&mut self.values)
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn keys(&self) -> std::slice::Iter<'_, String> {
        self.keys.iter()
    }

    pub fn values(&self) -> std::slice::Iter<'_, String> {
        self.slice().iter()
    }

    pub fn iter(&self) -> <&Self as IntoIterator>::IntoIter {
        self.into_iter()
    }

    fn position(&self, key: &str) -> Result<usize, usize> {
        self.keys.binary_search_by(|k| k.as_str().cmp(key))
    }

    pub fn get(&self, key: &str) -> Option<&String> {
        self.position(key)
            .ok()
            .map(|i| &self.values[self.offset + i])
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
        let index = self.offset + index;
        (!self.values[index].trim().is_empty())
            .then(|| RawText(Storage::Cell(self.values.clone(), index)))
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut String> {
        self.position(key).ok().map(|i| &mut self.detach()[i])
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_ok()
    }

    pub fn insert(&mut self, key: String, value: String) -> Option<String> {
        match self.position(&key) {
            Ok(i) => Some(std::mem::replace(&mut self.detach()[i], value)),
            Err(i) => {
                self.detach().insert(i, value);
                Arc::make_mut(&mut self.keys).insert(i, key);
                None
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        let i = self.position(key).ok()?;
        let value = self.detach().remove(i);
        Arc::make_mut(&mut self.keys).remove(i);
        Some(value)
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
        self.keys[start..end].iter().zip(&self.slice()[start..end])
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
            offset: 0,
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
        let values = if self.keys.len() == self.values.len() {
            Arc::unwrap_or_clone(self.values)
        } else {
            self.slice().to_vec()
        };
        Arc::unwrap_or_clone(self.keys).into_iter().zip(values)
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
        let mut layout = RowLayout::new(["z", "a", "b", "道具[1]"].into_iter().map(str::to_owned));
        let mut rows = Vec::new();
        for values in [["01", " ", "", "42"], ["02", "a", "b", "99"]] {
            layout.push(&mut rows, values.into_iter().map(str::to_owned), 6);
        }
        layout.flush(&mut rows);
        let second = rows.pop().unwrap();
        let mut first = rows.pop().unwrap();
        assert!(Arc::ptr_eq(&first.values, &second.values));
        assert_eq!(second.clone().into_iter().collect::<DataRow>(), second);
        assert_eq!(&*second.non_empty_cell("z").unwrap(), "02");
        assert!(!format!("{first:?}").contains("99"));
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
    fn block_boundaries_preserve_offsets_and_detach_only_the_edited_row() {
        let mut layout = RowLayout::new(["value".into(), "id".into()].into_iter());
        let mut rows = Vec::new();
        for n in 0..130 {
            let value = if n == 65 {
                "x".repeat(65537)
            } else {
                format!("row-{n}")
            };
            let bytes = value.len() + n.to_string().len();
            layout.push(&mut rows, [value, n.to_string()].into_iter(), bytes);
        }
        layout.flush(&mut rows);
        assert_eq!(rows.len(), 130);
        assert!(Arc::ptr_eq(&rows[0].values, &rows[63].values));
        assert!(!Arc::ptr_eq(&rows[63].values, &rows[64].values));
        assert_eq!(rows[65].values.len(), 2);
        assert_eq!(rows[66]["id"], "66");
        let last = rows[129].non_empty_cell_at("value", Some(1)).unwrap();
        let mut edited = rows[129].clone();
        edited.get_mut("value").unwrap().clear();
        assert_eq!(edited.values.len(), 2);
        assert_eq!(edited.remove("id").unwrap(), "129");
        assert_eq!(rows[129]["id"], "129");
        assert!(rows[129].range("id".to_owned()..).eq(rows[129].iter()));
        drop(rows);
        assert_eq!(&*last, "row-129");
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
