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

pub(crate) fn indexed_list_cells(row: &DataRow, field_path: &str) -> Vec<(usize, String, String)> {
    let mut cells = row
        .iter()
        .filter_map(|(key, raw)| {
            list_index_for_field_path(key, field_path)
                .map(|index| (index, raw.clone(), key.clone()))
        })
        .collect::<Vec<_>>();
    cells.sort_by_key(|(index, _, _)| *index);
    cells
}

fn list_index_for_field_path(key: &str, field_path: &str) -> Option<usize> {
    let suffix = key.strip_prefix(field_path)?.strip_prefix('[')?;
    parse_index(suffix.strip_suffix(']')?)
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
            assert_eq!(parse_list_element_path(&path), Some(("a.items", index)));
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
}
