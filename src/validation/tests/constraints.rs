// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::diagnostic::code::*;

const TABLE: &str = r#"
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
row_export={excluded_tags_field="hide"}
[[tables.fields]]
name="hide"
type="string"
export=false
[[tables.fields]]
name="category"
type="string"
export=false
[[tables.fields]]
name="level"
type="int"
[[tables.fields]]
name="flag"
type="bool"
[[tables.fields]]
name="ids"
type="int[]"
"#;

fn data(rows: &[&[(&str, &str)]]) -> DataSet {
    DataSet::new(vec![DataTable::new(
        "items",
        rows.iter()
            .map(|row| {
                row.iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<crate::data::DataRow>()
            })
            .collect(),
    )])
}

fn evaluate(schema: &str, rows: &[&[(&str, &str)]]) -> ValidationReport {
    let model = MetaModel::from_toml_str(schema).unwrap();
    let linked = model.link().unwrap();
    match validate_data_set_for_target_with_report(
        &linked,
        &TargetTags::new(["client"]),
        &data(rows),
    ) {
        Ok(report) => report,
        Err(error) => validation_report_error::<()>(Err(error)),
    }
}

#[test]
fn typed_list_duplicates_and_bounds_preserve_original_indices() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields.validators]]
kind="unique_within_list"
[[tables.fields.validators]]
kind="list_length"
min=1
max=3
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("ids", "[1,2,3]")],
            &[],
            &[("ids", "[]")],
            &[("ids[0]", "007"), ("ids[1]", "7"), ("ids[2]", "7")],
            &[("ids", "[1,2,3,4]")],
            &[("ids", "[2,2]"), ("hide", "client")],
        ],
    );
    assert_eq!(report.issues.len(), 4, "{report:?}");
    let duplicates = report
        .issues
        .iter()
        .filter(|i| i.code == CF_VALIDATION_DUPLICATE_LIST_ELEMENT)
        .collect::<Vec<_>>();
    assert_eq!(duplicates.len(), 2);
    for (index, issue) in duplicates.iter().enumerate() {
        assert_eq!(
            issue.location.field.as_deref().unwrap(),
            format!("ids[{}]", index + 1)
        );
        assert_eq!(issue.related_locations[0].field.as_deref(), Some("ids[0]"));
        assert_eq!(issue.current_value.as_deref(), Some("7"));
    }
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|i| i.code == CF_VALIDATION_LIST_LENGTH)
            .map(|i| i.current_value.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["0", "4"]
    );
}

#[test]
fn nested_lists_use_defaults_both_layouts_and_visibility() {
    let schema = r#"
[[structs]]
name="Reward"
[[structs.fields]]
name="ids"
type="int[]"
default=[1,1]
[[structs.fields.validators]]
kind="unique_within_list"
[[structs.fields.validators]]
kind="list_length"
min=2
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
[[tables.fields]]
name="visible"
type="Reward"
[[tables.fields]]
name="hidden"
type="Reward"
export=false
"#;
    let report = evaluate(
        schema,
        &[
            &[("visible", r#"{}"#), ("hidden", r#"{"ids":[1,1]}"#)],
            &[("visible.ids[0]", "4")],
            &[("visible", r#"{"ids":[]}"#)],
        ],
    );
    assert_eq!(report.issues.len(), 3, "{report:?}");
    assert_eq!(
        report.issues[0].location.field.as_deref(),
        Some("visible.ids[1]")
    );
    assert_eq!(
        report.issues[1].location.field.as_deref(),
        Some("visible.ids")
    );
    assert_eq!(report.issues[2].current_value.as_deref(), Some("0"));
}

#[test]
fn group_rules_count_false_zero_and_nonempty_lists() {
    for (kind, failed) in [
        ("mutually_exclusive", vec![2]),
        ("at_least_one", vec![0]),
        ("exactly_one", vec![0, 2]),
    ] {
        let schema = format!(
            r#"{TABLE}
[[tables.validators]]
kind="{kind}"
fields=["flag","level","ids"]
when={{field="category",equals="active"}}
"#
        );
        let report = evaluate(
            &schema,
            &[
                &[("category", "active"), ("ids", "[]")],
                &[("category", "active"), ("flag", "false")],
                &[("category", "active"), ("level", "0"), ("flag", "false")],
                &[("category", "active"), ("ids", "[1]")],
                &[],
            ],
        );
        assert_eq!(
            report
                .issues
                .iter()
                .map(|i| i.location.row_index.unwrap())
                .collect::<Vec<_>>(),
            failed,
            "{report:?}"
        );
    }
}

#[test]
fn group_defaults_custom_warning_and_parse_errors() {
    let schema = format!(
        r#"{TABLE}
default=[9]
[[tables.validators]]
kind="exactly_one"
name="pick"
fields=["level","ids"]
severity="warning"
message="choose a reward"
"#
    );
    let report = evaluate(&schema, &[&[], &[("level", "0")]]);
    assert_eq!(report.issues.len(), 1);
    let issue = &report.issues[0];
    assert_eq!(issue.validator, "pick");
    assert_eq!(issue.message, "choose a reward");
    assert_eq!(issue.severity, ValidationSeverity::Warning);
    assert_eq!(issue.related_locations.len(), 1);
    let report = evaluate(&schema, &[&[("ids", "bad")]]);
    assert!(
        report
            .issues
            .iter()
            .all(|i| i.code != CF_VALIDATION_EXACTLY_ONE)
    );
    assert!(!report.issues.is_empty());
}

#[test]
fn sequence_checks_filtered_sorted_groups_and_endpoints() {
    let schema = format!(
        r#"{TABLE}
[[tables.validators]]
kind="continuous"
field="level"
group_by=["category"]
start=1
step=2
end=5
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("level", "5"), ("category", "a")],
            &[("level", "1"), ("category", "a")],
            &[("level", "3"), ("category", "a"), ("hide", "client")],
            &[("level", "3"), ("category", "b")],
            &[("level", "3"), ("category", "b")],
            &[("level", "5"), ("category", "c")],
            &[("level", "1"), ("category", "c")],
            &[("level", "3"), ("category", "c")],
        ],
    );
    assert_eq!(report.issues.len(), 4, "{report:?}");
    assert!(
        report
            .issues
            .iter()
            .all(|i| i.code == CF_VALIDATION_CONTINUOUS)
    );
    let gap = report
        .issues
        .iter()
        .find(|i| i.expected.as_ref().unwrap().contains("category=a"))
        .unwrap();
    assert_eq!(gap.location.row_index, Some(0));
    assert_eq!(gap.related_locations[0].row_index, Some(1));
    assert!(gap.expected.as_ref().unwrap().contains("3 after 1"));
}

#[test]
fn sequence_does_not_overflow_at_integer_limits() {
    let schema =
        format!("{TABLE}\n[[tables.validators]]\nkind='continuous'\nfield='level'\nstep=3");
    let report = evaluate(
        &schema,
        &[
            &[("level", "9223372036854775806")],
            &[("level", "9223372036854775807")],
        ],
    );
    assert_eq!(report.issues.len(), 1);
    assert!(
        report.issues[0]
            .expected
            .as_ref()
            .unwrap()
            .contains("9223372036854775809")
    );
}

#[test]
fn rejects_invalid_options_types_and_scopes() {
    for options in [
        "[[tables.fields.validators]]\nkind='list_length'",
        "[[tables.fields.validators]]\nkind='list_length'\nmin=-1",
        "[[tables.fields.validators]]\nkind='list_length'\nmin=2\nmax=1",
        "[[tables.fields.validators]]\nkind='unique_within_list'\nfoo=true",
        "[[tables.validators]]\nkind='unique_within_list'",
        "[[tables.validators]]\nkind='exactly_one'\nfields=['level','level']",
        "[[tables.validators]]\nkind='mutually_exclusive'\nfields=['flag','missing']",
        "[[tables.validators]]\nkind='at_least_one'\nfields=['flag']",
        "[[tables.validators]]\nkind='continuous'\nfield='ids'",
        "[[tables.validators]]\nkind='continuous'\nfield='level'\nstep=0",
        "[[tables.validators]]\nkind='continuous'\nfield='level'\nstep=2\nstart=1\nend=4",
    ] {
        let model = MetaModel::from_toml_str(&format!("{TABLE}\n{options}")).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{options}"
        );
    }
}

#[test]
fn active_operands_must_be_visible_and_inactive_rules_skip_hidden_fields() {
    for options in [
        "kind='exactly_one'\nfields=['category','level']",
        "kind='continuous'\nfield='level'",
    ] {
        let schema = format!("{TABLE}\n[[tables.validators]]\n{options}\nseverity='warning'")
            .replace("name=\"level\"", "name=\"level\"\nexport=false");
        let report = evaluate(&schema, &[&[]]);
        assert_eq!(report.issues[0].code, CF_VALIDATION_INVALID_CONFIG);
        assert_eq!(report.issues[0].severity, ValidationSeverity::Error);
        let inactive = format!("{schema}\nexport_when={{any=['server']}}");
        assert!(evaluate(&inactive, &[&[]]).issues.is_empty());
    }
}

#[test]
fn sequence_skips_missing_and_invalid_groups_without_hiding_independent_gaps() {
    let schema = format!(
        "{TABLE}\n[[tables.validators]]\nkind='continuous'\nfield='level'\ngroup_by=['category']"
    );
    let report = evaluate(
        &schema,
        &[
            &[("category", "a"), ("level", "1")],
            &[("category", "a"), ("level", "invalid")],
            &[("category", "a"), ("level", "3")],
            &[("category", "b")],
            &[("category", "c"), ("level", "1")],
            &[("category", "c"), ("level", "4")],
        ],
    );
    let gaps = report
        .issues
        .iter()
        .filter(|i| i.code == CF_VALIDATION_CONTINUOUS)
        .collect::<Vec<_>>();
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0].location.row_index, Some(5));
    assert!(report.issues.iter().any(|i| i.code == CF_DATA_INVALID_TYPE));
}

