// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::diagnostic::code::*;

const DIAMOND: &[&str] = &["[2,3]", "[4]", "[4]", "[]", "[]"];

fn schema(declarations: &str) -> String {
    let fields = RECIPE_RULE.split("[[tables.validators]]").next().unwrap();
    format!("{fields}\n{declarations}")
}

fn graph_report(declarations: &str, edges: &[&str]) -> ValidationReport {
    let model = MetaModel::from_toml_str(&schema(declarations)).unwrap();
    let linked = model.link().unwrap();
    let rows = edges
        .iter()
        .enumerate()
        .map(|(i, parts)| {
            BTreeMap::from([
                ("id".into(), (i + 1).to_string()),
                ("parts".into(), parts.to_string()),
            ])
        })
        .collect();
    let data = DataSet::new(vec![DataTable::new("items", rows)]);
    match validate_data_set_for_target_with_report(&linked, &TargetTags::new(["client"]), &data) {
        Ok(report) => report,
        Err(e) => validation_report_error::<()>(Err(e)),
    }
}

const RULES: &str = r#"
[[tables.validators]]
kind="no_cycle"
relations=["ingredients"]
[[tables.validators]]
kind="max_depth"
max=1
relations=["ingredients"]
[[tables.validators]]
kind="reachable"
roots=[1]
relations=["ingredients"]
[[tables.validators]]
kind="no_isolated"
relations=["ingredients"]
"#;

#[test]
fn diamond_reports_a_real_longest_path_and_only_the_isolated_record() {
    let report = graph_report(RULES, DIAMOND);
    assert_eq!(report.issues.len(), 3, "{report:?}");
    let issue = |code: &str| report.issues.iter().find(|i| i.code == code).unwrap();
    let depth = issue(CF_VALIDATION_MAX_DEPTH);
    assert_eq!(depth.current_value.as_deref(), Some("1 → 2 → 4"));
    assert_eq!(depth.context["depth"], "2");
    assert_eq!(depth.location.field.as_deref(), Some("parts[0]"));
    assert_eq!(depth.related_locations[0].row_index, Some(1));
    for code in [CF_VALIDATION_ISOLATED, CF_VALIDATION_UNREACHABLE] {
        assert_eq!(issue(code).location.row_index, Some(4));
    }
    assert!(
        graph_report(&RULES.replace("max=1", "max=2"), &DIAMOND[..4])
            .issues
            .is_empty()
    );
}

#[test]
fn reachability_handles_multiple_roots_reverse_edges_and_missing_roots() {
    let reverse = r#"
[[tables.validators]]
kind="reachable"
relations=["ingredients"]
roots=[4,5]
direction="reverse"
"#;
    assert!(graph_report(reverse, DIAMOND).issues.is_empty());
    let missing = graph_report(&reverse.replace("4,5", "1,9"), DIAMOND);
    assert_eq!(missing.issues.len(), 1);
    assert_eq!(missing.issues[0].code, CF_VALIDATION_MISSING_ROOT);
    assert_eq!(missing.issues[0].current_value.as_deref(), Some("9"));
    let cycle = graph_report(&reverse.replace("4,5", "1"), &["[2]", "[1]", "[2]"]);
    assert!(cycle.issues.is_empty());
}

#[test]
fn depth_rejects_cycles_once_even_if_cycle_rule_warns() {
    let warning = RULES.replace("kind=\"no_cycle\"", "kind=\"no_cycle\"\nseverity='warning'");
    for rules in [RULES, &warning] {
        let report = graph_report(rules, &["[1]"]);
        assert_eq!(report.issues.len(), 1);
        assert_eq!(report.issues[0].code, "CF_VALIDATION_NO_CYCLE");
        assert!(report.has_error());
    }
    let depth = "[[tables.validators]]\nkind='max_depth'\nmax=0\nrelations=['ingredients']";
    assert!(graph_report(depth, &["[]"]).issues.is_empty());
    assert!(graph_report(depth, &[]).issues.is_empty());
    assert_eq!(graph_report(depth, &["[2]", "[1]"]).issues.len(), 1);
    let both =
        format!("{depth}\n[[tables.validators]]\nkind='no_cycle'\nrelations=['ingredients']");
    assert_eq!(
        graph_report(&both, &["[1]"]).issues[0].validator,
        "no_cycle"
    );
}

