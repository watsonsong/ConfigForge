// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::diagnostic::code::*;

fn schema(ty: &str, rules: &str) -> String {
    format!(
        r#"
[[tables]]
name="events"
sources = [{{ path = "events.csv" }}]
row_export={{excluded_tags_field="hide"}}
[[tables.fields]]
name="hide"
type="string"
export=false
[[tables.fields]]
name="season"
type="string"
export=false
[[tables.fields]]
name="lo"
type="{ty}"
[[tables.fields]]
name="hi"
type="{ty}"
{rules}
"#
    )
}

fn rule(kind: &str, options: &str) -> String {
    format!("\n[[tables.validators]]\nkind='{kind}'\nstart='lo'\nend='hi'\n{options}\n")
}

fn check(schema: &str, rows: &[(&str, &str, &str, &str)]) -> ValidationReport {
    let model = MetaModel::from_toml_str(schema).unwrap();
    let linked = model.link().unwrap();
    let data = DataSet::new(vec![DataTable::new(
        "events",
        rows.iter()
            .map(|&(lo, hi, season, hide)| {
                BTreeMap::from([
                    ("lo".into(), lo.into()),
                    ("hi".into(), hi.into()),
                    ("season".into(), season.into()),
                    ("hide".into(), hide.into()),
                ])
            })
            .collect(),
    )]);
    match validate_data_set_for_target_with_report(&linked, &TargetTags::new(["client"]), &data) {
        Ok(report) => report,
        Err(error) => validation_report_error::<()>(Err(error)),
    }
}

fn run(ty: &str, rules: &str, rows: &[(&str, &str)]) -> ValidationReport {
    check(
        &schema(ty, rules),
        &rows
            .iter()
            .map(|&(a, b)| (a, b, "", ""))
            .collect::<Vec<_>>(),
    )
}

fn gaps(report: &ValidationReport) -> Vec<&str> {
    let mut gaps = report
        .issues
        .iter()
        .map(|i| i.context["gap"].as_str())
        .collect::<Vec<_>>();
    gaps.sort();
    gaps
}

#[test]
fn sorted_sweep_keeps_outer_interval_and_adjacent_half_open_boundaries() {
    let rules = rule("no_overlap", "") + &rule("no_gap", "");
    let report = run(
        "int",
        &rules,
        &[("4", "5"), ("1", "10"), ("2", "3"), ("10", "11")],
    );
    assert_eq!(report.issues.len(), 2, "{report:?}");
    for issue in report.issues {
        assert_eq!(issue.code, CF_VALIDATION_INTERVAL_OVERLAP);
        assert_eq!(issue.location.field.as_deref(), Some("lo"));
        assert_eq!(issue.related_locations[0].row_index, Some(1));
        assert_eq!(issue.related_locations[0].field.as_deref(), Some("hi"));
    }
}

#[test]
fn closed_ranks_use_discrete_adjacency_and_keep_singletons() {
    let rules = rule("no_overlap", "bounds='closed'") + &rule("no_gap", "bounds='closed'");
    let report = run(
        "int",
        &rules,
        &[("1", "10"), ("10", "20"), ("25", "50"), ("51", "51")],
    );
    assert_eq!(report.issues.len(), 2, "{report:?}");
    assert_eq!(report.issues[0].code, CF_VALIDATION_INTERVAL_OVERLAP);
    assert_eq!(report.issues[1].code, CF_VALIDATION_INTERVAL_GAP);
    assert_eq!(report.issues[1].context["gap"], "[21, 24]");
    assert_eq!(report.issues[1].related_locations[0].row_index, Some(1));
    let report = run("float", &rules, &[("1", "10"), ("11", "20")]);
    assert_eq!(gaps(&report), ["(10, 11)"]);
}

