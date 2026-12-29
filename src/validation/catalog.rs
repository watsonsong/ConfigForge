// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Metadata shared by built-in parameter validation and offline CLI reference output.
use super::registry::{ValidatorRegistry, ValidatorScope};
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Parameter {
    pub name: &'static str,
    #[serde(rename = "type")]
    pub ty: &'static str,
    pub required: bool,
    pub default: Option<&'static str>,
    pub choices: &'static [&'static str],
}

const fn optional(name: &'static str, ty: &'static str) -> Parameter {
    Parameter {
        name,
        ty,
        required: false,
        default: None,
        choices: &[],
    }
}
const fn required(name: &'static str, ty: &'static str) -> Parameter {
    Parameter {
        required: true,
        ..optional(name, ty)
    }
}
const fn defaulted(name: &'static str, ty: &'static str, value: &'static str) -> Parameter {
    Parameter {
        default: Some(value),
        ..optional(name, ty)
    }
}
const fn choice(
    name: &'static str,
    choices: &'static [&'static str],
    default: Option<&'static str>,
) -> Parameter {
    Parameter {
        choices,
        default,
        ..optional(name, "string")
    }
}

pub(crate) const COMMON: &[Parameter] = &[
    required("kind", "string"),
    optional("name", "string"),
    optional("desc", "string"),
    choice("severity", &["error", "warning"], Some("error")),
    optional("message", "string"),
    optional("report", "report"),
    optional("export_when", "tag condition"),
];

#[derive(Serialize)]
pub(crate) struct Description {
    pub kind: &'static str,
    pub summary: &'static str,
    pub parameters: &'static [Parameter],
    #[serde(skip)]
    example_body: &'static str,
}
#[derive(Serialize)]
pub(crate) struct Entry {
    #[serde(flatten)]
    pub rule: &'static Description,
    pub scope: &'static str,
    pub declaration: &'static str,
    pub example: String,
}

pub(crate) fn lookup(kind: &str) -> Option<&'static Description> {
    RULES.iter().find(|rule| rule.kind == kind)
}

pub(crate) fn entries() -> Vec<Entry> {
    let registry = ValidatorRegistry::with_builtin_validators();
    registry
        .builtin_kinds()
        .map(|(kind, scope)| {
            let rule = lookup(kind).expect("every built-in has a catalog entry");
            let (scope, declaration) = match scope {
                ValidatorScope::Field => ("field", "tables.fields.validators"),
                ValidatorScope::Record => ("record", "tables.validators"),
                ValidatorScope::Table => ("table", "tables.validators"),
                ValidatorScope::DataSet => unreachable!("no dataset declarations"),
            };
            let example = format!(
                "[[{declaration}]]\nkind = \"{kind}\"\n{}",
                rule.example_body
            )
            .trim_end()
            .to_owned();
            Entry {
                rule,
                scope,
                declaration,
                example,
            }
        })
        .collect()
}

const GROUP: Parameter = optional("group_by", "field[]");
const FIELD: Parameter = required("field", "field");
const RELATIONS: Parameter = required("relations", "FK[]");
const MIN: Parameter = optional("min", "number");
const MAX: Parameter = optional("max", "number");
const LOW: Parameter = optional("min", "non-negative integer");
const HIGH: Parameter = optional("max", "non-negative integer");
const EMPTY: Parameter = defaulted("allow_empty", "boolean", "true");
const EX_MIN: Parameter = defaulted("exclusive_min", "boolean", "false");
const EX_MAX: Parameter = defaulted("exclusive_max", "boolean", "false");
const OP: Parameter = Parameter {
    choices: &["==", "!=", "<", "<=", ">", ">="],
    ..required("op", "string")
};
const LEFT: Parameter = required("left", "field");
const RIGHT: Parameter = required("right", "field");
const SKIP: Parameter = defaulted("skip_if_either_empty", "boolean", "true");
const START: Parameter = required("start", "field");
const END: Parameter = required("end", "field");
const MODE: Parameter = choice(
    "mode",
    &["numeric", "datetime", "unix_seconds", "unix_millis"],
    Some("numeric"),
);
const BOUNDS: Parameter = choice("bounds", &["left_closed", "closed"], Some("left_closed"));
const PRESENCE: &[Parameter] = &[
    required("fields", "field[]"),
    optional("when", "row condition"),
];
const INTERVAL: &[Parameter] = &[START, END, MODE, BOUNDS, GROUP];

