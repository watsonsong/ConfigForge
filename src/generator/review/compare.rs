// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{Id, Link, Row, Snapshot, invalid, key_for};
use crate::Result;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) struct Graph<'a> {
    rows: BTreeMap<Id, &'a Row>,
    incoming: BTreeMap<&'a Id, Vec<(Id, &'a Link)>>,
}

impl Snapshot {
    pub(super) fn graph(&self) -> Result<Graph<'_>> {
        if self.schema_version != 1 || self.target.trim().is_empty() {
            return Err(invalid("invalid snapshot version or target"));
        }
        let mut rows = BTreeMap::new();
        let mut incoming = BTreeMap::<_, Vec<_>>::new();
        for (name, table) in &self.tables {
            let primary = &table.primary_key;
            if name.is_empty()
                || (primary.is_empty() && table.rows.len() != 1)
                || primary.iter().collect::<BTreeSet<_>>().len() != primary.len()
            {
                return Err(invalid(format!("invalid table identity for {name}")));
            }
            for row in &table.rows {
                let id = Id {
                    table: name.clone(),
                    key: row.key.clone(),
                };
                if key_for(primary, &row.values)? != id.key
                    || rows.insert(id.clone(), row).is_some()
                {
                    return Err(invalid(format!(
                        "duplicate or inconsistent key in {name}: {:?}",
                        id.key
                    )));
                }
                if row.source.path.trim().is_empty()
                    || row.fields.iter().any(|(field, source)| {
                        field.trim().is_empty() || source.path.trim().is_empty()
                    })
                {
                    return Err(invalid(format!("invalid source in {name}")));
                }
                for link in &row.references {
                    if [&link.field, &link.relation, &link.index]
                        .iter()
                        .any(|v| v.trim().is_empty())
                    {
                        return Err(invalid(format!("invalid reference in {name}")));
                    }
                    incoming
                        .entry(&link.target)
                        .or_default()
                        .push((id.clone(), link));
                }
            }
        }
        for (target, hits) in &mut incoming {
            if !rows.contains_key(*target) {
                return Err(invalid(format!(
                    "unknown link target {} {:?}",
                    target.table, target.key
                )));
            }
            hits.sort();
        }
        Ok(Graph { rows, incoming })
    }

    pub(crate) fn impact(&self, table: String, key: Vec<String>, depth: u8) -> Result<Value> {
        let graph = self.graph()?;
        let id = Id { table, key };
        if !graph.rows.contains_key(&id) {
            return Err(invalid(format!("unknown record {} {:?}", id.table, id.key)));
        }
        Ok(
            json!({"schema_version":1, "target": self.target, "record":id, "depth":depth,
            "impact":graph.trace([&id], depth)}),
        )
    }

    pub(crate) fn compare(&self, current: &Self, depth: u8) -> Result<Value> {
        if self.target != current.target || self.tags != current.tags {
            return Err(invalid("target or tag mismatch between snapshots"));
        }
        let old = self.graph()?;
        let new = current.graph()?;
        let mut tables = Vec::new();
        for name in self
            .tables
            .keys()
            .chain(current.tables.keys())
            .collect::<BTreeSet<_>>()
        {
            match (self.tables.get(name), current.tables.get(name)) {
                (Some(a), Some(b)) => {
                    if a.primary_key != b.primary_key {
                        return Err(invalid(format!("primary key changed for {name}")));
                    }
                    let retained = |row: &Row, graph: &Graph<'_>| {
                        graph.rows.contains_key(&Id {
                            table: name.clone(),
                            key: row.key.clone(),
                        })
                    };
                    let before = a.rows.iter().filter(|r| retained(r, &new)).map(|r| &r.key);
                    let after = b.rows.iter().filter(|r| retained(r, &old)).map(|r| &r.key);
                    if !before.eq(after) {
                        tables.push(json!({"table":name, "kind":"reordered"}));
                    }
                }
                (None, _) => tables.push(json!({"table":name, "kind":"added"})),
                (_, None) => tables.push(json!({"table":name, "kind":"removed"})),
            }
        }
        let mut changes = Vec::new();
        let mut roots = Vec::new();
        for id in old
            .rows
            .keys()
            .chain(new.rows.keys())
            .collect::<BTreeSet<_>>()
        {
            let a = old.rows.get(id);
            let b = new.rows.get(id);
            let mut fields = Vec::new();
            let kind = match (a, b) {
                (Some(x), Some(y)) => {
                    if x.values == y.values && x.references == y.references {
                        continue;
                    }
                    collect_fields(
                        "",
                        Some(&json!(x.values)),
                        Some(&json!(y.values)),
                        &mut fields,
                    );
                    let mut paths = BTreeSet::new();
                    for field in &fields {
                        let path = field["path"].as_str().unwrap_or_default();
                        if path.trim().is_empty() || !paths.insert(path) {
                            return Err(invalid("ambiguous changed field path"));
                        }
                    }
                    if fields.is_empty() {
                        "relinked"
                    } else {
                        "modified"
                    }
                }
                (None, _) => "added",
                (_, None) => "removed",
            };
            roots.push(id);
            changes.push(json!({"record":id, "kind":kind, "fields":fields, "before":a, "after":b}));
        }
        Ok(
            json!({"schema_version":1, "target":self.target, "tags":self.tags, "depth":depth,
            "changed": !changes.is_empty() || !tables.is_empty(), "tables":tables, "changes":changes,
            "before":old.trace(roots.iter().copied(),depth), "after":new.trace(roots,depth)}),
        )
    }
}