#[test]
fn coverage_clips_to_domain_and_reports_prefix_interior_and_suffix() {
    let rules = rule("interval_coverage", "bounds='closed'\nmin=1\nmax=100");
    let report = run(
        "int",
        &rules,
        &[
            ("-5", "-1"),
            ("3", "10"),
            ("8", "30"),
            ("32", "99"),
            ("101", "111"),
        ],
    );
    assert_eq!(gaps(&report), ["[1, 2]", "[100, 100]", "[31, 31]"]);
    assert!(
        report
            .issues
            .iter()
            .all(|i| i.code == CF_VALIDATION_INTERVAL_COVERAGE)
    );
    assert!(run("int", &rules, &[("-1", "1000")]).issues.is_empty());
    assert_eq!(gaps(&run("int", &rules, &[])), ["[1, 100]"]);
    assert_eq!(gaps(&run("int", &rules, &[("", "")])), ["[1, 100]"]);
    assert_eq!(
        gaps(&run("float", &rules, &[("2.5", "98.25")])),
        ["(98.25, 100]", "[1, 2.5)"]
    );
    let rules = rule("interval_coverage", "min=0\nmax=5");
    assert_eq!(
        gaps(&run("int", &rules, &[("-2", "1"), ("3", "5")])),
        ["[1, 2]"]
    );
    assert_eq!(
        gaps(&run("float", &rules, &[("0", "1"), ("3", "4")])),
        ["[1, 3)", "[4, 5)"]
    );
}

#[test]
fn date_range_normalizes_offsets_and_rejects_invalid_dates_and_subnanoseconds() {
    let rule = rule("date_range", "");
    let end = "2024-03-01T00:00:00Z";
    let report = run(
        "string",
        &rule,
        &[
            ("2024-02-29T23:59:59.999999999Z", end),
            ("2024-03-01T08:00:00+08:00", end),
            ("2023-02-29T00:00:00Z", end),
            ("2024-02-29T00:00:00", end),
            ("2024-02-29T00:00:00.0000000001Z", end),
            ("2024-02-29T00:00:00Z", "not-a-date"),
            ("", end),
            ("", ""),
            ("2024-03-01T00:30:00+01:00", end),
        ],
    );
    assert_eq!(
        report
            .issues
            .iter()
            .map(|i| i.location.row_index.unwrap())
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6]
    );
    assert!(
        report
            .issues
            .iter()
            .all(|i| i.code == CF_VALIDATION_DATE_RANGE)
    );
    assert_eq!(report.issues[4].location.field.as_deref(), Some("hi"));
}

#[test]
fn unix_units_are_explicit_and_timestamp_ranges_are_checked() {
    let rows = [
        ("1700000000000", "1700000000001"),
        ("-1", "0"),
        ("9", "8"),
        ("0", "9223372036854775807"),
    ];
    let millis = run("int", &rule("date_range", "mode='unix_millis'"), &rows);
    assert_eq!(millis.issues.len(), 2);
    let seconds = run("int", &rule("date_range", "mode='unix_seconds'"), &rows);
    assert_eq!(seconds.issues.len(), 3);
    assert!(
        run(
            "int",
            &rule("no_gap", "mode='unix_seconds'"),
            &[("0", "5"), ("5", "8")]
        )
        .issues
        .is_empty()
    );
}

#[test]
fn dates_share_invalid_diagnostics_preserve_severity_and_suppress_false_gaps() {
    let date = rule("date_range", "severity='warning'");
    let overlap = rule("no_overlap", "mode='datetime'");
    let gap = rule("no_gap", "mode='datetime'");
    let start = "2025-01-01T00:00:00Z";
    let end = "2025-01-01T01:00:00Z";
    for rules in [
        date.clone() + &overlap + &gap,
        overlap.clone() + &gap + &date,
    ] {
        let report = run(
            "string",
            &rules,
            &[
                (start, end),
                ("bad", end),
                ("2025-01-01T02:00:00Z", "2025-01-01T03:00:00Z"),
            ],
        );
        assert_eq!(report.issues.len(), 1);
        assert!(report.has_error());
    }
    let coverage = rule(
        "interval_coverage",
        "mode='datetime'\nmin='2025-01-01T00:00:00Z'\nmax='2025-01-01T02:00:00Z'",
    );
    let report = run(
        "string",
        &coverage,
        &[
            (start, end),
            ("2025-01-01T09:00:00+08:00", "2025-01-01T10:00:00+08:00"),
        ],
    );
    assert!(report.issues.is_empty(), "{report:?}");
}

