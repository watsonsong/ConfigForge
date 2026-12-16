// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::diagnostic::code::*;

const TABLE: &str = r#"
[[tables]]
name="items"
source="items.csv"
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
source="items.csv"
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
            .any(|issue| issue.code == "validator.sum_too_small"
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