#[test]
fn incomplete_graph_preserves_fk_errors_and_independent_cycle_proofs() {
    let report = graph_report(RULES, &["[1,9]", "[]"]);
    assert_eq!(report.issues.len(), 2, "{report:?}");
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.code == CF_DATA_INVALID_FOREIGN_KEY)
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.code == "CF_VALIDATION_NO_CYCLE")
    );
}

#[test]
fn graph_config_rejects_invalid_parameters() {
    for config in [
        "kind='max_depth'",
        "kind='max_depth'\nmax=-1",
        "kind='max_depth'\nmax=1.5",
        "kind='reachable'",
        "kind='reachable'\nroots=[]",
        "kind='reachable'\nroots=[1,1]",
        "kind='reachable'\nroots=[1]\ndirection='both'",
        "kind='no_isolated'\nmax=1",
    ] {
        let model = MetaModel::from_toml_str(&schema(&format!(
            "[[tables.validators]]\nrelations=['ingredients']\n{config}"
        )))
        .unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{config}"
        );
    }
}

#[test]
fn hidden_relationship_must_follow_validator_activation() {
    let rules = "[[tables.validators]]\nkind='no_isolated'\nrelations=['ingredients']";
    let hidden = schema(rules).replace(
        "allow_empty = true",
        "allow_empty = true, export_when = { any = ['server'] }",
    );
    for (extra, count) in [("", 1), ("export_when={any=['server']}", 0)] {
        let model = MetaModel::from_toml_str(&format!("{hidden}\n{extra}")).unwrap();
        let linked = model.link().unwrap();
        let data = DataSet::new(vec![DataTable::new(
            "items",
            vec![BTreeMap::from([("id".into(), "1".into())])],
        )]);
        let result = validate_data_set_for_target(&linked, &TargetTags::new(["client"]), &data);
        if count == 1 {
            assert_eq!(
                validation_report_error(result).issues[0].code,
                CF_VALIDATION_INVALID_CONFIG
            )
        } else {
            result.unwrap()
        }
    }
}

#[test]
fn selections_share_graphs_only_within_a_single_run() {
    let model = MetaModel::from_toml_str(&schema(&RULES.replace("max=1", "max=0"))).unwrap();
    let linked = model.link().unwrap();
    let table = linked.table("items").unwrap();
    let primary = table.primary_index().unwrap();
    let relations = [table.foreign_key("ingredients").unwrap()];
    let tags = TargetTags::new(["client"]);
    let data = DataSet::new(vec![DataTable::new(
        "items",
        vec![
            BTreeMap::from([("id".into(), "1".into()), ("parts".into(), "[2]".into())]),
            BTreeMap::from([
                ("id".into(), "2".into()),
                ("parts".into(), "[]".into()),
                ("hide".into(), "client".into()),
            ]),
        ],
    )]);
    let full = ExportValidationView::full(&linked, &data);
    let view = full.table("items").unwrap();
    let mut cache = super::super::relation_graph::GraphCache::default();
    let first = cache
        .get(view, primary, &relations)
        .graph
        .longest()
        .as_ptr();
    let second = cache
        .get(view, primary, &relations)
        .graph
        .longest()
        .as_ptr();
    assert_eq!(first, second);
    let plan =
        CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
            .unwrap();
    let full = ValidationContext::new(&linked, None, &data, full);
    assert_eq!(plan.run(&full).issues[0].code, CF_VALIDATION_MAX_DEPTH);
    let filtered = ExportValidationView::for_target(&linked, &data, &tags).unwrap();
    let filtered = ValidationContext::new(&linked, Some(tags), &data, filtered);
    assert!(plan.run(&filtered).issues.is_empty());
    let report = validation_report_error(validate_data_set_for_target(
        &linked,
        filtered.target_tags.as_ref().unwrap(),
        &data,
    ));
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].code, CF_DATA_INVALID_FOREIGN_KEY);
}
