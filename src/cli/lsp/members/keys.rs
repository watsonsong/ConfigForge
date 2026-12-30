// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Key checks over unmerged declarations. No source tables are opened.
use super::{Positions, Space, Values, scope};
use crate::{FieldMeta, PrimitiveFieldType as P, ProjectConfig, TableKind};
use lsp_types::Range;
use std::collections::{HashMap, HashSet};

struct Column {
    name: String,
    ty: String,
    scalar: String,
    range: Option<Range>,
}

struct Target {
    validator: bool,
    explicit: bool,
    fields: Vec<(String, String)>,
}

struct Shape {
    unique: bool,
    primary: bool,
    fields: Vec<String>,
}

#[derive(Default)]
pub(super) struct Keys {
    columns: HashMap<(String, String), Column>,
    indexes: HashMap<(String, String), Shape>,
    primary: HashMap<String, String>,
    objects: HashSet<String>,
    targets: HashMap<Range, Target>,
}

pub(in crate::cli::lsp) struct Problem {
    pub message: String,
    pub change: Option<(Range, String)>,
}

impl From<&str> for Problem {
    fn from(message: &str) -> Self {
        Self {
            message: message.to_owned(),
            change: None,
        }
    }
}

impl Keys {
    pub fn new(config: &ProjectConfig) -> Self {
        let mut keys = Self::default();
        for table in &config.tables {
            if table.kind == TableKind::Object {
                keys.objects.insert(table.name.clone());
            }
            if let Some(index) = table.primary_index() {
                keys.primary.insert(table.name.clone(), index.name.clone());
            }
            for index in &table.indexes {
                keys.indexes.insert(
                    (table.name.clone(), index.name.clone()),
                    Shape {
                        unique: index.unique,
                        primary: index.primary,
                        fields: index.fields.clone(),
                    },
                );
            }
        }
        keys
    }

    pub fn field(&mut self, owner: &str, field: &FieldMeta, pos: &Positions<'_>) {
        let scalar = field.foreign_key_scalar_type_name();
        let key = format!("{owner}/fields/{}/type", field.name);
        self.columns.insert(
            (owner.into(), field.name.clone()),
            Column {
                name: field.name.clone(),
                ty: field.field_type.clone(),
                scalar: scalar.into(),
                range: pos.field_type_range(&key, scalar),
            },
        );
    }

    pub fn reference(&mut self, range: Range, key: &str, values: &Values<'_>) {
        let Some((prefix, _)) = key.rsplit_once('/') else {
            return;
        };
        let explicit = values.contains_key(format!("{prefix}/target_index").as_str());
        let root = prefix
            .split_once("/cases/")
            .map_or(prefix, |(root, _)| root);
        let Some((owner, parts)) = scope(root) else {
            return;
        };
        let mut fields = (0..)
            .map_while(|i| {
                values
                    .get(format!("{root}/fields/{i}").as_str())
                    .map(|name| (owner.clone(), (*name).into()))
            })
            .collect::<Vec<_>>();
        if fields.is_empty()
            && let ["fields", name, ..] = parts.as_slice()
        {
            fields.push((owner, (*name).into()));
        }
        let validator = parts.contains(&"validators");
        self.targets.insert(
            range,
            Target {
                validator,
                explicit,
                fields,
            },
        );
    }

    pub fn check(
        &self,
        range: Range,
        owner: &Self,
        space: &Space,
        name: &str,
        same_enum: impl Fn(&str) -> bool,
    ) -> Option<Problem> {
        let target = self.targets.get(&range)?;
        let (table, index) = match space {
            Space::Table => {
                if owner.objects.contains(name) {
                    return Some("Foreign key cannot target object".into());
                }
                if target.explicit {
                    return None;
                }
                let Some(index) = owner.primary.get(name) else {
                    return Some("Missing primary index on target".into());
                };
                (name, index.as_str())
            }
            Space::Index(t) => (t.as_str(), name),
            _ => return None,
        };
        let shape = owner.indexes.get(&(table.into(), index.into()))?;
        if !(shape.unique || shape.primary && !target.validator) {
            return Some("Non-unique foreign key target".into());
        }
        if !target.fields.is_empty() && target.fields.len() != shape.fields.len() {
            return Some("Foreign key column count mismatch for".into());
        }
        let mut errors = vec![];
        let mut change = None;
        for (source, column) in target.fields.iter().zip(&shape.fields) {
            let Some(from) = self.columns.get(source) else {
                continue;
            };
            let Some(to) = owner
                .columns
                .get(&(format!("tables/{table}"), column.clone()))
            else {
                continue;
            };
            if compatible(from, to, target.validator, &same_enum) {
                continue;
            }
            errors.push(format!(
                "{} ({}) → {table}.{column} ({})",
                from.name, from.ty, to.ty
            ));
            // Replacing just the element preserves list syntax and quoted strings.
            if let (Some(range), Some(a), Some(b)) =
                (from.range, P::parse(&from.scalar), P::parse(&to.ty))
                && a != P::Asset
                && b != P::Asset
                && (!target.validator
                    || (from.scalar == from.ty
                        && matches!(
                            b,
                            P::Int
                                | P::Int32
                                | P::Int64
                                | P::UInt
                                | P::UInt32
                                | P::UInt64
                                | P::Float
                                | P::Bool
                                | P::String
                                | P::Text
                        )))
            {
                change = Some((range, to.ty.clone()));
            }
        }
        if errors.is_empty() {
            return None;
        }
        if errors.len() != 1 {
            change = None
        }
        Some(Problem {
            message: format!("Incompatible foreign key types {} for", errors.join(", ")),
            change,
        })
    }
}

fn compatible(
    from: &Column,
    to: &Column,
    validator: bool,
    same_enum: impl Fn(&str) -> bool,
) -> bool {
    let ty = if validator { &from.ty } else { &from.scalar };
    match (P::parse(ty), P::parse(&to.ty)) {
        (Some(a), Some(b)) => {
            let integer = |p| {
                matches!(
                    p,
                    P::Int | P::Int32 | P::Int64 | P::UInt | P::UInt32 | P::UInt64
                )
            };
            if validator {
                integer(a) && integer(b)
                    || (a == b && matches!(a, P::String | P::Text | P::Float | P::Bool | P::Asset))
            } else {
                a == b
            }
        }
        (None, None) => ty == &to.ty && same_enum(ty),
        _ => false,
    }
}
