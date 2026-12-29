// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Schema identifiers are scoped by declaration, never by matching arbitrary text.
use super::symbols::Positions;
use crate::{ProjectConfig, frontend::Scalar, validation::catalog};
use lsp_types::Range;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Space {
    Type,
    Table,
    Asset,
    SearchPath,
    Field(String),
    Relation(String),
    Index(String),
}

#[derive(Clone)]
pub(super) struct Site {
    pub space: Space,
    pub name: String,
    pub range: Option<Range>,
    pub declaration: bool,
}

struct IndexShape {
    unique: bool,
    width: usize,
}

#[derive(Default)]
pub(super) struct Index {
    shapes: HashMap<(String, String), IndexShape>,
    targets: HashMap<Range, Option<usize>>,
    pub sites: Vec<Site>,
    pub descriptions: HashMap<(Space, String), String>,
    pub inheritance: Vec<(Range, String)>,
    // A field path can enter an inline fragment, a typed fragment or a struct.
    pub children: HashMap<(String, String), String>,
    pub implicit: HashMap<(String, String), String>,
}

type Values<'a> = HashMap<&'a str, &'a str>;

impl Index {
    // Only explicit target_index sites are constrained here. The CLI resolves
    // default indexes, discriminator cases and type compatibility.
    pub fn target_error(
        &self,
        range: Range,
        owner: &Self,
        space: &Space,
        name: &str,
    ) -> Option<&'static str> {
        let Space::Index(table) = space else {
            return None;
        };
        let width = self.targets.get(&range)?;
        let shape = owner.shapes.get(&(table.clone(), name.to_owned()))?;
        if !shape.unique {
            Some("Non-unique foreign key target")
        } else if width.is_some_and(|w| w != shape.width) {
            Some("Foreign key column count mismatch for")
        } else {
            None
        }
    }

    pub fn build(pos: &Positions<'_>, config: &ProjectConfig, scalars: &[Scalar]) -> Self {
        let mut result = Self::default();
        for path in &config.assets.search_paths {
            result.descriptions.insert(
                (Space::SearchPath, path.name.clone()),
                format!(
                    "asset search path {} ({})\n{}",
                    path.name,
                    path.kind,
                    path.root.display()
                ),
            );
        }
        let mut occurrences = HashMap::new();
        let mut declare =
            |space: Space, key: &str, name: &str, summary: String, desc: Option<&str>| {
                let description = match desc {
                    Some(d) => format!("{summary}\n{d}"),
                    None => summary,
                };
                result
                    .descriptions
                    .insert((space.clone(), name.to_owned()), description);
                let count = occurrences.entry(key.to_owned()).or_insert(0);
                let occurrence = *count;
                *count += 1;
                result.sites.push(Site {
                    space,
                    name: name.into(),
                    range: pos.range(key, name, occurrence).or_else(|| {
                        let path = format!("{key}/name");
                        let s = scalars.iter().find(|s| s.key == path && s.value == name)?;
                        pos.locate(&s.at, name, false)
                    }),
                    declaration: true,
                });
            };
        for asset in &config.asset_kinds {
            declare(
                Space::Asset,
                &format!("asset_kinds/{}", asset.name),
                &asset.name,
                {
                    let mut text = format!("asset kind {}", asset.name);
                    if let Some(parent) = &asset.extends {
                        text.push_str(&format!(" extends {parent}"))
                    }
                    if !asset.search_paths.is_empty() {
                        text.push_str(&format!(
                            "\nsearch paths: {}",
                            asset.search_paths.join(", ")
                        ))
                    }
                    if !asset.extensions.is_empty() {
                        text.push_str(&format!("\nextensions: {}", asset.extensions.join(", ")))
                    }
                    text
                },
                None,
            );
        }
        for table in &config.tables {
            let key = format!("tables/{}", table.name);
            let mut info = format!("table {} ({:?})", table.name, table.kind);
            if let Some(pk) = &table.primary_index {
                info.push_str(&format!("\nprimary index: {pk}"))
            }
            info.push_str(&format!(
                "\nfields: {}",
                table
                    .fields
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            declare(Space::Table, &key, &table.name, info, table.desc.as_deref());
            for index in &table.indexes {
                result.shapes.insert(
                    (table.name.clone(), index.name.clone()),
                    IndexShape {
                        unique: index.unique || index.primary,
                        width: index.fields.len(),
                    },
                );
                declare(
                    Space::Index(table.name.clone()),
                    &format!("{key}/indexes/{}", index.name),
                    &index.name,
                    format!(
                        "{}{}index {}.{}({})",
                        if index.primary || table.primary_index.as_ref() == Some(&index.name) {
                            "primary "
                        } else {
                            ""
                        },
                        if index.unique { "unique " } else { "" },
                        table.name,
                        index.name,
                        index.fields.join(", ")
                    ),
                    index.desc.as_deref(),
                );
            }
            for fragment in &table.fragments {
                let f = format!("{key}/fragments/{}", fragment.name);
                result.children.insert(
                    (key.clone(), fragment.name.clone()),
                    fragment
                        .type_name
                        .as_ref()
                        .map(|t| format!("structs/{t}"))
                        .unwrap_or(f),
                );
            }
        }
        let groups = config
            .structs
            .iter()
            .map(|s| (format!("structs/{}", s.name), &s.fields))
            .chain(config.tables.iter().flat_map(|t| {
                let key = format!("tables/{}", t.name);
                std::iter::once((key.clone(), &t.fields)).chain(
                    t.fragments
                        .iter()
                        .map(move |f| (format!("{key}/fragments/{}", f.name), &f.fields)),
                )
            }));
        for (owner, fields) in groups {
            for field in fields {
                let name = &field.name;
                declare(
                    Space::Field(owner.clone()),
                    &format!("{owner}/fields/{name}"),
                    name,
                    {
                        let mut text = format!("field {owner}.{name}: {}", field.field_type);
                        if field.required {
                            text.push_str(" (required)")
                        }
                        if let Some(asset) = &field.asset_kind {
                            text.push_str(&format!("\nasset kind: {asset}"))
                        }
                        if let Some(fk) = &field.foreign_key {
                            text.push_str(&format!(
                                "\nforeign key {} → {}",
                                fk.name.as_ref().unwrap_or(name),
                                fk.target_table
                            ));
                            if let Some(i) = &fk.target_index {
                                text.push_str(&format!(".{i}"))
                            }
                        }
                        for v in &field.validators {
                            if v.kind == "foreign_key"
                                && let Some(t) =
                                    v.params.get("target_table").and_then(|v| v.as_str())
                            {
                                text.push_str(&format!("\nref → {t}"));
                            }
                        }
                        text
                    },
                    field.desc.as_deref(),
                );
                let ty = field.foreign_key_scalar_type_name();
                if crate::PrimitiveFieldType::parse(ty).is_none() {
                    result
                        .children
                        .insert((owner.clone(), name.clone()), format!("structs/{ty}"));
                }
                if let Some(fk) = &field.foreign_key
                    && fk.name.is_none()
                {
                    result
                        .implicit
                        .insert((owner.clone(), name.clone()), fk.target_table.clone());
                }
            }
        }
        let values: Values = scalars
            .iter()
            .map(|s| (s.key.as_str(), s.value.as_str()))
            .collect();
        let mut targets = result.implicit.clone();
        for s in scalars {
            if let Some(prefix) = s.key.strip_suffix("/target_table")
                && let Some(name) = values.get(format!("{prefix}/name").as_str())
                && let Some((owner, tail)) = scope(prefix)
                && matches!(
                    tail.as_slice(),
                    ["foreign_keys", _] | ["fields", _, "foreign_key"]
                )
            {
                targets.insert((owner, (*name).into()), s.value.clone());
            }
        }
        for s in scalars {
            let Some((mut space, declaration)) = classify(&s.key, &values, &targets) else {
                continue;
            };
            if let Space::Relation(owner) = &space
                && !declaration
                && result
                    .implicit
                    .contains_key(&(owner.clone(), s.value.clone()))
            {
                space = Space::Field(owner.clone());
            }
            if declaration
                && let Space::Relation(owner) = &space
                && let Some(prefix) = s.key.strip_suffix("/name")
            {
                let mut text = format!("foreign key {owner}.{}", s.value);
                let get = |k: &str| values.get(format!("{prefix}/{k}").as_str()).copied();
                let fields = (0..)
                    .map_while(|i| get(&format!("fields/{i}")))
                    .collect::<Vec<_>>();
                if !fields.is_empty() {
                    text.push_str(&format!("({})", fields.join(", ")))
                }
                if let Some(table) = get("target_table") {
                    text.push_str(&format!(" → {table}"))
                }
                if let Some(index) = get("target_index") {
                    text.push_str(&format!(".{index}"))
                }
                if let Some(desc) = get("desc") {
                    text.push_str(&format!("\n{desc}"))
                }
                result
                    .descriptions
                    .insert((space.clone(), s.value.clone()), text);
            }
            let range = pos.locate(&s.at, &s.value, false);
            if let Some(range) = range
                && matches!(space, Space::Index(_))
                && let Some(prefix) = s.key.strip_suffix("/target_index")
            {
                let width = if prefix.ends_with("/foreign_key") {
                    Some(1)
                } else if prefix.contains("/foreign_keys/") && !prefix.contains("/cases/") {
                    Some(
                        (0..)
                            .take_while(|i| {
                                values.contains_key(format!("{prefix}/fields/{i}").as_str())
                            })
                            .count(),
                    )
                } else {
                    None
                };
                result.targets.insert(range, width);
            }
            if let Some(r) = range
                && let Some(child) = s
                    .key
                    .strip_prefix("asset_kinds/")
                    .and_then(|k| k.strip_suffix("/extends"))
            {
                result.inheritance.push((r, child.to_owned()));
            }
            result.sites.push(Site {
                space,
                name: s.value.clone(),
                range,
                declaration,
            });
        }
        result
    }
}

fn scope(key: &str) -> Option<(String, Vec<&str>)> {
    let parts = key.split('/').collect::<Vec<_>>();
    match parts.as_slice() {
        ["tables", table, "fragments", fragment, tail @ ..] => Some((
            format!("tables/{table}/fragments/{fragment}"),
            tail.to_vec(),
        )),
        [kind @ ("tables" | "structs"), name, tail @ ..] => {
            Some((format!("{kind}/{name}"), tail.to_vec()))
        }
        _ => None,
    }
}

fn classify(
    key: &str,
    values: &Values<'_>,
    targets: &HashMap<(String, String), String>,
) -> Option<(Space, bool)> {
    let parts = key.split('/').collect::<Vec<_>>();
    match parts.as_slice() {
        ["assets", "search_paths", _, "name"] => return Some((Space::SearchPath, true)),
        ["asset_kinds", _, "search_paths", _] => return Some((Space::SearchPath, false)),
        ["asset_kinds", _, "extends"] => return Some((Space::Asset, false)),
        ["tables", table, "primary_index"] => return Some((Space::Index((*table).into()), false)),
        _ => {}
    }
    let (owner, tail) = scope(key)?;
    let field = || Some((Space::Field(owner.clone()), false));
    match tail.as_slice() {
        ["fields", _, "asset_kind"] => Some((Space::Asset, false)),
        ["row_export", "required_tags_field" | "excluded_tags_field"]
        | ["indexes", _, "weight" | "start" | "end"]
        | ["indexes", _, "fields" | "distinct_by" | "order_by", _]
        | ["indexes", _, "order_by", _, "field"]
        | ["indexes", _, "where", "$key"] => field(),
        ["foreign_keys", _, "name"] | ["fields", _, "foreign_key", "name"] => {
            Some((Space::Relation(owner), true))
        }
        ["foreign_keys", _, "fields", _] | ["foreign_keys", _, "discriminator"] => field(),
        ["foreign_keys", _, rest @ ..] | ["fields", _, "foreign_key", rest @ ..] => {
            target(key, rest, values)
        }
        ["validators", _, rest @ ..] | ["fields", _, "validators", _, rest @ ..] => {
            let prefix = key.strip_suffix(&rest.join("/"))?;
            let kind = *values.get(format!("{prefix}kind").as_str())?;
            if kind == "foreign_key"
                && let Some(binding) = target(key, rest, values)
            {
                return Some(binding);
            }
            let param = *rest.first()?;
            let rule = catalog::lookup(kind)?;
            let ty = rule.parameters.iter().find(|p| p.name == param)?.ty;
            let parent = || {
                let relation = *values.get(format!("{prefix}relation").as_str())?;
                let table = targets.get(&(owner.clone(), relation.into()))?;
                Some((Space::Field(format!("tables/{table}")), false))
            };
            match (ty, rest) {
                ("FK", [_]) | ("FK[]", [_, _]) => Some((Space::Relation(owner), false)),
                ("field", ["right"])
                    if kind == "cross_table_compare"
                        && values.contains_key(format!("{prefix}relation").as_str()) =>
                {
                    parent()
                }
                ("field", ["start_field" | "end_field"]) if kind == "continuous" => parent(),
                ("row condition", ["parent_when", .., "field"]) => parent(),
                ("field", [_])
                | ("field[]", [_, _])
                | ("row condition", [_, .., "field"])
                | ("position" | "edges", [_, "key" | "field" | "order_by"])
                | ("position" | "edges", [_, "group_by", _]) => field(),
                _ => None,
            }
        }
        _ => None,
    }
}

fn target(key: &str, rest: &[&str], values: &Values<'_>) -> Option<(Space, bool)> {
    let binding = match rest {
        ["cases", _, tail @ ..] => tail,
        _ => rest,
    };
    let prefix = key.strip_suffix(&binding.join("/"))?;
    let table = || {
        values
            .get(format!("{prefix}target_table").as_str())
            .copied()
    };
    match binding {
        ["target_table"] => Some((Space::Table, false)),
        ["target_index"] => Some((Space::Index(table()?.into()), false)),
        ["target_when", .., "field"] => Some((Space::Field(format!("tables/{}", table()?)), false)),
        _ => None,
    }
}