#[test]
fn presence_trims_blank_strings_and_list_validators_reject_scalar_fields() {
    let table = TABLE.replace("type=\"int[]\"", "type=\"string\"");
    let schema =
        format!("{table}\n[[tables.validators]]\nkind='at_least_one'\nfields=['ids','level']");
    let report = evaluate(&schema, &[&[("ids", "  ")], &[("ids", "coin")]]);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].code, CF_VALIDATION_AT_LEAST_ONE);
    for kind in ["list_length", "unique_within_list"] {
        let model = MetaModel::from_toml_str(&format!(
            "{table}\n[[tables.fields.validators]]\nkind='{kind}'"
        ))
        .unwrap();
        let linked = model.link().unwrap();
        expect_validator_config_issue(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators()),
            &format!("validator.{kind}"),
        );
    }
}

const TEXT_RULE: &str = r#"
[[tables.fields]]
name="zh"
type="string"
[[tables.fields]]
name="en"
type="string"
[[tables.fields]]
name="ja"
type="string"
[[tables.validators]]
kind="placeholder"
source="zh"
translations=["en","ja"]
"#;

#[test]
fn placeholder_matches_multisets_and_reports_source_once() {
    let schema = format!("{TABLE}{TEXT_RULE}");
    let report = evaluate(
        &schema,
        &[
            &[
                ("zh", "奖励 {n} {0}"),
                ("en", "{0} {n}"),
                ("ja", "{{literal}} {n}{0}"),
            ],
            &[("zh", "{n}{n}"), ("en", "{N}{n}"), ("ja", "{n}{n}")],
            &[("zh", "{bad"), ("en", "{"), ("ja", "}")],
            &[("zh", "{id}"), ("en", "{id"), ("ja", "")],
            &[("zh", "{id}"), ("hide", "client")],
        ],
    );
    assert_eq!(report.issues.len(), 4, "{report:?}");
    assert!(
        report
            .issues
            .iter()
            .all(|x| x.code == CF_VALIDATION_PLACEHOLDER)
    );
    let mismatch = report
        .issues
        .iter()
        .find(|x| x.location.row_index == Some(1))
        .unwrap();
    assert_eq!(mismatch.location.field.as_deref(), Some("en"));
    assert_eq!(mismatch.related_locations[0].field.as_deref(), Some("zh"));
    assert_eq!(
        mismatch.current_value.as_deref(),
        Some(r#"missing {"n": 1}, extra {"N": 1}"#)
    );
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|x| x.location.field.as_deref() == Some("zh"))
            .count(),
        1
    );
}

const WEIGHT_RULE: &str = r#"
[[tables.fields]]
name="weight"
type="int"
[[tables.validators]]
kind="weighted_sum"
value="level"
weight="weight"
equals=340
group_by=["category"]
"#;

#[test]
fn weighted_sum_groups_exactly_and_skips_filtered_rows() {
    let schema = format!("{TABLE}{WEIGHT_RULE}");
    let report = evaluate(
        &schema,
        &[
            &[("level", "2"), ("weight", "30"), ("category", "A")],
            &[("level", "4"), ("weight", "70"), ("category", "A")],
            &[
                ("level", "1"),
                ("weight", "1"),
                ("category", "A"),
                ("hide", "client"),
            ],
            &[("level", "3"), ("weight", "100"), ("category", "B")],
        ],
    );
    assert_eq!(report.issues.len(), 1, "{report:?}");
    let issue = &report.issues[0];
    assert_eq!(issue.code, CF_VALIDATION_WEIGHTED_SUM);
    assert_eq!(issue.context["group"], "category=B");
    assert_eq!(issue.current_value.as_deref(), Some("300"));
    let schema = schema.replace("340", "9007199254740993");
    assert_eq!(
        evaluate(
            &schema,
            &[&[("level", "9007199254740992"), ("weight", "1")]]
        )
        .issues
        .len(),
        1
    );
    assert!(
        evaluate(
            &format!("{schema}\ntolerance=1"),
            &[&[("level", "9007199254740992"), ("weight", "1")]]
        )
        .issues
        .is_empty()
    );
}

#[test]
fn weighted_sum_rejects_invalid_rows_without_mismatch_noise() {
    let schema = format!("{TABLE}{WEIGHT_RULE}");
    for row in [
        &[("level", "9223372036854775807"), ("weight", "2")][..],
        &[("level", "3"), ("weight", "-1")],
        &[("level", "3")],
        &[("weight", "1")],
    ] {
        let report = evaluate(&schema, &[row]);
        assert_eq!(report.issues.len(), 1, "{report:?}");
        assert_eq!(report.issues[0].code, CF_VALIDATION_WEIGHTED_SUM);
    }
    let report = evaluate(
        &schema,
        &[
            &[("level", "9223372036854775807"), ("weight", "1")],
            &[("level", "1"), ("weight", "1")],
        ],
    );
    assert_eq!(report.issues[0].location.row_index, Some(1));
}

#[test]
fn weighted_float_handles_tolerance_negative_weights_and_overflow() {
    let schema = format!(
        "{TABLE}{}\ntolerance=0.01",
        WEIGHT_RULE.replace("type=\"int\"", "type=\"float\"")
    );
    for (w, n) in [("0.99999", 0), ("0.95", 1), ("-1", 1), ("1e308", 1)] {
        let report = evaluate(&schema, &[&[("level", "340"), ("weight", w)]]);
        assert_eq!(report.issues.len(), n, "{report:?}");
    }
}

const RELATION: &str = r#"
[[tables.fields]]
name="ref_id"
type="int"
[[tables.fields]]
name="region"
type="string"
[[tables.indexes]]
name="by_region"
fields=["level","region"]
unique=true
[[tables.foreign_keys]]
name="ref"
fields=["ref_id","region"]
target_table="items"
target_index="by_region"
allow_empty=true
[[tables.validators]]
kind="cross_table_compare"
relation="ref"
left="level"
right="level"
op="<="
"#;

#[test]
fn cross_table_compare_matches_composite_keys_and_defers_unresolved_keys_to_fk() {
    let schema = format!("{TABLE}{RELATION}");
    let report = evaluate(
        &schema,
        &[
            &[("level", "1"), ("ref_id", "1"), ("region", "A")],
            &[("level", "3"), ("ref_id", "1"), ("region", "A")],
            &[("level", "3"), ("ref_id", "3"), ("region", "B")],
            &[("level", "4"), ("ref_id", "99"), ("region", "A")],
        ],
    );
    let issues: Vec<_> = report
        .issues
        .iter()
        .filter(|x| x.code == CF_VALIDATION_CROSS_TABLE_COMPARE)
        .collect();
    assert_eq!(issues.len(), 1, "{report:?}");
    assert_eq!(issues[0].location.row_index, Some(1));
    assert_eq!(issues[0].related_locations[0].row_index, Some(0));
    assert_eq!(issues[0].context["relation"], "ref");
    assert!(
        report
            .issues
            .iter()
            .any(|x| x.code == CF_DATA_INVALID_FOREIGN_KEY)
    );
}

#[test]
fn business_rules_validate_declarations_and_visibility() {
    for bad in [
        TEXT_RULE.replace("\"en\",\"ja\"", "\"en\",\"en\""),
        TEXT_RULE.replace("\"en\",\"ja\"", "\"level\""),
        TEXT_RULE.replace("\"en\",\"ja\"", ""),
        RELATION.replace("relation=\"ref\"", "relation=\"unknown\""),
        RELATION.replace("right=\"level\"", "right=\"region\""),
        RELATION.replace("<=", "="),
        WEIGHT_RULE.replace("340", "0.5"),
        WEIGHT_RULE.replace("value=\"level\"", "value=\"flag\""),
        format!("{WEIGHT_RULE}\ntolerance=-1"),
        WEIGHT_RULE.replace("equals=340", ""),
    ] {
        let model = MetaModel::from_toml_str(&format!("{TABLE}{bad}")).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{bad}"
        );
    }
    for rule in [
        TEXT_RULE.replace("name=\"ja\"", "name=\"ja\"\nexport=false"),
        RELATION.replace("allow_empty=true", "allow_empty=true\nexport=false"),
    ] {
        let report = evaluate(&format!("{TABLE}{rule}"), &[]);
        assert!(
            report
                .issues
                .iter()
                .any(|x| x.code == CF_VALIDATION_INVALID_CONFIG),
            "{report:?}"
        );
    }
}

#[test]
fn cross_table_compare_handles_missing_operands_and_ambiguous_targets() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields]]
name="amount"
type="int"
{RELATION}"#
    )
    .replace(r#"left="level""#, r#"left="amount""#);
    let first = &[("level", "1"), ("region", "A"), ("ref_id", "1")][..];
    let other = &[
        ("level", "2"),
        ("region", "A"),
        ("ref_id", "1"),
        ("amount", "2"),
    ][..];
    let report = evaluate(&schema, &[first]);
    assert!(report.issues.is_empty(), "{report:?}");
    let strict = evaluate(&format!("{schema}\nskip_if_either_empty=false"), &[first]);
    assert_eq!(strict.issues[0].code, CF_VALIDATION_CROSS_TABLE_COMPARE);
    for rows in [
        vec![first, first, other],
        vec![other],
        vec![
            &[
                ("level", "1"),
                ("region", "A"),
                ("ref_id", "1"),
                ("hide", "client"),
            ][..],
            other,
        ],
    ] {
        let report = evaluate(&schema, &rows);
        assert!(!report.issues.is_empty());
        assert!(
            report
                .issues
                .iter()
                .all(|x| x.code != CF_VALIDATION_CROSS_TABLE_COMPARE),
            "{report:?}"
        );
    }
}