#[test]
fn group_and_target_filtering_keep_independent_diagnostics() {
    let rules = rule(
        "no_gap",
        "group_by=['season']\nseverity='warning'\nmessage='missing rank'\nname='ranks'",
    );
    let report = check(
        &schema("int", &rules),
        &[
            ("0", "1", "a", ""),
            ("1", "2", "a", "client"),
            ("2", "4", "a", ""),
            ("0", "4", "b", ""),
            ("0", "2", "c", ""),
            ("bad", "4", "c", ""),
            ("5", "6", "c", ""),
        ],
    );
    assert_eq!(report.issues.len(), 2, "{report:?}");
    let gap = report
        .issues
        .iter()
        .find(|i| i.code == CF_VALIDATION_INTERVAL_GAP)
        .unwrap();
    assert_eq!(gap.message, "missing rank");
    assert_eq!(gap.validator, "ranks");
    assert_eq!(gap.severity, ValidationSeverity::Warning);
    assert_eq!(gap.context["group"], "season=a");
    assert_eq!(gap.location.row_index, Some(2));
    assert_eq!(gap.related_locations[0].row_index, Some(0));
    let hidden = schema("int", &rules).replace("name=\"lo\"", "name=\"lo\"\nexport=false");
    assert_eq!(
        check(&hidden, &[]).issues[0].code,
        CF_VALIDATION_INVALID_CONFIG
    );
    assert!(
        check(&format!("{hidden}\nexport_when={{any=['server']}}"), &[])
            .issues
            .is_empty()
    );
}

#[test]
fn integer_extremes_and_empty_intervals() {
    let rules = rule("no_gap", "bounds='closed'");
    let report = run(
        "int",
        &rules,
        &[
            ("-9223372036854775808", "-9223372036854775808"),
            ("9223372036854775807", "9223372036854775807"),
        ],
    );
    assert_eq!(
        gaps(&report),
        ["[-9223372036854775807, 9223372036854775806]"]
    );
    let report = run(
        "int",
        &rule("no_overlap", ""),
        &[("0", "0"), ("5", "3"), ("1", "")],
    );
    assert_eq!(report.issues.len(), 3);
    assert!(
        report
            .issues
            .iter()
            .all(|i| i.code == CF_VALIDATION_INVALID_INTERVAL)
    );
}

#[test]
fn interval_rules_reject_wrong_parameters() {
    for (ty, kind, options) in [
        ("int", "date_range", ""),
        ("string", "no_overlap", ""),
        ("int", "no_gap", "mode='oops'"),
        ("bool", "no_overlap", ""),
        ("int", "no_overlap", "bounds='open'"),
        ("int", "interval_coverage", "min=0"),
        ("int", "interval_coverage", "min=1\nmax=1"),
        ("int", "interval_coverage", "min=0.1\nmax=3"),
        (
            "string",
            "interval_coverage",
            "mode='datetime'\nmin='yesterday'\nmax='tomorrow'",
        ),
        ("string", "date_range", "group_by=['season']"),
        ("int", "no_gap", "group_by=['missing']"),
    ] {
        let model = MetaModel::from_toml_str(&schema(ty, &rule(kind, options))).unwrap();
        let linked = model.link().unwrap();
        assert!(
            CompiledValidationPlan::compile(&linked, &ValidatorRegistry::with_builtin_validators())
                .is_err(),
            "{kind} {options}"
        );
    }
}
