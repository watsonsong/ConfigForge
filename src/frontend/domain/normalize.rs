// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::Marker;
use super::shorthand::{self, constraints};
use super::{Data, Node, ProjectConfig, SourceFile, error, location};
use crate::{ConfigTable as Table, ConfigValue as Value, Result, meta::DeclarationSources};
use std::collections::BTreeMap;

pub(in crate::frontend) fn document(
    source: &SourceFile<'_>,
    root: Node,
    meta: bool,
) -> Result<ProjectConfig> {
    editor_document(source, root, None, meta)
}

pub(in crate::frontend) fn editor_document(
    source: &SourceFile<'_>,
    mut root: Node,
    scalars: Option<&mut Vec<crate::frontend::Scalar>>,
    meta: bool,
) -> Result<ProjectConfig> {
    let Data::Map(entries) = &mut root.data else {
        return Err(error(source, root.at, "expected a mapping", None));
    };
    let mut state = State {
        source,
        scalars,
        required: false,
        source_defaults: Table::new(),
        sources: DeclarationSources::new(),
        positions: BTreeMap::new(),
    };
    if let Some(i) = entries.iter().position(|(key, ..)| key == "defaults") {
        let (_, _, defaults) = entries.remove(i);
        let Data::Map(options) = defaults.data else {
            return Err(error(
                source,
                defaults.at,
                "expected defaults mapping",
                None,
            ));
        };
        for (key, pos, value) in options {
            match (key.as_str(), value.data) {
                ("source", Data::Map(entries)) => {
                    state.source_defaults = shorthand::source_defaults(source, entries)?
                }
                ("required", Data::Scalar(Value::Boolean(b))) => state.required = b,
                _ => {
                    return Err(error(
                        source,
                        pos,
                        "expected defaults.source or boolean defaults.required",
                        None,
                    ));
                }
            }
        }
    }
    if meta
        && let Some((key, pos, _)) = entries
            .iter()
            .find(|(k, ..)| matches!(k.as_str(), "project" | "targets" | "assets"))
    {
        return Err(error(
            source,
            *pos,
            format!("{key} is not allowed in standalone Meta"),
            None,
        ));
    }
    let at = root.at;
    let value = state.lower(root, "root", "", "")?;
    let mut config: ProjectConfig = serde_path_to_error::deserialize(value).map_err(|e| {
        let path = e.path().to_string();
        error(
            source,
            state.positions.get(&path).copied().unwrap_or(at),
            e.to_string(),
            None,
        )
    })?;
    config.declaration_sources = state.sources;
    Ok(config)
}

struct State<'a, 'b> {
    scalars: Option<&'b mut Vec<crate::frontend::Scalar>>,
    source: &'a SourceFile<'a>,
    required: bool,
    source_defaults: Table,
    sources: DeclarationSources,
    positions: BTreeMap<String, Marker>,
}

fn named(parent: &str, key: &str) -> bool {
    matches!(
        (parent, key),
        (
            "root",
            "enums" | "structs" | "tables" | "asset_kinds" | "targets"
        ) | ("enums", "values")
            | ("tables", "indexes" | "fragments")
            | ("tables" | "structs" | "fragments", "fields")
    )
}

impl State<'_, '_> {
    fn record(&mut self, path: &str, at: Marker) {
        self.sources
            .entry(path.into())
            .or_default()
            .push(location(self.source, at))
    }

    // Keep serde's indexed paths separate from the linker's named paths.
    fn declarations(&mut self, node: Node, kind: &str, key: &str, path: &str) -> Result<Value> {
        let Data::Map(entries) = node.data else {
            return Err(error(
                self.source,
                node.at,
                format!("{kind} expects a name mapping"),
                None,
            ));
        };
        let mut values = Vec::new();
        for (name, pos, mut child) in entries {
            let symbol = format!("{key}/{name}");
            self.record(&symbol, pos);
            if kind == "enums" {
                shorthand::enum_values(self.source, &mut child)?;
            }
            if matches!(kind, "fields" | "fragments")
                && matches!(child.data, Data::Scalar(Value::String(_)))
            {
                child = Node {
                    at: pos,
                    data: Data::Map(vec![("type".into(), pos, child)]),
                };
            }
            let at = child.at;
            let Value::Table(mut map) =
                self.lower(child, kind, &symbol, &format!("{path}[{}]", values.len()))?
            else {
                return Err(error(self.source, at, "expected declaration mapping", None));
            };
            if map.insert("name".into(), Value::String(name)).is_some() {
                return Err(error(
                    self.source,
                    at,
                    "name is already given by the mapping key",
                    Some(pos),
                ));
            }
            values.push(Value::Table(map));
        }
        Ok(Value::Array(values))
    }

    fn lower(&mut self, node: Node, kind: &str, key: &str, path: &str) -> Result<Value> {
        self.positions.insert(path.into(), node.at);
        let entries = match node.data {
            Data::Scalar(v) => {
                if let Some(out) = &mut self.scalars
                    && let Value::String(value) = &v
                {
                    out.push(crate::frontend::Scalar {
                        key: key.to_owned(),
                        value: value.clone(),
                        at: location(self.source, node.at),
                    });
                }
                return Ok(v);
            }
            Data::List(items) => {
                let mut values = Vec::new();
                for (i, item) in items.into_iter().enumerate() {
                    let child = format!("{key}/{i}");
                    if matches!(kind, "validators" | "foreign_keys") {
                        self.record(&child, item.at)
                    }
                    values.push(self.lower(item, "", &child, &format!("{path}[{i}]"))?);
                }
                return Ok(Value::Array(values));
            }
            Data::Map(entries) => entries,
        };
        let entries = if kind == "fields" {
            constraints(self.source, entries)?
        } else {
            entries
        };
        let mut map = Table::new();
        let mut marks = BTreeMap::new();
        for (mut prop, pos, mut child) in entries {
            if kind == "tables" && prop == "rules" {
                shorthand::table_rules(self.source, &mut child)?;
                prop = "validators".into()
            }
            if let Some(first) = marks.insert(prop.clone(), pos) {
                return Err(error(
                    self.source,
                    pos,
                    format!("conflicting definitions of {prop}"),
                    Some(first),
                ));
            }
            if key.ends_with("/where")
                && let Some(out) = &mut self.scalars
            {
                out.push(crate::frontend::Scalar {
                    key: format!("{key}/$key"),
                    value: prop.clone(),
                    at: location(self.source, pos),
                });
            }
            let child_key = if key.is_empty() {
                prop.clone()
            } else {
                format!("{key}/{prop}")
            };
            let child_path = if path.is_empty() {
                prop.clone()
            } else {
                format!("{path}.{prop}")
            };
            let value = if named(kind, &prop) {
                self.declarations(child, &prop, &child_key, &child_path)?
            } else {
                if !kind.is_empty()
                    && matches!(
                        prop.as_str(),
                        "type" | "asset_kind" | "extends" | "foreign_key"
                    )
                {
                    self.record(&child_key, child.at)
                }
                let next =
                    if !kind.is_empty() && matches!(prop.as_str(), "validators" | "foreign_keys") {
                        prop.as_str()
                    } else {
                        ""
                    };
                self.lower(child, next, &child_key, &child_path)?
            };
            let mut value = value;
            if kind == "tables"
                && matches!(prop.as_str(), "source" | "sources" | "override_sources")
            {
                shorthand::apply_defaults(&mut value, &self.source_defaults);
            }
            map.insert(prop, value);
        }
        if kind == "fields" {
            map.entry("required")
                .or_insert(Value::Boolean(self.required));
        }
        Ok(Value::Table(map))
    }
}
