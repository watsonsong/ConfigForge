// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! The client projects live locations to opaque indices. Only bindings and
//! shared physical occurrences connect views; equal text alone never does.
use crate::{
    PrimitiveFieldType as Primitive, data::typed_value::parse_scalar_for_type,
    frontend::cfs_identifier, meta::LinkedField,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

#[derive(Deserialize)]
struct Projection {
    cells: Vec<Cell>,
    groups: Vec<Group>,
    selected: Vec<usize>,
    value: String,
}

#[derive(Deserialize)]
struct Cell {
    site: usize,
    scalar: Option<String>,
    roles: Vec<usize>,
}

#[derive(Deserialize)]
struct Group {
    entry: usize,
    key: Vec<Value>,
    definitions: usize,
    uses: usize,
}

#[derive(Deserialize)]
struct Replacement {
    key: Vec<Value>,
    value: String,
    scalars: Vec<String>,
    next: String,
}

const INVALID: &str = "Invalid data rename projection.";
const UNBOUND: &str = "Select a bound enum member, foreign key or asset reference.";

pub(crate) fn plan(params: Value) -> Result<Value, &'static str> {
    let Projection {
        cells,
        groups,
        selected,
        value,
    } = serde_json::from_value(params).map_err(|_| INVALID)?;
    let first = selected
        .first()
        .and_then(|&i| cells.get(i))
        .and_then(|c| c.roles.first())
        .and_then(|&id| groups.get(id))
        .ok_or(UNBOUND)?;
    let kind = first.key.first().and_then(Value::as_str).ok_or(INVALID)?;
    if value.is_empty() || !matches!(kind, "key" | "enum" | "asset") {
        return Err(UNBOUND);
    }
    let mut sites = HashMap::<usize, Vec<usize>>::new();
    let mut members = vec![vec![]; groups.len()];
    for (i, cell) in cells.iter().enumerate() {
        sites.entry(cell.site).or_default().push(i);
        for &role in &cell.roles {
            members.get_mut(role).ok_or(INVALID)?.push(i);
        }
    }
    let mut pending = selected;
    let mut touched = BTreeSet::new();
    let mut affected = BTreeSet::new();
    let mut scalars = BTreeSet::new();
    while let Some(i) = pending.pop() {
        if !affected.insert(i) {
            continue;
        }
        let cell = cells.get(i).ok_or(INVALID)?;
        if cell.roles.is_empty() {
            return Err("Unbound occurrence in another target.");
        }
        if let Some(scalar) = &cell.scalar {
            scalars.insert(scalar);
        }
        if let Some(peers) = sites.remove(&cell.site) {
            pending.extend(peers);
        }
        for &id in &cell.roles {
            if !touched.insert(id) {
                continue;
            }
            let group = &groups[id];
            if group.entry != first.entry || group.key != first.key || group.definitions != 1 {
                return Err("The selected value has missing or conflicting definitions.");
            }
            // Asset definitions are files, not editable reference strings.
            let count = group
                .uses
                .checked_add(usize::from(kind != "asset"))
                .ok_or(INVALID)?;
            if members[id].len() != count {
                return Err("An occurrence has an alias or unavailable source.");
            }
            pending.extend(&members[id]);
        }
    }
    Ok(
        json!({"kind":kind,"entry":first.entry,"cells":affected,"groups":touched,
              "rule":{"key":first.key,"value":value,"scalars":scalars}}),
    )
}

// Input-box validation sends only this compact rule, never the graph again.
pub(crate) fn replacement(params: Value) -> Result<Value, &'static str> {
    let Replacement {
        mut key,
        value,
        scalars,
        next,
    } = serde_json::from_value(params).map_err(|_| INVALID)?;
    if next.is_empty() || next == value || next.trim() != next || next.chars().any(|c| c < ' ') {
        return Err("Enter a different, nonempty value.");
    }
    match key.first().and_then(Value::as_str) {
        Some("enum") if key.len() == 3 => {
            if !cfs_identifier(&next)
                || matches!(
                    next.to_ascii_lowercase().as_str(),
                    "true" | "false" | "null" | "yes" | "no" | "on" | "off"
                )
            {
                return Err("Choose an unambiguous enum identifier.");
            }
            key[2] = Value::String(next);
        }
        Some("key") if key.len() == 5 => {
            for scalar in scalars {
                let Some(
                    ty @ (Primitive::Int
                    | Primitive::Int32
                    | Primitive::Int64
                    | Primitive::UInt
                    | Primitive::UInt32
                    | Primitive::UInt64),
                ) = Primitive::parse(&scalar)
                else {
                    continue;
                };
                let digits = next.strip_prefix('-').unwrap_or(&next);
                if digits.is_empty()
                    || !digits.bytes().all(|c| c.is_ascii_digit())
                    || (digits.starts_with('0') && next != "0")
                {
                    return Err("Expected a canonical integer key.");
                }
                parse_scalar_for_type("", 0, "", &LinkedField::Primitive(ty), &next)
                    .map_err(|_| "Key is outside the range of its declared type.")?;
            }
            let column = key[4]
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .ok_or(INVALID)?;
            let part = key[3].get_mut(column).ok_or(INVALID)?;
            *part = Value::String(next);
        }
        Some("asset") if key.len() == 2 => return Ok(Value::Null),
        _ => return Err(INVALID),
    }
    Ok(Value::Array(key))
}