const RULES: &[Description] = &[
    Description {
        kind: "group_count",
        summary: "Count matching rows per visible group or referenced parent, including empty groups.",
        parameters: &[
            GROUP,
            optional("relation", "FK"),
            optional("parent_when", "row condition"),
            optional("when", "row condition"),
            optional("min", "non-negative integer"),
            optional("max", "non-negative integer"),
        ],
        example_body: "group_by = [\"pool_id\"]\nwhen = { field = \"enabled\", equals = true }\nmin = 1\nmax = 1",
    },
    Description {
        kind: "symmetric_relation",
        summary: "Require a reverse edge for each reference within a group.",
        parameters: &[
            GROUP,
            required("key", "field"),
            FIELD,
            choice("missing", &["error", "ignore"], Some("error")),
        ],
        example_body: "key = \"id\"\nfield = \"ids\"",
    },
    Description {
        kind: "unique_across_lists",
        summary: "同组列表存在重复配置",
        parameters: &[
            FIELD,
            GROUP,
            defaulted("empty_as_default", "boolean", "false"),
        ],
        example_body: "field = \"ids\"\ngroup_by = [\"pool_id\"]",
    },
    Description {
        kind: "list_contains",
        summary: "列表成员不符合要求",
        parameters: &[
            FIELD,
            required("value_field", "field"),
            defaulted("expected", "boolean", "true"),
        ],
        example_body: "field = \"ids\"\nvalue_field = \"id\"",
    },
    Description {
        kind: "same_length",
        summary: "列表长度不一致",
        parameters: &[required("fields", "field[]")],
        example_body: "fields = [\"ids\", \"prices\"]",
    },
    Description {
        kind: "arithmetic",
        summary: "Bound an integer sum, product or difference, optionally adding another field.",
        parameters: &[
            required("fields", "field[]"),
            choice("op", &["sum", "product", "difference"], Some("sum")),
            optional("add_field", "field"),
            optional("min", "integer"),
            optional("max", "integer"),
        ],
        example_body: "fields = [\"amount\", \"level\"]\nop = \"product\"\nmax = 4294967295",
    },
    Description {
        kind: "at_least_one",
        summary: "Require at least one populated field among two or more distinct fields.",
        parameters: PRESENCE,
        example_body: "fields = [\"amount\", \"coins\"]",
    },
    Description {
        kind: "color",
        summary: "Check a color field. Set at least one channel or alpha bound.",
        parameters: &[
            optional("channels", "string[]"),
            MIN,
            MAX,
            optional("alpha_min", "number"),
            optional("alpha_max", "number"),
            choice("channel", &["byte", "normalized"], None),
            choice("space", &["srgb", "linear"], None),
            EMPTY,
        ],
        example_body: "channels = [\"r\", \"g\", \"b\"]\nmin = 0",
    },
    Description {
        kind: "compare",
        summary: "Compare scalars, list pairs or sets (subset, disjoint).",
        parameters: &[
            LEFT,
            Parameter {
                choices: &["==", "!=", "<", "<=", ">", ">=", "subset", "disjoint"],
                ..OP
            },
            RIGHT,
            SKIP,
            choice("mode", &["scalar", "pairwise", "set"], Some("scalar")),
        ],
        example_body: "left = \"amount\"\nop = \"<=\"\nright = \"limit\"",
    },
    Description {
        kind: "continuous",
        summary: "Check integer sequences by local group or by parent with fixed or dynamic bounds.",
        parameters: &[
            FIELD,
            GROUP,
            optional("relation", "FK"),
            optional("parent_when", "row condition"),
            optional("start_field", "field"),
            optional("end_field", "field"),
            optional("start", "integer"),
            optional("end", "integer"),
            defaulted("step", "integer", "1"),
        ],
        example_body: "field = \"level\"\nstart = 1",
    },
    Description {
        kind: "cross_table_compare",
        summary: "Compare scalar fields via a single foreign key or grouped list edges.",
        parameters: &[
            optional("relation", "FK"),
            optional("edges", "edges"),
            LEFT,
            OP,
            RIGHT,
            SKIP,
        ],
        example_body: "relation = \"item\"\nleft = \"amount\"\nop = \"<=\"\nright = \"limit\"",
    },
    Description {
        kind: "date_range",
        summary: "Require start before end. Use RFC 3339 with offset or explicit Unix units.",
        parameters: &[
            START,
            END,
            choice(
                "mode",
                &["datetime", "unix_seconds", "unix_millis"],
                Some("datetime"),
            ),
        ],
        example_body: "start = \"begin_at\"\nend = \"end_at\"",
    },
    Description {
        kind: "exactly_one",
        summary: "Require exactly one populated field among two or more distinct fields.",
        parameters: PRESENCE,
        example_body: "fields = [\"amount\", \"coins\"]",
    },
    Description {
        kind: "foreign_key",
        summary: "Reference a unique key, an ordered tuple of sibling members or typed discriminator cases.",
        parameters: &[
            optional("fields", "field[]"),
            optional("target_table", "string"),
            optional("discriminator", "field"),
            optional("cases", "cases"),
            optional("target_index", "string"),
            optional("allow_empty", "boolean"),
            optional("requires", "string[]"),
            optional("excludes", "string[]"),
            optional("target_when", "row condition"),
        ],
        example_body: "target_table = \"items\"\ntarget_when = { field = \"enabled\", equals = true }",
    },
    Description {
        kind: "fragment_presence",
        summary: "Require or exclude other fragments when a fragment is active.",
        parameters: &[
            required("fragment", "string"),
            optional("requires", "string[]"),
            optional("excludes", "string[]"),
        ],
        example_body: "fragment = \"equipment\"\nexcludes = [\"stack\"]",
    },
    Description {
        kind: "interval_coverage",
        summary: "Cover the requested range, including its edges. Use quoted RFC 3339 limits for datetime.",
        parameters: &[
            START,
            END,
            MODE,
            BOUNDS,
            GROUP,
            required("min", "number or string"),
            required("max", "number or string"),
        ],
        example_body: "start = \"lo\"\nend = \"hi\"\nbounds = \"closed\"\nmin = 1\nmax = 100",
    },
    Description {
        kind: "list_length",
        summary: "Limit scalar or struct list size. Set min, max or both.",
        parameters: &[LOW, HIGH],
        example_body: "min = 1\nmax = 5",
    },
    Description {
        kind: "max_depth",
        summary: "Limit dependency depth in self-references to the primary index.",
        parameters: &[RELATIONS, required("max", "non-negative integer")],
        example_body: "relations = [\"item\"]\nmax = 5",
    },
    Description {
        kind: "monotonic",
        summary: "Check comparable scalar values within each group sorted by order_by.",
        parameters: &[
            FIELD,
            GROUP,
            required("order_by", "field"),
            choice(
                "direction",
                &["increasing", "decreasing"],
                Some("increasing"),
            ),
            defaulted("strict", "boolean", "true"),
            defaulted("skip_equal_order_key", "boolean", "false"),
        ],
        example_body: "field = \"amount\"\norder_by = \"level\"",
    },
    Description {
        kind: "mutually_exclusive",
        summary: "Require at most one populated field among two or more distinct fields.",
        parameters: PRESENCE,
        example_body: "fields = [\"amount\", \"coins\"]",
    },
    Description {
        kind: "no_cycle",
        summary: "Reject cycles in self-references to the primary index.",
        parameters: &[RELATIONS],
        example_body: "relations = [\"item\"]",
    },
    Description {
        kind: "no_gap",
        summary: "Detect internal gaps in merged intervals.",
        parameters: INTERVAL,
        example_body: "start = \"lo\"\nend = \"hi\"",
    },
    Description {
        kind: "no_isolated",
        summary: "Reject nodes with no incoming or outgoing edges in the selected self-references.",
        parameters: &[RELATIONS],
        example_body: "relations = [\"item\"]",
    },
    Description {
        kind: "no_overlap",
        summary: "Reject overlapping intervals within each group.",
        parameters: INTERVAL,
        example_body: "start = \"lo\"\nend = \"hi\"",
    },
    Description {
        kind: "placeholder",
        summary: "Match placeholder names and counts across string or text fields. Escape braces with {{ and }}.",
        parameters: &[
            required("source", "field"),
            required("translations", "field[]"),
        ],
        example_body: "source = \"zh\"\ntranslations = [\"en\"]",
    },
    Description {
        kind: "range",
        summary: "Bound an int or float, optionally at selected positions within each group.",
        parameters: &[
            MIN,
            MAX,
            EX_MIN,
            EX_MAX,
            EMPTY,
            optional("position", "position"),
        ],
        example_body: "min = 0\nmax = 100",
    },
    Description {
        kind: "reachable",
        summary: "Require reachability from one or more primary keys through self-references.",
        parameters: &[
            RELATIONS,
            required("roots", "scalar[]"),
            choice("direction", &["forward", "reverse"], Some("forward")),
        ],
        example_body: "relations = [\"item\"]\nroots = [1]",
    },
    Description {
        kind: "regex",
        summary: "Match a string, text, asset or enum field against a regular expression.",
        parameters: &[
            required("pattern", "string"),
            defaulted("case_sensitive", "boolean", "true"),
            EMPTY,
            choice("match_mode", &["full", "search"], Some("full")),
        ],
        example_body: "pattern = \"^[a-z0-9_]+$\"",
    },
    Description {
        kind: "required_when",
        summary: "Require a field when a row condition matches.",
        parameters: &[FIELD, required("when", "row condition")],
        example_body: "field = \"amount\"\nwhen = { field = \"enabled\", equals = true }",
    },
    Description {
        kind: "string_length",
        summary: "Count characters or bytes in a string, text or asset field. Set exact or at least one of min and max.",
        parameters: &[
            LOW,
            HIGH,
            optional("exact", "non-negative integer"),
            EMPTY,
            choice(
                "unit",
                &["unicode_scalar", "utf8_bytes"],
                Some("unicode_scalar"),
            ),
            defaulted("trim_before_count", "boolean", "false"),
        ],
        example_body: "max = 32",
    },
    Description {
        kind: "sum",
        summary: "Check a group sum or sum a member within each struct list (list[].member). Set equals or at least one of min and max.",
        parameters: &[
            FIELD,
            GROUP,
            optional("equals", "number"),
            MIN,
            MAX,
            defaulted("epsilon", "number", "0"),
            defaulted("skip_empty", "boolean", "false"),
        ],
        example_body: "field = \"weight\"\nequals = 100",
    },
    Description {
        kind: "unique_within_list",
        summary: "Reject duplicate scalar elements or a tuple of struct members (by).",
        parameters: &[optional("by", "string or string[]")],
        example_body: "",
    },
    Description {
        kind: "vector",
        summary: "Set at least one component or magnitude bound for a vector field.",
        parameters: &[
            optional("components", "string[]"),
            MIN,
            MAX,
            EX_MIN,
            EX_MAX,
            optional("magnitude_min", "number"),
            optional("magnitude_max", "number"),
            defaulted("exclusive_magnitude_min", "boolean", "false"),
            defaulted("exclusive_magnitude_max", "boolean", "false"),
            EMPTY,
        ],
        example_body: "magnitude_max = 100",
    },
    Description {
        kind: "weighted_sum",
        summary: "Sum value times non-negative weight per group. Integer inputs require integer equals and tolerance.",
        parameters: &[
            required("value", "field"),
            required("weight", "field"),
            required("equals", "number"),
            defaulted("tolerance", "number", "0"),
            GROUP,
        ],
        example_body: "value = \"amount\"\nweight = \"weight\"\nequals = 340\ngroup_by = [\"pool_id\"]",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompiledValidationPlan, MetaModel};
    use std::collections::BTreeSet;

    #[test]
    fn catalog_exactly_matches_registry_and_parameter_names_are_unique() {
        let entries = entries();
        assert_eq!(entries.len(), RULES.len());
        assert!(entries.windows(2).all(|p| p[0].rule.kind < p[1].rule.kind));
        for entry in entries {
            let mut names = BTreeSet::new();
            for param in COMMON.iter().chain(entry.rule.parameters) {
                assert!(
                    names.insert(param.name),
                    "duplicate {}.{}",
                    entry.rule.kind,
                    param.name
                );
                assert!(!param.required || param.default.is_none());
                if let Some(default) = param.default {
                    assert!(param.choices.is_empty() || param.choices.contains(&default));
                }
            }
        }
    }

    #[test]
    fn every_example_compiles_against_a_representative_schema() {
        let registry = ValidatorRegistry::with_builtin_validators();
        let mut base = String::from(
            r#"
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="by_id"
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="item_id"
type="int"
foreign_key={name="item",target_table="items",allow_empty=true}
"#,
        );
        for (ty, fields) in [
            (
                "int",
                &[
                    "amount", "coins", "limit", "lo", "hi", "pool_id", "level", "weight",
                ][..],
            ),
            ("string", &["zh", "en", "begin_at", "end_at"][..]),
            ("int[]", &["ids", "prices"][..]),
            ("bool", &["enabled"][..]),
        ] {
            for field in fields {
                base.push_str(&format!("[[tables.fields]]\nname='{field}'\ntype='{ty}'\n"));
            }
        }
        for entry in entries() {
            let mut schema = base.clone();
            if entry.rule.kind == "fragment_presence" {
                schema = schema.replace("sources = [{ path = \"items.csv\" }]", "polymorphic=true\nsources=[{provider='csv',path='items.csv',fragments=['equipment']}]");
                schema.push_str(
                    "[[tables.fragments]]\nname='equipment'\n[[tables.fragments]]\nname='stack'\n",
                );
            }
            if entry.scope == "field" {
                let ty = match entry.rule.kind {
                    "color" => "color",
                    "vector" => "vector3",
                    "range" | "foreign_key" => "int",
                    "unique_within_list" | "list_length" => "int[]",
                    _ => "string",
                };
                schema.push_str(&format!("[[tables.fields]]\nname='sample'\ntype='{ty}'\n"));
                match ty {
                    "color" => schema.push_str(
                        "color_format='hex_rgb'\ncolor_channel='byte'\nalpha='default_opaque'\n",
                    ),
                    "vector3" => schema.push_str("vector_format='tuple'\n"),
                    _ => {}
                }
            }
            schema.push_str(&entry.example);
            schema.push_str("\nreport = {title='{rule}',explanation='{table}',hint='Check {actual} against {expected}'}\n");
            let model = MetaModel::from_toml_str(&schema).unwrap();
            let linked = model.link().unwrap();
            CompiledValidationPlan::compile(&linked, &registry)
                .unwrap_or_else(|e| panic!("{}: {e}", entry.example));
            for parameter in entry.rule.parameters.iter().filter(|p| p.required) {
                assert!(
                    entry
                        .example
                        .lines()
                        .any(|line| line.starts_with(&format!("{} =", parameter.name))),
                    "{}",
                    entry.example
                );
            }
        }
    }
}