#[test]
fn cross_table_compare_rejects_list_relation() {
    let schema = format!(
        "{}\n[[tables.validators]]\nkind='cross_table_compare'\nrelation='ingredients'\nleft='id'\nright='id'\nop='=='",
        RECIPE_RULE.split("[[tables.validators]]").next().unwrap()
    );
    let model = MetaModel::from_toml_str(&schema).unwrap();
    let linked = model.link().unwrap();
    assert!(
        CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
            .is_err()
    );
}

#[test]
fn float_overflow_does_not_corrupt_later_rows() {
    let schema = format!(
        "{TABLE}{}",
        WEIGHT_RULE.replace("type=\"int\"", "type=\"float\"")
    );
    let report = evaluate(
        &schema,
        &[
            &[("level", "100"), ("weight", "1e308")],
            &[("level", "1"), ("weight", "1")],
        ],
    );
    assert_eq!(report.issues.len(), 1, "{report:?}");
}

#[test]
fn mixed_weighted_sum_blocks_inexact_integer_conversion() {
    let rule = WEIGHT_RULE
        .replace("type=\"int\"", "type=\"float\"")
        .replace("340", "9007199254740992");
    let schema = format!("{TABLE}{rule}");
    let report = evaluate(
        &schema,
        &[&[("level", "9007199254740993"), ("weight", "1")]],
    );
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].code, CF_VALIDATION_WEIGHTED_SUM);
    assert!(
        evaluate(
            &schema,
            &[&[("level", "9007199254740992"), ("weight", "1")]]
        )
        .issues
        .is_empty()
    );
}

#[test]
fn integer_sum_checks_each_group_independently_after_input_errors() {
    let schema = format!(
        r#"{TABLE}
[[tables.validators]]
kind="sum"
group_by=["category"]
field="level"
min=9007199254740993
epsilon=1
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("category", "a")],
            &[("category", "b"), ("level", "9007199254740992")],
            &[("category", "c"), ("level", "9007199254740993")],
        ],
    );
    assert_eq!(report.issues.len(), 2, "{report:?}");
    assert!(report.issues.iter().any(
        |issue| issue.code == CF_VALIDATION_SUM_INPUT && issue.context["group"] == "category=a"
    ));
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.code == "CF_VALIDATION_SUM_TOO_SMALL"
                && issue.context["group"] == "category=b")
    );
}

const FRAGMENTS: &str = r#"
[[structs]]
name="Stats"
[[structs.fields]]
name="max"
type="int"
[[structs.fields.validators]]
kind="range"
min=1
allow_empty=false
[[structs.fields]]
name="min"
type="int"
[[tables]]
name="items"
primary_index="by_id"
polymorphic=true
sources=[{provider="csv",path="items.csv",fragments=["equipment","upgrade"]},{provider="csv",path="stack.csv",fragments=["stack"]}]
[[tables.indexes]]
name="by_id"
fields=["id"]
unique=true
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fragments]]
name="equipment"
type="Stats"
[[tables.fragments]]
name="stack"
[[tables.fragments.fields]]
name="count"
type="int"
[[tables.fragments.fields.validators]]
kind="range"
min=1
allow_empty=false
[[tables.fragments]]
name="upgrade"
[[tables.fragments.fields]]
name="material"
type="int"
"#;

fn fragment_report(extra: &str, active: &[&str], material: &str) -> ValidationReport {
    let model = MetaModel::from_toml_str(&format!("{FRAGMENTS}{extra}")).unwrap();
    let linked = model.link().unwrap();
    let mut row = BTreeMap::from([
        ("id".into(), "1".into()),
        ("upgrade.material".into(), material.into()),
    ]);
    if active.contains(&"equipment") {
        row.insert("equipment.min".into(), "2".into());
        row.insert("equipment.max".into(), "0".into());
    }
    if active.contains(&"stack") {
        row.insert("stack.count".into(), "3".into());
    }
    let table = DataTable::new_with_sources(
        "items",
        vec![
            row,
            BTreeMap::from([
                ("id".into(), "2".into()),
                ("stack.count".into(), "0".into()),
            ]),
        ],
        vec![
            fragment_row_source(3, active),
            fragment_row_source(4, &["stack"]),
        ],
    )
    .unwrap();
    validation_report_error(validate_data_set_for_target(
        &linked,
        &TargetTags::new(["client"]),
        &DataSet::new(vec![table]),
    ))
}

#[test]
fn fragment_fields_compare_and_skip_inactive_instances() {
    let report = fragment_report(
        r#"
[[tables.validators]]
kind="compare"
left="equipment.min"
op="<="
right="equipment.max"
skip_if_either_empty=false
"#,
        &["equipment", "upgrade"],
        "2",
    );
    let mut fields = report
        .issues
        .iter()
        .map(|issue| issue.location.field.as_deref().unwrap())
        .collect::<Vec<_>>();
    fields.sort();
    assert_eq!(
        fields,
        [
            "equipment.max",
            "equipment.min,equipment.max",
            "stack.count"
        ]
    );
}

#[test]
fn fragment_dependencies_exclusions_and_conditional_references() {
    let rule = r#"
[[tables.fragments.fields.validators]]
kind="foreign_key"
target_table="items"
excludes=["equipment"]
target_when={field="id",equals=2}
[[tables.validators]]
kind="fragment_presence"
fragment="upgrade"
requires=["equipment"]
excludes=["stack"]
"#;
    for (active, id, dependency, reference) in [
        (vec!["upgrade"], "2", true, false),
        (vec!["upgrade", "stack", "equipment"], "1", true, true),
        (vec!["upgrade", "equipment"], "99", false, true),
        (vec!["upgrade", "equipment"], "2", false, false),
        (vec!["upgrade"], "1", true, true),
    ] {
        let report = fragment_report(rule, &active, id);
        let has = |code: &str| report.issues.iter().any(|i| i.code == code);
        assert_eq!(has(CF_VALIDATION_FRAGMENT), dependency, "{report:?}");
        assert_eq!(has(CF_VALIDATION_FOREIGN_KEY), reference, "{report:?}");
    }
    let report = fragment_report("foreign_key={target_table='items'}", &["upgrade"], "999");
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.code == CF_VALIDATION_FOREIGN_KEY
                && i.location.field.as_deref() == Some("upgrade.material"))
    );
}

#[test]
fn integer_arithmetic_checks_u32_boundary_and_intermediate_overflow() {
    let schema = format!(
        r#"{TABLE}
[[tables.validators]]
kind="arithmetic"
fields=["level","level"]
op="product"
add_field="level"
min=0
max=4294967295
"#
    );
    let report = evaluate(&schema, &[&[("level", "65535")], &[("level", "65536")]]);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].code, CF_VALIDATION_ARITHMETIC);
    assert_eq!(
        report.issues[0].current_value.as_deref(),
        Some("4295032832")
    );
    let report = evaluate(
        &schema.replace("[\"level\",\"level\"]", "[\"level\",\"level\",\"level\"]"),
        &[&[("level", "9223372036854775807")]],
    );
    assert_eq!(
        report.issues[0].current_value.as_deref(),
        Some("integer overflow")
    );
}

#[test]
fn fragment_validators_skip_hidden_fields_and_hidden_fragments() {
    let model = MetaModel::from_toml_str(
        &FRAGMENTS
            .replace(
                "name=\"equipment\"",
                "name=\"equipment\"\nexport_when={any=['server']}",
            )
            .replace(
                "name=\"count\"",
                "name=\"count\"\nexport_when={any=['server']}",
            ),
    )
    .unwrap();
    let linked = model.link().unwrap();
    let table = DataTable::new_with_sources(
        "items",
        vec![
            BTreeMap::from([("id".into(), "1".into())]),
            BTreeMap::from([
                ("id".into(), "2".into()),
                ("stack.count".into(), "0".into()),
            ]),
        ],
        vec![
            fragment_row_source(1, &["equipment"]),
            fragment_row_source(2, &["stack"]),
        ],
    )
    .unwrap();
    let data = DataSet::new(vec![table]);
    validate_data_set_for_target(&linked, &TargetTags::new(["client"]), &data).unwrap();
    let report = validation_report_error(validate_data_set_for_target(
        &linked,
        &TargetTags::new(["server"]),
        &data,
    ));
    assert_eq!(report.issues.len(), 2, "{report:?}");
}

#[test]
fn fragment_rules_reject_invalid_declarations_before_loading_data() {
    for extra in [
        "[[tables.validators]]\nkind='fragment_presence'\nfragment='upgrade'\nrequires=['stack']\nexcludes=['stack']",
        "[[tables.validators]]\nkind='fragment_presence'\nfragment='upgrade'\nrequires=['unknown']",
        "[[tables.validators]]\nkind='compare'\nleft='equipment.bad'\nright='equipment.max'\nop='<='",
        "[[tables.validators]]\nkind='arithmetic'\nfields=['id','equipment.max']\nmax=1\nmin=2",
        "foreign_key={target_table='items',target_index='unknown'}",
        "[[tables.fragments.fields.validators]]\nkind='foreign_key'\ntarget_table='items'\ntarget_when={field='missing',equals=1}",
    ] {
        let model = MetaModel::from_toml_str(&format!("{FRAGMENTS}{extra}")).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{extra}"
        );
    }
}

#[test]
fn arithmetic_accepts_exact_u32_limit_and_rejects_one_more() {
    let schema = format!(
        r#"{TABLE}
[[tables.validators]]
kind="arithmetic"
fields=["level","level","level"]
op="difference"
min=0
max=4294967295
"#
    );
    let report = evaluate(
        &schema,
        &[&[("level", "-4294967295")], &[("level", "-4294967296")]],
    );
    assert_eq!(report.issues.len(), 1);
    assert_eq!(
        report.issues[0].current_value.as_deref(),
        Some("4294967296")
    );
}