impl Graph<'_> {
    // Keep every edge occurrence but expand a record only at its shortest distance.
    fn trace<'a>(&self, seeds: impl IntoIterator<Item = &'a Id>, depth: u8) -> Value {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::new();
        let mut hits = Vec::new();
        let mut truncated = false;
        for id in seeds {
            if self.rows.contains_key(id) && seen.insert(id.clone()) {
                queue.push_back((id.clone(), 0));
            }
        }
        while let Some((to, distance)) = queue.pop_front() {
            let Some(edges) = self.incoming.get(&to) else {
                continue;
            };
            if distance == depth {
                truncated = true;
                continue;
            }
            for (from, link) in edges {
                let row = self.rows[from];
                let source = row.fields.get(&link.field).unwrap_or(&row.source);
                hits.push(
                    json!({"depth":distance + 1, "record":from, "reference":link, "source":source}),
                );
                if seen.insert(from.clone()) {
                    queue.push_back((from.clone(), distance + 1));
                }
            }
        }
        json!({"references":hits, "truncated":truncated})
    }
}

fn collect_fields(path: &str, a: Option<&Value>, b: Option<&Value>, out: &mut Vec<Value>) {
    if a == b {
        return;
    }
    match (a, b) {
        (Some(Value::Object(x)), Some(Value::Object(y))) => {
            for k in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                let next = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                collect_fields(&next, x.get(k), y.get(k), out);
            }
        }
        (Some(Value::Array(x)), Some(Value::Array(y))) => {
            for i in 0..x.len().max(y.len()) {
                collect_fields(&format!("{path}[{i}]"), x.get(i), y.get(i), out);
            }
        }
        _ => {
            let kind = if a.is_none() {
                "added"
            } else if b.is_none() {
                "removed"
            } else {
                "modified"
            };
            out.push(json!({"path":path, "kind":kind, "before":a, "after":b}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_changes_keep_occurrences_and_missing_fields() {
        let before = json!({"items":[{"id":"1","cost":"2"},{"id":"1"}],"name":"A"});
        let after = json!({"items":[{"id":"1"},{"id":"1","cost":"3"}],"name":"A"});
        let mut changes = Vec::new();
        collect_fields("", Some(&before), Some(&after), &mut changes);
        assert_eq!(
            changes,
            [
                json!({"path":"items[0].cost","kind":"removed","before":"2","after":null}),
                json!({"path":"items[1].cost","kind":"added","before":null,"after":"3"}),
            ]
        );
    }

    #[test]
    fn reject_ambiguous_paths_and_blank_sources() {
        let snapshot = |values: Value, path: &str| -> Snapshot {
            serde_json::from_value(json!({"schema_version":1,"target":"client","tags":[],
                "tables":{"t":{"primary_key":[],"rows":[{"key":[], "values":values,
                "source":{"path":path},"references":[]}]}}}))
            .unwrap()
        };
        let old = snapshot(json!({"a":{"x":1},"a.x":1}), "t.csv");
        let new = snapshot(json!({"a":{"x":2},"a.x":2}), "t.csv");
        assert!(old.compare(&new, 1).is_err());
        assert!(snapshot(json!({}), " ").graph().is_err());
        let missing = snapshot(json!({}), "t.csv");
        let null = snapshot(json!({"x":null}), "t.csv");
        assert_eq!(
            missing.compare(&null, 1).unwrap()["changes"][0]["fields"][0]["kind"],
            "added"
        );
        assert_eq!(
            null.compare(&missing, 1).unwrap()["changes"][0]["fields"][0]["kind"],
            "removed"
        );
    }

    #[test]
    fn singleton_link_changes_are_distinct_from_value_changes() {
        let row = json!({"key":[], "values":{"id":"1"}, "references":[],
            "source":{"path":"rules.csv", "row":4}});
        let mut data = json!({"schema_version":1,"target":"client","tags":[],
            "tables":{"rules":{"primary_key":[],"rows":[row]}}});
        let old: Snapshot = serde_json::from_value(data.clone()).unwrap();
        data["tables"]["rules"]["rows"][0]["references"] = json!([{
            "target":{"table":"rules","key":[]}, "field":"id", "relation":"check", "index":"key"
        }]);
        let current = serde_json::from_value(data).unwrap();
        let report = old.compare(&current, 8).unwrap();
        assert_eq!(report["changes"][0]["kind"], "relinked");
        assert_eq!(report["after"]["references"][0]["depth"], 1);
        assert_eq!(report["after"]["truncated"], false);
    }
}
