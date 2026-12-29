// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! The editor needs the shape, not the parsed value: a CSV edit can change a branch.
use crate::meta::{FieldMeta, MetaModel, TargetTags, ValidatorMeta, list_element_type_name};
use serde_json::{Value, json};

pub(super) fn shapes(meta: &MetaModel) -> Value {
    let fields = |fields: &[FieldMeta]| {
        let mut out = json!({});
        for field in fields {
            let scalar = field.foreign_key_scalar_type_name();
            out[&field.name] = json!({
                "list":list_element_type_name(&field.field_type).is_some(),
                "scalar":scalar,
                "type":meta.enum_meta(scalar).map(|e|&e.name),
                "struct":meta.struct_meta(scalar).map(|s|&s.name),
                "kind":field.asset_kind,
                "description":field.desc,
                "default":field.default.as_ref().and_then(scalar_text)
            });
        }
        out
    };
    let mut out = json!({"tables":{},"structs":{}});
    for table in &meta.tables {
        out["tables"][&table.name] = fields(&table.fields);
    }
    for s in &meta.structs {
        out["structs"][&s.name] = fields(&s.fields);
    }
    out
}

fn scalar_text(value: &crate::ConfigValue) -> Option<String> {
    match value {
        crate::ConfigValue::String(s) => Some(s.clone()),
        crate::ConfigValue::Integer(i) => Some(i.to_string()),
        _ => None,
    }
}

struct Relations<'a> {
    meta: &'a MetaModel,
    tags: &'a TargetTags,
    owner: Value,
    entries: Vec<Value>,
}

impl Relations<'_> {
    fn add(
        &mut self,
        fields: &[&str],
        target: &str,
        index: Option<&str>,
        condition: Option<(&str, String)>,
    ) {
        let Some(table) = self.meta.table(target) else {
            return;
        };
        let key = match index {
            Some(i) => table.index(i),
            None => table.primary_index(),
        };
        let Some(key) = key.filter(|k| {
            k.filter.is_empty() && !fields.is_empty() && k.fields.len() == fields.len()
        }) else {
            return;
        };
        let mut relation = self.owner.clone();
        relation["fields"] = json!(fields);
        relation["target"] = json!(target);
        relation["keys"] = json!(key.fields);
        if let Some((field, value)) = condition {
            relation["when"] = json!({"field":field,"value":value});
        }
        self.entries.push(relation);
    }

    fn validator(&mut self, rule: &ValidatorMeta, field: Option<&str>) {
        if rule.kind != "foreign_key" || !rule.export_when.matches(self.tags) {
            return;
        }
        let get = |name: &str| rule.params.get(name).and_then(|v| v.as_str());
        let fields: Vec<_> = match rule.params.get("fields").and_then(|v| v.as_array()) {
            Some(names) => names.iter().filter_map(|v| v.as_str()).collect(),
            None => field.into_iter().collect(),
        };
        if let Some(target) = get("target_table") {
            self.add(&fields, target, get("target_index"), None);
        } else if let Some(tag) = get("discriminator")
            && let Some(cases) = rule.params.get("cases").and_then(|v| v.as_array())
        {
            for case in cases {
                if let Some(value) = case.get("value").and_then(scalar_text)
                    && let Some(target) = case.get("target_table").and_then(|v| v.as_str())
                {
                    self.add(
                        &fields,
                        target,
                        case.get("target_index").and_then(|v| v.as_str()),
                        Some((tag, value)),
                    );
                }
            }
        }
    }

    fn fields(&mut self, fields: &[FieldMeta]) {
        for f in fields {
            if let Some(key) = &f.foreign_key
                && key.export_when.matches(self.tags)
            {
                self.add(
                    &[&f.name],
                    &key.target_table,
                    key.target_index.as_deref(),
                    None,
                );
            }
            for rule in &f.validators {
                self.validator(rule, Some(&f.name));
            }
        }
    }
}

pub(super) fn relations(meta: &MetaModel, tags: &TargetTags) -> Vec<Value> {
    let mut out = Relations {
        meta,
        tags,
        owner: Value::Null,
        entries: vec![],
    };
    for t in &meta.tables {
        out.owner = json!({"table":t.name});
        for k in &t.foreign_keys {
            if k.export_when.matches(tags) {
                let key = k.resolve(&t.fields);
                out.add(&key.fields, key.target_table, key.target_index, None);
            }
        }
        out.fields(&t.fields);
        for rule in &t.validators {
            out.validator(rule, None);
        }
    }
    for s in &meta.structs {
        out.owner = json!({"struct":s.name});
        out.fields(&s.fields);
        for k in &s.foreign_keys {
            out.validator(&k.validator(), None);
        }
    }
    out.entries
}
