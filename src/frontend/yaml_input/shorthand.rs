// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    SourceFile, error,
    syntax::{Data, Node},
};
use crate::{ConfigTable as Table, ConfigValue as Value, Result};
use std::collections::BTreeMap;
use yaml_rust2::scanner::Marker;

type Entries = Vec<(String, Marker, Node)>;

// Expand before assigning validator indices. The order is visible in docs and diagnostics.
pub(super) fn constraints(source: &SourceFile<'_>, entries: Entries) -> Result<Entries> {
    let mut rest = Vec::new();
    let mut rules = Vec::new();
    let mut full = BTreeMap::new();
    let mut short = BTreeMap::new();
    let mut start = None;
    for (key, at, node) in entries {
        match key.as_str() {
            "validators" => {
                start.get_or_insert(at);
                let Data::List(items) = node.data else {
                    return Err(error(source, at, "validators must be a list", None));
                };
                for item in items {
                    if let Data::Map(props) = &item.data {
                        for (k, pos, v) in props {
                            if k == "kind"
                                && let Data::Scalar(Value::String(kind)) = &v.data
                            {
                                full.insert(kind.clone(), *pos);
                            }
                        }
                    }
                    rules.push(item);
                }
            }
            "export_any" => rest.push(("export_when".into(), at, any(at, node))),
            "range" | "ref" | "length" => {
                start.get_or_insert(at);
                let (kind, mut props) = match (key.as_str(), node.data) {
                    ("ref" | "length", Data::Map(mut params)) => {
                        for (name, pos, value) in &mut params {
                            match name.as_str() {
                                "table" if key == "ref" => *name = "target_table".into(),
                                "when_any" => {
                                    *name = "export_when".into();
                                    let old = std::mem::replace(value, string(*pos, ""));
                                    *value = any(*pos, old);
                                }
                                "kind" => {
                                    return Err(error(
                                        source,
                                        *pos,
                                        "kind conflicts with shorthand",
                                        Some(at),
                                    ));
                                }
                                _ => {}
                            }
                        }
                        if key == "ref" && !params.iter().any(|(k, ..)| k == "target_table") {
                            return Err(error(source, at, "ref requires table", None));
                        }
                        (
                            if key == "ref" {
                                "foreign_key"
                            } else {
                                "string_length"
                            },
                            params,
                        )
                    }
                    ("range", Data::List(bounds))
                        if bounds.len() == 2
                            && bounds.iter().all(|n| {
                                matches!(n.data, Data::Scalar(Value::Integer(_) | Value::Float(_)))
                            }) =>
                    {
                        (
                            "range",
                            ["min", "max"]
                                .into_iter()
                                .zip(bounds)
                                .map(|(k, n)| (k.to_owned(), n.at, n))
                                .collect(),
                        )
                    }
                    ("ref", data @ Data::Scalar(Value::String(_))) => (
                        "foreign_key",
                        vec![("target_table".into(), at, Node { at: node.at, data })],
                    ),
                    _ => {
                        return Err(error(
                            source,
                            at,
                            "expected a range pair, ref target or length options",
                            None,
                        ));
                    }
                };
                short.insert(kind, (key, at));
                props.push((
                    "kind".into(),
                    at,
                    Node {
                        at,
                        data: Data::Scalar(Value::String(kind.into())),
                    },
                ));
                rules.push(Node {
                    at,
                    data: Data::Map(props),
                });
            }
            _ => {
                if key == "foreign_key" {
                    full.insert(key.clone(), at);
                }
                rest.push((key, at, node))
            }
        }
    }
    for (kind, (key, pos)) in short {
        if let Some(first) = full.get(kind) {
            return Err(error(
                source,
                pos,
                format!("{key} conflicts with {kind} validator"),
                Some(*first),
            ));
        }
    }
    if let Some(at) = start {
        rest.push((
            "validators".into(),
            at,
            Node {
                at,
                data: Data::List(rules),
            },
        ))
    }
    Ok(rest)
}

fn string(at: Marker, text: &str) -> Node {
    Node {
        at,
        data: Data::Scalar(Value::String(text.into())),
    }
}

