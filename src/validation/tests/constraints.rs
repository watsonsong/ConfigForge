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
                    .collect()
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