#[test]
fn collection_rules_preserve_indices_groups_and_templates() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields]]
name="prices"
type="int[]"
[[tables.validators]]
kind="compare"
mode="pairwise"
left="prices"
right="ids"
op="<="
report={{title="第 {{index}} 项",explanation="{{left_value}} > {{right_value}}",hint="核对 {{index}}"}}
[[tables.validators]]
kind="same_length"
fields=["ids","prices"]
report={{hint="数量 {{lengths}}"}}
[[tables.validators]]
kind="list_contains"
field="ids"
value_field="level"
expected=false
[[tables.validators]]
kind="unique_across_lists"
field="ids"
group_by=["level"]
empty_as_default=true
"#
    );
    let r = evaluate(
        &schema,
        &[
            &[("ids", "[1,5]"), ("prices", "[1,6]"), ("level", "5")],
            &[("ids", "[1,1]"), ("prices", "[9]"), ("level", "5")],
            &[("ids", "[1]"), ("prices", "[1]"), ("level", "6")],
            &[
                ("ids", "[1]"),
                ("prices", "[2]"),
                ("level", "5"),
                ("hide", "client"),
            ],
            &[("ids", "[]"), ("prices", "[]"), ("level", "6")],
            &[("ids", "[]"), ("prices", "[]"), ("level", "6")],
        ],
    );
    assert_eq!(r.issues.len(), 5, "{r:#?}");
    let get = |code: &str| r.issues.iter().find(|i| i.code == code).unwrap();
    let pair = get("CF_VALIDATION_COMPARE_FAILED");
    assert_eq!(pair.context["report.title"], "第 2 项");
    assert_eq!(pair.explanation.as_deref(), Some("6 > 5"));
    assert_eq!(
        get(CF_VALIDATION_SAME_LENGTH).hint.as_deref(),
        Some("数量 ids=2, prices=1")
    );
    assert_eq!(get(CF_VALIDATION_LIST_CONTAINS).context["index"], "2");
    let across = get(CF_VALIDATION_UNIQUE_ACROSS_LISTS);
    assert_eq!(across.related_locations[0].row_index, Some(0));
}

#[test]
fn collection_config_and_report_slots_are_checked_at_compile_time() {
    for config in [
        r#"kind="same_length"
fields=["ids","ids"]"#,
        r#"kind="list_contains"
field="ids"
value_field="flag""#,
        r#"kind="compare"
mode="pairwise"
left="ids"
right="ids"
op="=="
skip_if_either_empty=true"#,
        r#"kind="unique_across_lists"
field="ids"
group_by=[]"#,
        r#"kind="continuous"
field="level"
report={hint="{index}"}"#,
        r#"kind="continuous"
field="level"
report={title="{table"}"#,
    ] {
        let model =
            MetaModel::from_toml_str(&format!("{TABLE}\n[[tables.validators]]\n{config}")).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{config}"
        );
    }
}

#[test]
fn collection_empty_membership_and_partial_report_fallback() {
    let schema = format!(
        r#"{TABLE}
[[tables.validators]]
kind="list_contains"
field="ids"
value_field="level"
report={{title="缺少 {{element}}",hint="第 {{index}} 项"}}
[[tables.validators]]
kind="unique_across_lists"
field="ids"
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("level", "0"), ("ids", "[]")],
            &[("level", "1"), ("ids", "[1,1]")],
            &[("level", "1"), ("ids", "[1]"), ("hide", "client")],
        ],
    );
    assert_eq!(report.issues.len(), 1, "{report:?}");
    let issue = &report.issues[0];
    assert_eq!(issue.context["report.title"], "缺少 0");
    assert!(issue.hint.as_deref().is_none_or(|s| !s.contains("{index}")));
}

#[test]
fn pairwise_length_error_cannot_be_hidden_by_a_warning() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields]]
name="costs"
type="int[]"
[[tables.validators]]
kind="same_length"
fields=["ids","costs"]
severity="warning"
[[tables.validators]]
kind="compare"
mode="pairwise"
left="costs"
op="<"
right="ids"
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("ids", "[1,2]"), ("costs", "[5]")],
            &[("ids", "[]"), ("costs", "[]")],
        ],
    );
    assert_eq!(report.issues.len(), 2, "{report:?}");
    assert!(report.has_error());
    assert!(
        report
            .issues
            .iter()
            .all(|i| i.code == CF_VALIDATION_SAME_LENGTH)
    );
}

#[test]
fn set_relations_keep_first_occurrences_and_allow_empty_sets() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields]]
name="allowed"
type="int[]"
[[tables.validators]]
kind="compare"
mode="set"
op="subset"
left="ids"
right="allowed"
report={{hint="缺少 {{conflicts}}"}}
[[tables.validators]]
kind="compare"
mode="set"
op="disjoint"
left="ids"
right="allowed"
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("ids", "[4,3,3,1,2]"), ("allowed", "[2,4,4]")],
            &[("ids", "[]"), ("allowed", "[]")],
            &[("ids", "[]"), ("allowed", "[1]")],
        ],
    );
    assert_eq!(report.issues.len(), 2, "{report:#?}");
    let subset = report
        .issues
        .iter()
        .find(|i| i.context["op"] == "subset")
        .unwrap();
    assert_eq!(subset.hint.as_deref(), Some("缺少 3, 1"));
    assert_eq!(subset.location.field.as_deref(), Some("ids[1]"));
    let both = report
        .issues
        .iter()
        .find(|i| i.context["op"] == "disjoint")
        .unwrap();
    assert_eq!(both.context["conflicts"], "4, 2");
    assert_eq!(both.related_locations.len(), 3);
}

#[test]
fn count_includes_zero_matches_excludes_filtered_and_handles_unknown() {
    let schema = format!(
        r#"{TABLE}
[[tables.validators]]
kind="group_count"
group_by=["level"]
when={{field="flag",equals=true}}
min=1
max=1
report={{title="默认装备 {{group}}"}}
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("level", "1"), ("flag", "false")],
            &[("level", "1"), ("flag", "true"), ("hide", "client")],
            &[("level", "2"), ("flag", "true")],
            &[("level", "2"), ("flag", "true")],
            &[("level", "3"), ("flag", "bad")],
        ],
    );
    let issues: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.code == CF_VALIDATION_GROUP_COUNT)
        .collect();
    assert_eq!(issues.len(), 2, "{report:#?}");
    assert_eq!(issues[0].current_value.as_deref(), Some("0"));
    assert_eq!(issues[1].location.row_index, Some(3));
    assert_eq!(issues[1].related_locations[0].row_index, Some(2));
    assert!(issues[0].context["report.title"].contains("level"));
    let empty = evaluate(&schema.replace("group_by=[\"level\"]", ""), &[]);
    assert!(
        empty
            .issues
            .iter()
            .any(|i| i.code == CF_VALIDATION_GROUP_COUNT),
        "{empty:?}"
    );
}

#[test]
fn range_position_uses_order_keys_and_skips_ambiguous_groups() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields]]
name="exp"
type="int"
[[tables.fields.validators]]
kind="range"
min=1
position={{group_by=["flag"],order_by="level",select="not_last"}}
report={{hint="等级 {{order_value}}"}}
[[tables.fields.validators]]
kind="range"
max=10
position={{group_by=["flag"],order_by="level",select="first"}}
"#
    );
    let report = evaluate(
        &schema,
        &[
            &[("level", "3"), ("flag", "true"), ("exp", "0")],
            &[("level", "1"), ("flag", "true"), ("exp", "11")],
            &[("level", "2"), ("flag", "true"), ("exp", "0")],
            &[
                ("level", "4"),
                ("flag", "true"),
                ("exp", "5"),
                ("hide", "client"),
            ],
            &[("level", "1"), ("flag", "false"), ("exp", "0")],
            &[("level", "1"), ("flag", "false"), ("exp", "20")],
        ],
    );
    assert_eq!(report.issues.len(), 3, "{report:#?}");
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|i| i.code == CF_VALIDATION_POSITION_DUPLICATE)
            .count(),
        1
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.hint.as_deref() == Some("等级 2"))
    );
    for (select, expected) in [("first", 1), ("last", 1), ("not_first", 0), ("not_last", 0)] {
        let single = schema
            .split("max=10")
            .next()
            .unwrap()
            .rsplit_once("[[tables.fields.validators]]")
            .unwrap()
            .0
            .replace("not_last", select);
        assert_eq!(
            evaluate(
                &single,
                &[&[("flag", "true"), ("level", "1"), ("exp", "0")]]
            )
            .issues
            .len(),
            expected
        );
    }
}

#[test]
fn grouped_edges_compare_only_existing_pairs_and_require_reverse_edges() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields]]
name="priority"
type="int"
[[tables.validators]]
kind="symmetric_relation"
group_by=["flag"]
key="level"
field="ids"
missing="ignore"
report={{hint="补齐 {{target_key}} 到 {{source_key}}"}}
[[tables.validators]]
kind="cross_table_compare"
edges={{group_by=["flag"],key="level",field="ids",missing="ignore"}}
left="priority"
right="priority"
op="!="
"#
    );
    let rows: &[&[(&str, &str)]] = &[
        &[
            ("flag", "true"),
            ("level", "1"),
            ("ids", "[2,2,9]"),
            ("priority", "3"),
        ],
        &[
            ("flag", "true"),
            ("level", "2"),
            ("ids", "[1]"),
            ("priority", "3"),
        ],
        &[
            ("flag", "true"),
            ("level", "3"),
            ("ids", "[]"),
            ("priority", "3"),
        ],
        &[
            ("flag", "false"),
            ("level", "1"),
            ("ids", "[2]"),
            ("priority", "4"),
        ],
        &[
            ("flag", "false"),
            ("level", "2"),
            ("ids", "[]"),
            ("priority", "5"),
        ],
    ];
    let report = evaluate(&schema, rows);
    assert_eq!(report.issues.len(), 2, "{report:#?}");
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.hint.as_deref() == Some("补齐 2 到 1"))
    );
    let cmp = report
        .issues
        .iter()
        .find(|i| i.code == CF_VALIDATION_CROSS_TABLE_COMPARE)
        .unwrap();
    assert_eq!(cmp.related_locations[0].row_index, Some(1));
    assert_eq!(
        evaluate(&schema.replace("ignore", "error"), rows)
            .issues
            .len(),
        3
    );
}

