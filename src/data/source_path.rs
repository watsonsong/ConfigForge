// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::DataRow;
use crate::meta::{LinkedFieldMeta, VectorFormat};

pub(crate) fn is_expanded_vector_component(field: &LinkedFieldMeta<'_>, component: &str) -> bool {
    field.meta.vector_format == Some(VectorFormat::Expanded)
        && field
            .primitive_type()
            .is_some_and(|primitive| primitive.vector_dimension().is_some())
        && !component.contains('.')
        && field
            .meta
            .vector_component_names()
            .iter()
            .any(|name| name == component)
}

fn indexed_cell_iter<'a>(
    row: &'a DataRow,
    field_path: &str,
) -> impl Iterator<Item = (usize, &'a str, &'a str)> {
    use std::ops::Bound::{Included, Unbounded};

    let prefix = format!("{field_path}[");
    let prefix_len = prefix.len();
    row.range::<str, _>((Included(prefix.as_str()), Unbounded))
        .take_while(move |(key, _)| key.starts_with(&prefix))
        .filter_map(move |(key, raw)| {
            let suffix = key.get(prefix_len..)?;
            let index = parse_index(suffix.strip_suffix(']')?)?;
            Some((index, raw.as_str(), key.as_str()))
        })
}

pub(crate) fn has_indexed_list_cells(row: &DataRow, field_path: &str) -> bool {
    indexed_cell_iter(row, field_path).next().is_some()
}

pub(crate) fn indexed_list_cells<'a>(
    row: &'a DataRow,
    field_path: &str,
) -> Vec<(usize, &'a str, &'a str)> {
    let mut cells = indexed_cell_iter(row, field_path).collect::<Vec<_>>();
    cells.sort_by_key(|(index, _, _)| *index);
    cells
}

fn parse_index(index_text: &str) -> Option<usize> {
    if index_text.is_empty()
        || !index_text
            .chars()
            .all(|character| character.is_ascii_digit())
    {
        return None;
    }
    index_text.parse().ok()
}

pub(crate) fn parse_list_element_path(path: &str) -> Option<(&str, usize)> {
    let open = path.rfind('[')?;
    let close = path.strip_suffix(']')?;
    let field_path = &path[..open];
    let index_text = &close[open + 1..];
    if field_path.is_empty() {
        return None;
    }
    Some((field_path, parse_index(index_text)?))
}

pub(crate) fn list_element_path(field_path: &str, index: usize) -> String {
    format!("{field_path}[{index}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_cells_match_the_exact_path_and_sort_numerically() {
        let row = DataRow::from_iter(
            [
                "a.items[10]",
                "a.items[2]",
                "a.items[2][3]",
                "items[1]",
                "a.items[-1]",
            ]
            .map(|key| (key.to_owned(), String::from("v"))),
        );
        let cells = indexed_list_cells(&row, "a.items");
        assert_eq!(cells.iter().map(|cell| cell.0).collect::<Vec<_>>(), [2, 10]);
        for (index, _, path) in cells {
            assert_eq!(parse_list_element_path(path), Some(("a.items", index)));
            assert_eq!(list_element_path("a.items", index), path);
        }
    }

    #[test]
    fn invalid_indices_are_not_list_elements() {
        for path in [
            "[1]",
            "x[]",
            "x[+1]",
            "x[ 2]",
            "x[1].y",
            "x[18446744073709551616]",
        ] {
            assert_eq!(parse_list_element_path(path), None, "{path}");
        }
    }

    #[test]
    fn indexed_presence_skips_invalid_keys_and_preserves_empty_cells() {
        let mut row = DataRow::from_iter(
            [
                "道具[]",
                "道具[-1]",
                "道具[1].id",
                "道具[2][0]",
                "道具名[1]",
            ]
            .map(|key| (key.to_owned(), String::new())),
        );
        assert!(!has_indexed_list_cells(&row, "道具"));
        row.insert("道具[3]".into(), String::new());
        row.insert("道具[03]".into(), "x".into());
        assert!(has_indexed_list_cells(&row, "道具"));
        assert_eq!(
            indexed_list_cells(&row, "道具"),
            [(3, "x", "道具[03]"), (3, "", "道具[3]")]
        );
    }

    #[test]
    #[ignore = "manual indexed list lookup benchmark, run with --release --ignored --nocapture"]
    fn benchmark_indexed_list_lookup() {
        use std::{hint::black_box, time::Instant};

        for width in [32, 2048] {
            let mut row =
                DataRow::from_iter((0..width).map(|i| (format!("field{i}"), String::new())));
            for i in 0..16 {
                row.insert(format!("items[{i}]"), "value".repeat(16));
            }
            let start = Instant::now();
            for _ in 0..10_000 {
                black_box(indexed_list_cells(black_box(&row), "items"));
            }
            let collect = start.elapsed();
            let start = Instant::now();
            for _ in 0..10_000 {
                for path in ["items", "absent"] {
                    black_box(has_indexed_list_cells(black_box(&row), path));
                }
            }
            eprintln!(
                "{width} unrelated fields, 10k iterations: collect {collect:?}, hit + miss {:?}",
                start.elapsed()
            );
        }
    }
}