fn any(at: Marker, value: Node) -> Node {
    Node {
        at,
        data: Data::Map(vec![("any".into(), at, value)]),
    }
}

pub(super) fn source_defaults(source: &SourceFile<'_>, entries: Entries) -> Result<Table> {
    let mut defaults = Table::new();
    for (key, at, node) in entries {
        let value = match (key.as_str(), node.data) {
            ("provider", Data::Scalar(v @ Value::String(_))) => v,
            ("header_row" | "data_start_row", Data::Scalar(Value::Integer(n))) if n > 0 => {
                Value::Integer(n)
            }
            _ => {
                return Err(error(
                    source,
                    at,
                    format!("invalid defaults.source.{key}"),
                    None,
                ));
            }
        };
        defaults.insert(key, value);
    }
    Ok(defaults)
}

pub(super) fn apply_defaults(value: &mut Value, defaults: &Table) {
    if defaults.is_empty() {
        return;
    }
    match value {
        Value::String(path) => {
            let mut map = defaults.clone();
            map.insert("path".into(), Value::String(std::mem::take(path)));
            *value = Value::Table(map);
        }
        Value::Table(map) => {
            for (k, v) in defaults {
                map.entry(k).or_insert_with(|| v.clone());
            }
        }
        Value::Array(items) => {
            for item in items {
                apply_defaults(item, defaults)
            }
        }
        _ => {}
    }
}

pub(super) fn enum_values(source: &SourceFile<'_>, node: &mut Node) -> Result<()> {
    let Data::List(items) = &mut node.data else {
        return Ok(());
    };
    let mut seen = BTreeMap::new();
    let mut values = Vec::new();
    for item in items.drain(..) {
        let Data::Scalar(Value::String(name)) = item.data else {
            return Err(error(source, item.at, "expected enum name", None));
        };
        if let Some(first) = seen.insert(name.clone(), item.at) {
            return Err(error(source, item.at, "duplicate enum value", Some(first)));
        }
        values.push((
            name,
            item.at,
            Node {
                at: item.at,
                data: Data::Map(vec![]),
            },
        ));
    }
    node.data = Data::Map(vec![(
        "values".into(),
        node.at,
        Node {
            at: node.at,
            data: Data::Map(values),
        },
    )]);
    Ok(())
}

pub(super) fn table_rules(source: &SourceFile<'_>, node: &mut Node) -> Result<()> {
    let Data::List(items) = &mut node.data else {
        return Err(error(source, node.at, "rules must be a list", None));
    };
    for item in items {
        let Data::Map(props) = &mut item.data else {
            return Err(error(source, item.at, "expected rule mapping", None));
        };
        if props.iter().any(|(k, ..)| k == "kind") {
            continue;
        }
        let Some(i) = props
            .iter()
            .position(|(k, ..)| matches!(k.as_str(), "fragment" | "compare" | "product" | "sum"))
        else {
            return Err(error(
                source,
                item.at,
                "expected rule kind or shorthand",
                None,
            ));
        };
        let (key, at, value) = props.remove(i);
        let kind = match key.as_str() {
            "fragment" => {
                props.push((key, at, value));
                "fragment_presence"
            }
            "compare" => {
                let Data::List(parts) = value.data else {
                    return Err(error(source, at, "expected comparison tuple", None));
                };
                if parts.len() != 3 {
                    return Err(error(source, at, "expected [left, op, right]", None));
                }
                for (key, v) in ["left", "op", "right"].into_iter().zip(parts) {
                    props.push((key.into(), v.at, v));
                }
                "compare"
            }
            _ => {
                for (k, pos, _) in props.iter_mut() {
                    if k == "add" {
                        *k = "add_field".into()
                    }
                    if k == "op" {
                        return Err(error(
                            source,
                            *pos,
                            "op conflicts with arithmetic shorthand",
                            Some(at),
                        ));
                    }
                }
                if key == "product" {
                    props.push(("op".into(), at, string(at, "product")))
                }
                props.push(("fields".into(), at, value));
                "arithmetic"
            }
        };
        props.push(("kind".into(), at, string(at, kind)));
    }
    Ok(())
}