#[test]
fn dispatched_reference_checks_only_selected_table_and_branch_predicate() {
    let schema = r#"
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
name="kind"
type="string"
required=true
[[tables.fields]]
name="reward"
type="int"
[[tables.fields.validators]]
kind="foreign_key"
discriminator="kind"
cases=[{value="A",target_table="items",target_when={field="id",equals=1}},{value="B",target_table="items"}]
report={hint="{discriminator} → {target_table}"}
"#;
    let r = evaluate(
        schema,
        &[
            &[("id", "1"), ("kind", "A"), ("reward", "2")],
            &[("id", "2"), ("kind", "B"), ("reward", "2")],
            &[("id", "3"), ("kind", "C"), ("reward", "2")],
            &[("id", "4"), ("kind", "C")],
        ],
    );
    assert_eq!(r.issues.len(), 2, "{r:#?}");
    assert_eq!(r.issues[0].hint.as_deref(), Some("A → items"));
    assert_eq!(r.issues[1].location.field.as_deref(), Some("kind"));
}

#[test]
fn p1_bad_parameters_fail_during_compilation() {
    for rule in [
        "kind='group_count'\nmin=3\nmax=2",
        "kind='group_count'\ngroup_by=[]\nmin=1",
        "kind='symmetric_relation'\nkey='flag'\nfield='ids'",
        "kind='compare'\nmode='set'\nop='=='\nleft='ids'\nright='ids'",
        "kind='cross_table_compare'\nrelation='item'\nedges={key='level',field='ids'}\nleft='level'\nright='level'\nop='!='",
    ] {
        let model =
            MetaModel::from_toml_str(&format!("{TABLE}\n[[tables.validators]]\n{rule}")).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{rule}"
        );
    }
}

#[test]
fn shared_index_reports_strongest_severity_independent_of_declaration_order() {
    let schema = format!(
        r#"{TABLE}
[[tables.fields]]
name="exp"
type="int"
[[tables.fields.validators]]
kind="range"
severity="warning"
min=1
position={{order_by="level",select="first"}}
[[tables.fields.validators]]
kind="range"
name="last_check"
min=1
position={{order_by="level",select="last"}}
report={{hint="重复等级 {{order_value}}"}}
[[tables.validators]]
kind="symmetric_relation"
severity="warning"
key="level"
field="ids"
[[tables.validators]]
kind="cross_table_compare"
edges={{key="level",field="ids"}}
left="exp"
op="!="
right="exp"
"#
    );
    let r = evaluate(
        &schema,
        &[
            &[("level", "1"), ("ids", "[2]"), ("exp", "1")],
            &[("level", "1"), ("ids", "[]"), ("exp", "2")],
            &[("level", "3"), ("ids", "[1,9]"), ("exp", "3")],
        ],
    );
    assert_eq!(r.issues.len(), 3, "{r:#?}");
    assert!(
        r.issues
            .iter()
            .all(|i| i.severity == ValidationSeverity::Error)
    );
    assert!(
        r.issues
            .iter()
            .any(|i| i.validator == "last_check" && i.hint.as_deref() == Some("重复等级 1"))
    );
}

#[test]
fn invalid_position_and_branch_declarations_are_rejected() {
    for rule in [
        "kind='range'\nmin=1\nposition={select='first',order_by='flag'}",
        "kind='range'\nmin=1\nposition={select='middle',order_by='level'}",
        "kind='foreign_key'\ndiscriminator='level'\ncases=[]",
        "kind='foreign_key'\ndiscriminator='level'\ncases=[{value=1,target_table='items'},{value=1,target_table='items'}]",
        "kind='foreign_key'\ndiscriminator='level'\ncases=[{value='1',target_table='items'}]",
        "kind='foreign_key'\ndiscriminator='level'\ntarget_table='items'\ncases=[{value=1,target_table='items'}]",
    ] {
        let schema = format!(
            r#"
[[tables]]
name="items"
sources = [{{ path = "items.csv" }}]
primary_index="pk"
[[tables.indexes]]
name="pk"
fields=["level"]
unique=true
[[tables.fields]]
name="level"
type="int"
required=true
[[tables.fields]]
name="flag"
type="bool"
[[tables.fields]]
name="amount"
type="int"
[[tables.fields.validators]]
{rule}
"#
        );
        let model = MetaModel::from_toml_str(&schema).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{rule}"
        );
    }
}

#[test]
fn count_reports_proven_gaps_even_when_a_group_key_is_invalid() {
    let schema = format!(
        r#"{TABLE}
[[tables.validators]]
kind="group_count"
group_by=["level"]
when={{any=[{{field="flag",equals=true}},{{field="level",equals=3}}]}}
min=2
"#
    );
    let r = evaluate(
        &schema,
        &[
            &[("level", "1"), ("flag", "false")],
            &[("level", "2"), ("flag", "true")],
            &[("level", "3"), ("flag", "bad")],
            &[("level", "bad"), ("flag", "true")],
        ],
    );
    let counts: Vec<_> = r
        .issues
        .iter()
        .filter(|i| i.code == CF_VALIDATION_GROUP_COUNT)
        .collect();
    assert_eq!(counts.len(), 1, "{r:#?}");
    assert_eq!(counts[0].location.row_index, Some(0));
}
const COST_LIST: &str = r#"[[structs]]
name="Cost"
[[structs.fields]]
name="kind"
type="string"
required=true
[[structs.fields]]
name="item"
type="int"
required=true
[[structs.fields.validators]]
kind="foreign_key"
discriminator="kind"
cases=[{value="Item",target_table="items"}]
[[structs.fields]]
name="amount"
type="int"
default=1
[[structs.fields.validators]]
kind="range"
min=1
report={hint="修正 {field} 的数量 {actual}"}
[[structs.fields]]
name="server"
type="string"
export=false
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="pk"
[[tables.indexes]]
name="pk"
fields=["id"]
unique=true
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="costs"
type="Cost[]"
[[tables.fields.validators]]
kind="list_length"
max=2"#;
#[test]
fn struct_list_validators_address_each_element_in_both_layouts() {
    for row in [
        vec![
            ("id", "1"),
            (
                "costs",
                r#"[{"kind":"Item","item":1},{"kind":"Item","item":9,"amount":0}]"#,
            ),
        ],
        vec![
            ("id", "1"),
            ("costs[0].kind", "Item"),
            ("costs[0].item", "1"),
            ("costs[1].kind", "Item"),
            ("costs[1].item", "9"),
            ("costs[1].amount", "0"),
        ],
    ] {
        let r = evaluate(COST_LIST, &[&row]);
        assert_eq!(r.issues.len(), 2, "{r:#?}");
        assert!(
            r.issues
                .iter()
                .any(|i| i.location.field.as_deref() == Some("costs[1].item")
                    && i.code == CF_VALIDATION_FOREIGN_KEY),
            "{r:?}"
        );
        assert!(
            r.issues
                .iter()
                .any(|i| i.location.field.as_deref() == Some("costs[1].amount")
                    && i.current_value.as_deref() == Some("0")),
            "{r:?}"
        );
    }
}
#[test]
fn struct_list_rejects_invalid_shapes_gaps_and_missing_members() {
    for row in [
        vec![("costs", "[null]")],
        vec![("costs", "[1]")],
        vec![("costs", "[{}]")],
        vec![("costs", r#"[{"kind":"Item","item":1,"oops":true}]"#)],
        vec![("costs[1].kind", "Item"), ("costs[1].item", "1")],
        vec![("costs", "[]"), ("costs[0].item", "1")],
        vec![("costs[0].bad", "1")],
    ] {
        let mut input = row.clone();
        input.push(("id", "1"));
        let report = evaluate(COST_LIST, &[&input]);
        assert!(report.has_error(), "{row:?}");
    }
}

#[test]
fn struct_list_nested_occurrences_use_relative_keys_and_do_not_share_values() {
    let schema = COST_LIST
        .replace("type=\"Cost[]\"", "type=\"Bundle\"")
        .replace(
            "[[tables]]",
            r#"[[structs]]
name="Bundle"
[[structs.fields]]
name="entries"
type="list<Cost>"
[[tables]]"#,
        )
        .replace(
            "[[tables.fields.validators]]\nkind=\"list_length\"\nmax=2",
            "",
        );
    for row in [
        vec![
            ("id", "1"),
            (
                "costs",
                r#"{"entries":[{"kind":"Item","item":1},{"kind":"Other","item":1,"amount":-1}]}"#,
            ),
        ],
        vec![
            ("id", "1"),
            ("costs.entries[0].kind", "Item"),
            ("costs.entries[0].item", "1"),
            ("costs.entries[1].kind", "Other"),
            ("costs.entries[1].item", "1"),
            ("costs.entries[1].amount", "-1"),
        ],
    ] {
        let r = evaluate(&schema, &[&row]);
        assert_eq!(r.issues.len(), 2, "{r:#?}");
        assert!(
            r.issues
                .iter()
                .any(|i| i.location.field.as_deref() == Some("costs.entries[1].kind")),
            "{r:#?}"
        );
        assert!(
            r.issues
                .iter()
                .any(|i| i.location.field.as_deref() == Some("costs.entries[1].amount")),
            "{r:#?}"
        );
    }
}

#[test]
fn struct_list_shorthand_reference_and_list_length_are_independent() {
    let schema=COST_LIST.replace("[[structs.fields.validators]]\nkind=\"foreign_key\"\ndiscriminator=\"kind\"\ncases=[{value=\"Item\",target_table=\"items\"}]","foreign_key={target_table='items'}");
    let r = evaluate(
        &schema,
        &[&[
            ("id", "1"),
            (
                "costs",
                r#"[{"kind":"Item","item":1},{"kind":"Item","item":1},{"kind":"Item","item":8}]"#,
            ),
        ]],
    );
    assert_eq!(r.issues.len(), 2, "{r:#?}");
    assert!(
        r.issues
            .iter()
            .any(|i| i.location.field.as_deref() == Some("costs[2].item"))
    );
    assert!(r.issues.iter().any(|i| i.code == CF_VALIDATION_LIST_LENGTH));
}

#[test]
fn struct_list_preserves_required_and_type_diagnostics_for_different_elements() {
    let report = evaluate(
        COST_LIST,
        &[&[
            ("id", "1"),
            (
                "costs",
                r#"[{"kind":"Item"},{"kind":"Item","item":"broken"}]"#,
            ),
        ]],
    );
    for path in ["costs[0].item", "costs[1].item"] {
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.location.field.as_deref() == Some(path)),
            "{report:#?}"
        );
    }
}

