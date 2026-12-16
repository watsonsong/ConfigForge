// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::common::{
    ScalarFieldKind, field_value, linked_field, optional_string_array, required_string,
    scalar_field_kind, validate_allowed_params,
};
use super::{Run, invalid};
use crate::{
    Result,
    meta::{LinkedTableMeta, ValidatorMeta},
};
use std::collections::{BTreeMap, HashSet};

const KIND: &str = "placeholder";
pub(super) struct Spec {
    source: String,
    translations: Vec<String>,
}

impl Spec {
    pub(super) fn compile(meta: &ValidatorMeta, table: &LinkedTableMeta<'_>) -> Result<Self> {
        validate_allowed_params(KIND, meta, &["source", "translations"])?;
        let source = required_string(meta, KIND, "source")?;
        let translations = optional_string_array(meta, KIND, "translations")?.unwrap_or_default();
        let mut seen = HashSet::new();
        if translations.is_empty() {
            return Err(invalid(KIND, "translations", "a nonempty array"));
        }
        for name in std::iter::once(&source).chain(&translations) {
            if !seen.insert(name)
                || !matches!(
                    scalar_field_kind(linked_field(table, KIND, name)?),
                    Some(ScalarFieldKind::String | ScalarFieldKind::Text)
                )
            {
                return Err(invalid(KIND, name, "distinct string or text fields"));
            }
        }
        Ok(Self {
            source,
            translations,
        })
    }
    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !run.operands_visible(
            std::iter::once(self.source.as_str())
                .chain(self.translations.iter().map(String::as_str)),
        ) {
            return;
        }
        for (i, row) in run.view.visible_rows.iter().enumerate() {
            if run.view.field_error(row.row_index, &self.source).is_some() {
                continue;
            }
            let source = field_value(run.view, i, &self.source);
            let expected = match parse(&source) {
                Ok(map) => map,
                Err(pos) => {
                    run.issues.push(run.issue(
                        run.location(i, &self.source),
                        format!("invalid source syntax at byte {pos}"),
                        "valid placeholders".into(),
                    ));
                    continue;
                }
            };
            for field in &self.translations {
                if run.view.field_error(row.row_index, field).is_some() {
                    continue;
                }
                let translation = field_value(run.view, i, field);
                let actual = match parse(&translation) {
                    Ok(map) if map == expected => continue,
                    Ok(map) => format!(
                        "missing {:?}, extra {:?}",
                        difference(&expected, &map),
                        difference(&map, &expected)
                    ),
                    Err(pos) => format!("invalid translation syntax at byte {pos}"),
                };
                let mut issue = run.issue(
                    run.location(i, field),
                    actual,
                    format!("{} placeholders {expected:?}", self.source),
                );
                issue.related_locations.push(run.location(i, &self.source));
                run.issues.push(issue);
            }
        }
    }
}

type Counts<'a> = BTreeMap<&'a str, usize>;
fn difference<'a>(left: &Counts<'a>, right: &Counts<'_>) -> Counts<'a> {
    left.iter()
        .filter_map(|(&key, &n)| {
            let delta = n.saturating_sub(right.get(key).copied().unwrap_or_default());
            (delta > 0).then_some((key, delta))
        })
        .collect()
}

// Byte positions are UTF-8 boundaries because delimiters are ASCII.
fn parse(text: &str) -> std::result::Result<Counts<'_>, usize> {
    let mut counts = Counts::new();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !matches!(c, '{' | '}') {
            continue;
        }
        if chars.next_if(|(_, next)| *next == c).is_some() {
            continue;
        }
        if c == '}' {
            return Err(i);
        }
        let (end, _) = chars.find(|(_, v)| *v == '}').ok_or(i)?;
        let name = &text[i + 1..end];
        let valid = match name.as_bytes().first() {
            Some(b'0'..=b'9') => name.bytes().all(|b| b.is_ascii_digit()),
            Some(_) => name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            None => false,
        };
        if !valid {
            return Err(i);
        }
        *counts.entry(name).or_default() += 1;
    }
    Ok(counts)
}

#[test]
fn token_grammar() {
    assert_eq!(
        parse("奖励 {{item}} {{{_item2}}} {0}{0}"),
        Ok(BTreeMap::from([("_item2", 1), ("0", 2)]))
    );
    for bad in ["{}", "}", "{", "{a b}", "{1a}", "{名字}", "{a{b}", "{{}"] {
        assert!(parse(bad).is_err());
    }
}