const REWARD_RULES: &str = include_str!("../../../tests/fixtures/reward_rules.toml");

#[test]
fn struct_list_rules_keep_indices_and_correlate_conditions() {
    let r = evaluate(
        REWARD_RULES,
        &[
            &[
                ("id", "1"),
                (
                    "rewards",
                    r#"[{"kind":"Gold","high":2},{"kind":"Item"},{"item":7,"high":5},{"item":7,"low":9,"high":3},{"kind":"Item","high":2}]"#,
                ),
            ],
            &[("id", "2"), ("rewards", r#"[{"item":7,"high":1}]"#)],
            &[("id", "3"), ("rewards", "[]")],
        ],
    );
    assert_eq!(r.issues.len(), 3, "{r:#?}");
    for (field, other, hint) in [
        (
            "rewards[3].item",
            Some("rewards[2].item"),
            "第 4 项重复，请检查 rewards[3].item 的值 7",
        ),
        (
            "rewards[3].low",
            Some("rewards[3].high"),
            "第 4 项请将 rewards[3].low 从 9 调低至 3 以内",
        ),
        ("rewards[4].item", None, "第 5 项请补填 rewards[4].item"),
    ] {
        let i = r
            .issues
            .iter()
            .find(|i| i.location.field.as_deref() == Some(field))
            .unwrap_or_else(|| panic!("{r:#?}"));
        assert_eq!(i.hint.as_deref(), Some(hint));
        assert_eq!(
            i.related_locations.first().and_then(|l| l.field.as_deref()),
            other
        );
    }
}

#[test]
fn struct_list_rules_reject_malformed_or_unrelated_members() {
    for schema in [
 REWARD_RULES.replace("by=\"item\"",""),
 REWARD_RULES.replace("by=\"item\"","by=\"missing\""),
 REWARD_RULES.replace("right=\"rewards[].high\"","right=\"id\""),
 REWARD_RULES.replace("rewards[].kind","id"),
 REWARD_RULES.replace("rewards[].kind","rewards[].kind[]"),
 REWARD_RULES.replace("rewards[].high","other[].high").replace("[[tables.validators]]\nkind=\"compare\"","[[tables.fields]]\nname=\"other\"\ntype=\"Reward[]\"\n[[tables.validators]]\nkind=\"compare\""),
 ]{
 let model=MetaModel::from_toml_str(&schema).unwrap();
 let linked=model.link().unwrap();
 assert!(CompiledValidationPlan::compile(&linked,&ValidatorRegistry::with_builtin_validators()).is_err(),"{schema}");
 }
}

#[test]
fn struct_list_rules_use_defaults_and_skip_hidden_members() {
    let schema = REWARD_RULES.replace("name=\"item\"", "name=\"item\"\nexport=false");
    let r = evaluate(
        &schema,
        &[&[
            ("id", "1"),
            (
                "rewards",
                r#"[{"kind":"Item","high":0},{"item":3},{"item":3}]"#,
            ),
        ]],
    );
    assert_eq!(r.issues.len(), 1, "{r:#?}");
    assert_eq!(
        r.issues[0].location.field.as_deref(),
        Some("rewards[0].low")
    );
    assert_eq!(r.issues[0].current_value.as_deref(), Some("1"));
}

const DROP_RULES: &str = include_str!("../../../tests/fixtures/drop_rules.toml");

#[test]
fn struct_list_tuple_equality_is_not_delimiter_based() {
    let schema = DROP_RULES.replacen("type=\"int\"", "type=\"string\"", 1);
    let r = evaluate(
        &schema,
        &[&[
            ("id", "1"),
            (
                "drops",
                r#"[{"item":"A, quality=B","quality":"C","weight":20},{"item":"A","quality":"B, quality=C","weight":30},{"item":"A","quality":"B, quality=C","weight":30},{"item":"A","weight":20}]"#,
            ),
        ]],
    );
    assert_eq!(r.issues.len(), 1, "{r:#?}");
    let issue = &r.issues[0];
    assert_eq!(issue.location.field.as_deref(), Some("drops[2].item"));
    assert_eq!(
        issue.related_locations[0].field.as_deref(),
        Some("drops[1].item")
    );
    assert_eq!(issue.related_locations.len(), 3);
}

#[test]
fn struct_list_sum_groups_nested_lists_and_distinguishes_empty_from_absent() {
    let schema = DROP_RULES
        .replace("\r\n", "\n")
        .replace(
            "[[tables]]",
            "[[structs]]\nname='Pool'\n[[structs.fields]]\nname='drops'\ntype='Drop[]'\n[[tables]]",
        )
        .replace(
            "name=\"drops\"\ntype=\"Drop[]\"",
            "name=\"pools\"\ntype=\"Pool[]\"",
        )
        .replace("drops[].weight", "pools[].drops[].weight");
    let schema = schema.replace(
        &schema[schema.find("[[tables.fields.validators]]").unwrap()
            ..schema.find("[[tables.validators]]").unwrap()],
        "",
    );
    let r = evaluate(
        &schema,
        &[&[
            ("id", "1"),
            (
                "pools",
                r#"[{"drops":[{"weight":100}]},{"drops":[{"weight":20},{"weight":50}]},{"drops":[]},{}]"#,
            ),
        ]],
    );
    assert_eq!(r.issues.len(), 2, "{r:#?}");
    for (field, total) in [("pools[1].drops", "70"), ("pools[2].drops", "0")] {
        assert!(
            r.issues
                .iter()
                .any(|i| i.location.field.as_deref() == Some(field)
                    && i.current_value.as_deref() == Some(total)),
            "{r:?}"
        );
    }
}

#[test]
fn struct_list_sum_handles_missing_float_tolerance_and_hidden_fields() {
    let schema = DROP_RULES
        .replace("\r\n", "\n")
        .replace(
            "name=\"weight\"\ntype=\"int\"",
            "name=\"weight\"\ntype=\"float\"",
        )
        .replace("equals=100", "min=99.9\nmax=100.1\nepsilon=0.01");
    let row = &[("id", "1"), ("drops", r#"[{"weight":100.105},{"item":7}]"#)][..];
    let r = evaluate(&schema, &[row]);
    assert_eq!(r.issues.len(), 1, "{r:#?}");
    assert_eq!(
        r.issues[0].location.field.as_deref(),
        Some("drops[1].weight")
    );
    assert!(
        evaluate(&format!("{schema}\nskip_empty=true"), &[row])
            .issues
            .is_empty()
    );
    let hidden = DROP_RULES
        .replace("name=\"weight\"", "name=\"weight\"\nexport=false")
        .replace("name=\"quality\"", "name=\"quality\"\nexport=false");
    assert!(
        evaluate(
            &hidden,
            &[&[
                ("id", "1"),
                (
                    "drops",
                    r#"[{"item":1,"quality":"A"},{"item":1,"quality":"A"}]"#
                )
            ]]
        )
        .issues
        .is_empty()
    );
}

#[test]
fn struct_list_sum_and_tuple_reject_invalid_declarations() {
    for schema in [
        DROP_RULES.replace("equals=100", "equals=100\ngroup_by=['id']"),
        DROP_RULES.replace("drops[].weight", "drops[].quality"),
        DROP_RULES.replace("[\"item\",\"quality\"]", "[]"),
        DROP_RULES.replace("[\"item\",\"quality\"]", "['item','item']"),
        DROP_RULES.replace("[\"item\",\"quality\"]", "['item','unknown']"),
    ] {
        let model = MetaModel::from_toml_str(&schema).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{schema}"
        );
    }
}

const COMPOSITE_NEEDS: &str = r#"[[structs]]
name="Requirement"
[[structs.fields]]
name="hero"
type="int"
[[structs.fields]]
name="rank"
type="int"
[[structs.fields]]
name="note"
type="string"
[[structs.foreign_keys]]
name="level"
fields=["hero","rank"]
target_table="items"
target_index="pair"
allow_empty=true
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="pair"
[[tables.fields]]
name="id"
type="int"
required=true
[[tables.fields]]
name="level"
type="int"
required=true
[[tables.fields]]
name="needs"
type="Requirement[]"
[[tables.indexes]]
name="pair"
fields=["id","level"]
unique=true"#;

#[test]
fn struct_list_composite_links_are_per_element_and_partial_keys_are_located() {
    for row in [
        vec![
            ("id", "1"),
            ("level", "10"),
            (
                "needs",
                r#"[{"hero":1,"rank":20},{"hero":2,"rank":10},{"note":"none"},{"rank":20},{"hero":1},{"hero":2,"rank":20}]"#,
            ),
        ],
        vec![
            ("id", "1"),
            ("level", "10"),
            ("needs[0].hero", "1"),
            ("needs[0].rank", "20"),
            ("needs[1].hero", "2"),
            ("needs[1].rank", "10"),
            ("needs[2].note", "none"),
            ("needs[3].rank", "20"),
            ("needs[4].hero", "1"),
            ("needs[5].hero", "2"),
            ("needs[5].rank", "20"),
        ],
    ] {
        let r = evaluate(COMPOSITE_NEEDS, &[&row, &[("id", "2"), ("level", "20")]]);
        assert_eq!(r.issues.len(), 4, "{r:#?}");
        for path in [
            "needs[0].hero",
            "needs[1].hero",
            "needs[3].hero",
            "needs[4].rank",
        ] {
            let issue = r
                .issues
                .iter()
                .find(|i| i.location.field.as_deref() == Some(path))
                .unwrap_or_else(|| panic!("{r:#?}"));
            assert_eq!(issue.code, CF_VALIDATION_FOREIGN_KEY);
            assert_eq!(issue.related_locations.len(), 1);
            assert!(issue.hint.as_deref().unwrap().contains("pair"));
        }
    }
}

#[test]
fn struct_list_composite_visibility_defaults_and_required_empty() {
    let row = &[
        ("id", "1"),
        ("level", "10"),
        ("needs", r#"[{"note":"none"}]"#),
    ][..];
    let strict = COMPOSITE_NEEDS.replace("allow_empty=true", "allow_empty=false");
    assert_eq!(evaluate(&strict, &[row]).issues.len(), 1);
    for schema in [
        strict.replace("name=\"rank\"", "name=\"rank\"\nexport=false"),
        strict.replace("allow_empty=false", "export=false"),
        strict.replace("allow_empty=false", "export_when={any=['server']}"),
    ] {
        assert!(evaluate(&schema, &[row]).issues.is_empty(), "{schema}");
    }
    let defaults = COMPOSITE_NEEDS.replace("name=\"rank\"", "name=\"rank\"\ndefault=10");
    let r = evaluate(
        &defaults,
        &[&[("id", "1"), ("level", "10"), ("needs", r#"[{"hero":1}]"#)]],
    );
    assert!(r.issues.is_empty(), "{r:#?}");
}

#[test]
fn struct_list_composite_meta_rejects_invalid_shapes() {
    for bad in [
        COMPOSITE_NEEDS.replace("[\"hero\",\"rank\"]", "['rank','rank']"),
        COMPOSITE_NEEDS.replace("[\"hero\",\"rank\"]", "['hero']"),
        COMPOSITE_NEEDS.replace("[\"hero\",\"rank\"]", "['hero','missing']"),
        COMPOSITE_NEEDS.replace("[\"hero\",\"rank\"]", "['hero','note']"),
        COMPOSITE_NEEDS.replace("target_index=\"pair\"", "target_index='missing'"),
        COMPOSITE_NEEDS.replacen("type=\"int\"", "type='int[]'", 1),
    ] {
        let err = MetaModel::from_toml_str(&bad)
            .expect_err("invalid struct key should fail while reading Meta");
        assert!(
            err.diagnostics()
                .iter()
                .any(|d| d.code == "CF_META_INVALID_FOREIGN_KEY_DECLARATION"),
            "{err}"
        );
    }
}

#[test]
fn nested_composite_member_validator_reuses_templates_and_default_index() {
    let schema=COMPOSITE_NEEDS
        .replace("\r\n","\n")
        .replace("[[structs.foreign_keys]]\nname=\"level\"\nfields=[\"hero\",\"rank\"]\ntarget_table=\"items\"\ntarget_index=\"pair\"\nallow_empty=true",
            "[[structs]]\nname='Group'\n[[structs.fields]]\nname='needs'\ntype='Requirement[]'")
        .replace("name=\"hero\"\ntype=\"int\"","name='hero'\ntype='int'\n[[structs.fields.validators]]\nkind='foreign_key'\nname='level'\nfields=['hero','rank']\ntarget_table='items'\nreport={hint='核对 {field} 的组合 {actual}'}")
        .replace("name=\"needs\"\ntype=\"Requirement[]\"","name='groups'\ntype='Group[]'");
    let r = evaluate(
        &schema,
        &[&[
            ("id", "1"),
            ("level", "10"),
            (
                "groups",
                r#"[{"needs":[{"hero":1,"rank":10}]},{"needs":[{"hero":1,"rank":11}]}]"#,
            ),
        ]],
    );
    assert_eq!(r.issues.len(), 1, "{r:#?}");
    assert_eq!(
        r.issues[0].hint.as_deref(),
        Some("核对 groups[1].needs[0].hero 的组合 1, 11"),
        "{r:#?}"
    );
}

fn dispatched_needs() -> String {
    COMPOSITE_NEEDS.replace("\r\n","\n")
        .replace("name=\"note\"","name=\"note\"\nrequired=true")
        .replace("target_table=\"items\"\ntarget_index=\"pair\"", "discriminator='note'\ncases=[{value='main',target_table='items'}, {value='reverse',target_table='items',target_index='reverse'}]")
        + "\n[[tables.indexes]]\nname='reverse'\nfields=['level','id']\nunique=true\n"
}

#[test]
fn composite_dispatch_selects_one_index_and_reports_partial_keys() {
    let schema = dispatched_needs();
    let (members, rest) = schema.split_once("[[structs.foreign_keys]]").unwrap();
    let (rule, tables) = rest.split_once("[[tables]]").unwrap();
    let validator=members.replace("[[structs.fields]]\nname=\"rank\"", &format!("[[structs.fields.validators]]\nkind='foreign_key'\n{rule}\nreport={{hint='核对 {{field}}'}}\n[[structs.fields]]\nname=\"rank\""))+"[[tables]]"+tables;
    for s in [&schema, &validator] {
        let r = evaluate(
            s,
            &[&[
                ("id", "1"),
                ("level", "10"),
                (
                    "needs",
                    r#"[
          {"note":"main","hero":1,"rank":10},
          {"note":"reverse","hero":10,"rank":1},
          {"note":"main"},
          {"note":"reverse","hero":1,"rank":10},
          {"note":"main","rank":10},
          {"note":"main","hero":1},
          {"note":"unknown","hero":1,"rank":10}]"#,
                ),
            ]],
        );
        assert_eq!(r.issues.len(), 4, "{r:#?}");
        for path in [
            "needs[3].hero",
            "needs[4].hero",
            "needs[5].rank",
            "needs[6].note",
        ] {
            assert!(
                r.issues
                    .iter()
                    .any(|i| i.location.field.as_deref() == Some(path)),
                "{r:#?}"
            );
        }
        if s == &validator {
            assert!(
                r.issues
                    .iter()
                    .any(|i| i.hint.as_deref() == Some("核对 needs[3].hero")),
                "{r:#?}"
            );
        }
    }
}

#[test]
fn composite_dispatch_checks_even_unused_branches() {
    let schema = dispatched_needs();
    for bad in [
        schema.replace("value='reverse'", "value='main'"),
        schema.replace("value='reverse'", "value=2"),
        schema.replace("target_index='reverse'", "target_index='absent'"),
        schema.replace("fields=['level','id']", "fields=['id']"),
        schema.replace("discriminator=", "target_table='items'\ndiscriminator="),
    ] {
        let err = MetaModel::from_toml_str(&bad).unwrap_err();
        assert!(
            err.diagnostics()
                .iter()
                .any(|d| d.code == "CF_META_INVALID_FOREIGN_KEY_DECLARATION"),
            "{err}"
        );
    }
}

const POOL_COUNTS: &str = include_str!("../../../tests/fixtures/pool_counts.toml");

fn pool_report(
    schema: &str,
    parents: &[(&str, &str, &str, &str)],
    details: &[(&str, &str, &str, &str)],
) -> ValidationReport {
    let model = MetaModel::from_toml_str(schema).unwrap();
    let linked = model.link().unwrap();
    let data = DataSet::new(vec![
        DataTable::new(
            "pools",
            parents
                .iter()
                .map(|&(id, region, pool, enabled)| {
                    [
                        ("id", id),
                        ("region", region),
                        ("pool", pool),
                        ("enabled", enabled),
                    ]
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .into_iter()
                    .collect::<crate::data::DataRow>()
                })
                .collect(),
        ),
        DataTable::new(
            "entries",
            details
                .iter()
                .map(|&(area, pool, active, hide)| {
                    [
                        ("area", area),
                        ("pool_id", pool),
                        ("active", active),
                        ("hide", hide),
                    ]
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .into_iter()
                    .collect::<crate::data::DataRow>()
                })
                .collect(),
        ),
    ]);
    match validate_data_set_for_target_with_report(&linked, &TargetTags::new(["client"]), &data) {
        Ok(report) => report,
        Err(error) => validation_report_error::<()>(Err(error)),
    }
}

#[test]
fn pool_counts_seed_empty_groups_and_distinguish_index_from_primary_key() {
    let parents = [
        ("7", "1", "2", "true"),
        ("8", "2", "2", "true"),
        ("9", "3", "2", "false"),
    ];
    let empty = pool_report(POOL_COUNTS, &parents, &[]);
    assert_eq!(empty.issues.len(), 2, "{empty:#?}");
    let i = &empty.issues[1];
    assert_eq!(i.record_key.as_deref(), Some("id=8"));
    assert_eq!(i.context["report.title"], "owner_pool region=2,pool=2");
    assert_eq!(i.location.field.as_deref(), Some("region"));
    assert!(i.related_locations.is_empty());
    let r = pool_report(
        POOL_COUNTS,
        &parents,
        &[
            ("1", "2", "true", ""),
            ("2", "2", "true", "client"),
            ("2", "2", "false", ""),
        ],
    );
    assert_eq!(r.issues.len(), 1, "{r:#?}");
    assert_eq!(r.issues[0].related_locations[0].row_index, Some(2));
    assert_eq!(
        r.issues[0].hint.as_deref(),
        Some("核对 pools → entries，实际 0，要求 1 条")
    );
}

#[test]
fn pool_counts_reject_invalid_bindings_and_template_scopes() {
    for schema in [
        POOL_COUNTS.replace("relation=\"owner_pool\"", "relation='missing'"),
        POOL_COUNTS.replace("min=1", "group_by=['area']\nmin=1"),
        POOL_COUNTS.replace("relation=\"owner_pool\"", ""),
        POOL_COUNTS.replace("field=\"enabled\"", "field='active'"),
        POOL_COUNTS
            .lines()
            .filter(|l| !l.starts_with("relation=") && !l.starts_with("parent_when="))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        let model = MetaModel::from_toml_str(&schema).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{schema}"
        );
    }
}

#[test]
fn pool_counts_ignore_ambiguous_keys_and_only_report_proven_failures() {
    let parents = [("7", "1", "2", "true")];
    let count = |r: ValidationReport| {
        r.issues
            .into_iter()
            .filter(|i| i.code == CF_VALIDATION_GROUP_COUNT)
            .count()
    };
    assert_eq!(
        count(pool_report(
            POOL_COUNTS,
            &[parents[0], ("8", "1", "2", "false")],
            &[]
        )),
        0
    );
    for row in [("1", "2", "bad", ""), ("bad", "2", "true", "")] {
        assert_eq!(count(pool_report(POOL_COUNTS, &parents, &[row])), 0);
        let strict = POOL_COUNTS
            .replace("min=1", "min=2")
            .replace("max=1", "max=2");
        assert_eq!(count(pool_report(&strict, &parents, &[row])), 1);
    }
    let none = POOL_COUNTS
        .replace("min=1", "min=0")
        .replace("max=1", "max=0");
    let r = pool_report(&none, &parents, &[("1", "2", "true", "")]);
    assert_eq!(r.issues.len(), 1, "{r:#?}");
    assert_eq!(r.issues[0].location.table.as_deref(), Some("entries"));
    assert_eq!(r.issues[0].related_locations.len(), 1);
    assert_eq!(
        r.issues[0].related_locations[0].table.as_deref(),
        Some("pools")
    );
}

#[test]
fn pool_counts_accept_field_shorthand_and_guard_visibility() {
    let schema=POOL_COUNTS.replace("\r\n","\n").replace("[[tables.foreign_keys]]\nname=\"owner_pool\"\nfields=[\"area\",\"pool_id\"]\ntarget_table=\"pools\"\ntarget_index=\"by_region\"","")
    .replace("name=\"pool_id\"","name='pool_id'\nforeign_key={name='owner_pool',target_table='pools'}");
    let parents = [("7", "1", "2", "true")];
    let r = pool_report(&schema, &parents, &[("1", "7", "true", "")]);
    assert!(r.issues.is_empty(), "{r:#?}");
    let hidden = schema.replace("name=\"enabled\"", "name='enabled'\nexport=false");
    let r = pool_report(&hidden, &parents, &[]);
    assert!(
        r.issues
            .iter()
            .any(|i| i.code == CF_VALIDATION_INVALID_CONFIG),
        "{r:#?}"
    );
    let disabled = hidden.replace("min=1", "export_when={any=['server']}\nmin=1");
    let r = pool_report(&disabled, &parents, &[]);
    assert!(r.issues.is_empty(), "{r:#?}");
}

#[test]
fn pool_counts_partial_invalid_key_cannot_mask_unrelated_parent() {
    let report = pool_report(
        POOL_COUNTS,
        &[("7", "1", "2", "true"), ("8", "2", "2", "true")],
        &[("1", "bad", "true", "")],
    );
    let groups: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.code == CF_VALIDATION_GROUP_COUNT)
        .map(|i| i.context["group"].as_str())
        .collect();
    assert_eq!(groups, ["region=2,pool=2"], "{report:#?}");
}

const GROWTH: &str = include_str!("../../../tests/fixtures/growth_coverage.toml");
fn growth_report(
    schema: &str,
    styles: &[(&str, &str, &str)],
    levels: &[(&str, &str)],
) -> ValidationReport {
    let model = MetaModel::from_toml_str(schema).unwrap();
    let linked = model.link().unwrap();
    let data = DataSet::new(vec![
        DataTable::new(
            "class_styles",
            styles
                .iter()
                .map(|&(style, lo, hi)| {
                    [
                        ("id", style),
                        ("class_id", "1"),
                        ("style_id", style),
                        ("enabled", "true"),
                        ("min_level", lo),
                        ("max_level", hi),
                    ]
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .into_iter()
                    .collect::<crate::data::DataRow>()
                })
                .collect(),
        ),
        DataTable::new(
            "growth",
            levels
                .iter()
                .map(|&(style, level)| {
                    [("profession", "1"), ("style", style), ("level", level)]
                        .map(|(k, v)| (k.to_owned(), v.to_owned()))
                        .into_iter()
                        .collect::<crate::data::DataRow>()
                })
                .collect(),
        ),
    ]);
    match validate_data_set_for_target_with_report(&linked, &TargetTags::new(["client"]), &data) {
        Ok(report) => report,
        Err(error) => validation_report_error::<()>(Err(error)),
    }
}

#[test]
fn growth_coverage_keeps_parent_groups_separate_and_sorts_detail_values() {
    let r = growth_report(
        GROWTH,
        &[("1", "2", "3"), ("2", "1", "5"), ("3", "1", "1")],
        &[("1", "3"), ("2", "4"), ("1", "2"), ("2", "1")],
    );
    assert_eq!(r.issues.len(), 3, "{r:#?}");
    let gap = r
        .issues
        .iter()
        .find(|i| i.current_value.as_deref() == Some("缺少 2–3"))
        .unwrap();
    assert_eq!(gap.location.row_index, Some(1));
    assert_eq!(gap.related_locations[0].row_index, Some(3));
    assert_eq!(
        gap.related_locations[1].table.as_deref(),
        Some("class_styles")
    );
    assert!(
        r.issues
            .iter()
            .any(|i| i.current_value.as_deref() == Some("缺少 5"))
    );
    let empty = r
        .issues
        .iter()
        .find(|i| i.current_value.as_deref() == Some("整组缺失"))
        .unwrap();
    assert_eq!(empty.record_key.as_deref(), Some("id=3"));
    assert_eq!(
        empty.context["report.title"],
        "progression class_id=1,style_id=3"
    );
    assert!(empty.related_locations.is_empty());
}

#[test]
fn growth_coverage_duplicates_and_invalid_slots_do_not_fill_gaps() {
    let schema = GROWTH.replace("step = 1", "step = 2");
    let r = growth_report(
        &schema,
        &[("1", "1", "9")],
        &[
            ("1", "3"),
            ("1", "3"),
            ("1", "3"),
            ("1", "4"),
            ("1", "10"),
            ("1", "9"),
        ],
    );
    let values: Vec<_> = r
        .issues
        .iter()
        .map(|i| i.current_value.as_deref().unwrap())
        .collect();
    for v in ["缺少 1", "重复 3", "步长错位 4", "越界 10", "缺少 5–7"] {
        assert!(values.contains(&v), "{r:#?}");
    }
    assert_eq!(values.len(), 6);
    for i in r
        .issues
        .iter()
        .filter(|i| i.current_value.as_deref() == Some("重复 3"))
    {
        assert_eq!(i.related_locations[0].row_index, Some(0));
    }
}

#[test]
fn growth_coverage_mixed_and_extreme_bounds() {
    let fixed_start = GROWTH.replace("start_field = \"min_level\"", "start = 1");
    for s in [
        &fixed_start,
        &GROWTH.replace("end_field = \"max_level\"", "end = 1"),
        &fixed_start.replace("end_field = \"max_level\"", "end = 1"),
    ] {
        let r = growth_report(s, &[("1", "1", "1")], &[("1", "1")]);
        assert!(r.issues.is_empty(), "{r:#?}");
    }
    let wide = fixed_start
        .replace("start = 1", "start = -9223372036854775808")
        .replace("end_field = \"max_level\"", "end = 9223372036854775807");
    let r = growth_report(&wide, &[("1", "1", "1")], &[("1", "0")]);
    assert_eq!(r.issues.len(), 2, "{r:#?}");
    assert!(
        r.issues
            .iter()
            .any(|i| i.current_value.as_deref() == Some("缺少 1–9223372036854775807"))
    );
}

#[test]
fn growth_coverage_distinguishes_invalid_bounds_and_unknown_detail() {
    let r = growth_report(
        &GROWTH.replace("step = 1", "step = 2"),
        &[("1", "5", "1"), ("2", "1", "4"), ("3", "1", "5")],
        &[("3", "bad"), ("3", "7")],
    );
    let issues: Vec<_> = r
        .issues
        .iter()
        .filter(|i| i.code == CF_VALIDATION_CONTINUOUS)
        .collect();
    assert_eq!(issues.len(), 3, "{r:#?}");
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.location.field.as_deref() == Some("max_level")
                && i.related_locations[0].field.as_deref() == Some("min_level"))
            .count(),
        2
    );
    assert!(
        issues
            .iter()
            .any(|i| i.current_value.as_deref() == Some("越界 7"))
    );
    let hidden = GROWTH.replace("name = \"max_level\"", "name = 'max_level'\nexport = false");
    let r = growth_report(&hidden, &[("1", "1", "3")], &[]);
    assert!(
        r.issues
            .iter()
            .any(|i| i.code == CF_VALIDATION_INVALID_CONFIG),
        "{r:#?}"
    );
}

#[test]
fn growth_coverage_rejects_conflicting_or_invalid_sources() {
    for s in [
        GROWTH.replace("start_field = \"min_level\"", ""),
        GROWTH.replace("end_field = \"max_level\"", "end_field = 'enabled'"),
        GROWTH.replace("step = 1", "start = 1"),
        GROWTH.replace("step = 1", "step = -1"),
        GROWTH.replace("step = 1", "group_by = ['style']"),
        GROWTH.replace("relation = \"progression\"", ""),
        GROWTH.replace("\r\n", "\n").replace(
            "name = \"level\"\ntype = \"int\"\nrequired = true",
            "name = 'level'\ntype = 'int'",
        ),
    ] {
        let model = MetaModel::from_toml_str(&s).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{s}"
        );
    }
}
