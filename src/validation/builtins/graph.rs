// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::common::{
    linked_table, literal_array_to_strings, optional_string, optional_string_array, optional_usize,
    validate_allowed_params, validator_config_error,
};
use crate::{
    Result,
    diagnostic::code,
    meta::{
        LinkedForeignKeyMeta, LinkedIndexMeta, LinkedMetaModel, TargetTags, ValidationSeverity,
        ValidatorMeta,
    },
    validation::{
        ExportTableView, ValidationContext, ValidationIssue, ValidationIssueLocation,
        registry::{
            CompiledValidator, ValidationCache, ValidatorFactory, ValidatorLocation,
            ValidatorRegistry, ValidatorScope,
        },
        relation_graph::{Graph, location},
    },
};
use std::collections::HashSet;

#[derive(Clone, Copy)]
enum Factory {
    Cycle,
    Depth,
    Reachable,
    Isolated,
}

pub(in crate::validation) fn register(registry: &mut ValidatorRegistry) {
    for rule in [
        Factory::Cycle,
        Factory::Depth,
        Factory::Reachable,
        Factory::Isolated,
    ] {
        registry.register(rule);
    }
}

enum Check {
    Cycle,
    Depth(usize),
    Reachable { roots: Vec<String>, reverse: bool },
    Isolated,
}

struct GraphRule<'a> {
    kind: &'static str,
    table: &'a str,
    config: &'a ValidatorMeta,
    primary: &'a LinkedIndexMeta<'a>,
    relations: Vec<&'a LinkedForeignKeyMeta<'a>>,
    check: Check,
}

impl ValidatorFactory for Factory {
    fn kind(&self) -> &'static str {
        match self {
            Self::Cycle => "no_cycle",
            Self::Depth => "max_depth",
            Self::Reachable => "reachable",
            Self::Isolated => "no_isolated",
        }
    }
    fn scope(&self) -> ValidatorScope {
        ValidatorScope::Table
    }
    fn compile<'a>(
        &self,
        meta: &'a ValidatorMeta,
        location: ValidatorLocation<'a>,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Box<dyn CompiledValidator<'a> + 'a>> {
        let kind = self.kind();
        let invalid = |value: &str, expected: &str| {
            validator_config_error(
                kind,
                format!("{kind}: expected {expected}, got `{value}`"),
                value,
                expected,
                "Check the graph validator and the named FK declarations.",
            )
        };
        let ValidatorLocation::Table { table_name } = location else {
            return Err(invalid("field", "table scope"));
        };
        let table = linked_table(model, kind, table_name)?;
        let primary = table
            .primary_index()
            .ok_or_else(|| invalid(table_name, "a table with a primary index"))?;
        let allowed: &[&str] = match self {
            Self::Depth => &["relations", "max"],
            Self::Reachable => &["relations", "roots", "direction"],
            _ => &["relations"],
        };
        validate_allowed_params(kind, meta, allowed)?;
        let names = optional_string_array(meta, kind, "relations")?
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("relations", "a non-empty array of FK names"))?;
        let mut selected = HashSet::new();
        for name in &names {
            let fk = table
                .foreign_key(name)
                .ok_or_else(|| invalid(name, "a declared foreign key"))?;
            if !selected.insert(fk.name)
                || fk.target_table_name != table_name
                || fk.target_index_name != primary.meta.name
            {
                return Err(invalid(
                    name,
                    "distinct self-references to the primary index",
                ));
            }
        }
        let relations = table
            .foreign_keys
            .iter()
            .filter(|fk| selected.contains(fk.name))
            .collect();
        let check = match self {
            Self::Cycle => Check::Cycle,
            Self::Isolated => Check::Isolated,
            Self::Depth => Check::Depth(
                optional_usize(meta, kind, "max")?
                    .ok_or_else(|| invalid("max", "a non-negative integer"))?,
            ),
            Self::Reachable => {
                if primary.fields.len() != 1 {
                    return Err(invalid(table_name, "a single-column primary key"));
                }
                let value = meta
                    .params
                    .get("roots")
                    .ok_or_else(|| invalid("roots", "a non-empty key array"))?;
                let roots = literal_array_to_strings(kind, "roots", value)?;
                let mut seen = HashSet::new();
                if roots.is_empty()
                    || roots
                        .iter()
                        .any(|root| root.trim().is_empty() || !seen.insert(root))
                {
                    return Err(invalid("roots", "distinct non-empty root keys"));
                }
                let reverse = match optional_string(meta, kind, "direction")?.as_deref() {
                    None | Some("forward") => false,
                    Some("reverse") => true,
                    Some(other) => return Err(invalid(other, "forward or reverse")),
                };
                Check::Reachable { roots, reverse }
            }
        };
        Ok(Box::new(GraphRule {
            kind,
            table: table_name,
            config: meta,
            primary,
            relations,
            check,
        }))
    }
}

impl<'a> CompiledValidator<'a> for GraphRule<'a> {
    fn kind(&self) -> &'static str {
        self.kind
    }
    fn validate<'data>(
        &self,
        ctx: &ValidationContext<'a, 'data>,
        issues: &mut Vec<ValidationIssue>,
    ) {
        self.validate_cached(ctx, issues, &mut ValidationCache::default())
    }
    fn validate_cached<'data>(
        &self,
        ctx: &ValidationContext<'a, 'data>,
        issues: &mut Vec<ValidationIssue>,
        cache: &mut ValidationCache,
    ) {
        let Some(view) = ctx.export_view.table(self.table) else {
            return;
        };
        let empty = TargetTags::empty();
        let tags = ctx.target_tags.as_ref().unwrap_or(&empty);
        if !self.config.export_when.matches(tags) {
            return;
        }
        let run = Run {
            rule: self,
            view,
            tags: ctx.target_tags.as_ref(),
        };
        if ctx.target_tags.is_some() {
            if let Some(fk) = self.relations.iter().find(|fk| !fk.is_exported_for(tags)) {
                let mut issue = run.issue(
                    code::CF_VALIDATION_INVALID_CONFIG,
                    None,
                    fk.name,
                    "visible relation",
                );
                issue.severity = ValidationSeverity::Error;
                issue.message = format!(
                    "{} relation `{}` is hidden for this target",
                    self.kind, fk.name
                );
                issues.push(issue);
                return;
            }
            if !self.primary.meta.is_exported_for(tags)
                || self
                    .primary
                    .fields
                    .iter()
                    .chain(self.relations.iter().flat_map(|fk| &fk.fields))
                    .any(|field| !view.is_field_visible(&field.meta.name))
            {
                return; // already reported by FK validation
            }
        }
        let cached = cache.graphs.get(view, self.primary, &self.relations);
        let graph = &cached.graph;
        if matches!(self.check, Check::Cycle | Check::Depth(_)) && !graph.cycles().is_empty() {
            // Keep one witness per component. A warning must never suppress an error.
            let previous = cached.cycle_issues.clone();
            let first = issues.len();
            for (offset, path) in graph.cycles().iter().enumerate() {
                let mut issue =
                    run.path_issue(graph, path, "validator.no_cycle", "acyclic dependencies");
                let message = self.config.message.as_deref().unwrap_or(
                    if matches!(self.check, Check::Depth(_)) {
                        "cannot compute depth on cyclic dependencies"
                    } else {
                        "cyclic dependency"
                    },
                );
                issue.message = format!(
                    "{message}: {}",
                    issue.current_value.as_deref().unwrap_or_default()
                );
                if let Some(range) = &previous {
                    let old = &mut issues[range.start + offset];
                    if issue.severity < old.severity
                        || (issue.severity == old.severity && matches!(self.check, Check::Cycle))
                    {
                        *old = issue;
                    }
                } else {
                    issues.push(issue)
                }
            }
            cached.cycle_issues.get_or_insert(first..issues.len());
            return;
        }
        if !graph.complete {
            return;
        }
        match &self.check {
            Check::Cycle => (),
            Check::Depth(max) => {
                let path = graph.longest();
                if path.len() > *max {
                    let mut issue = run.path_issue(
                        graph,
                        path,
                        code::CF_VALIDATION_MAX_DEPTH,
                        &format!("at most {max} edges"),
                    );
                    issue.context.insert("depth".into(), path.len().to_string());
                    issues.push(issue);
                }
            }
            Check::Isolated => {
                for (node, edges) in graph.edges.iter().enumerate() {
                    if edges.is_empty() && graph.incoming[node].is_empty() {
                        issues.push(run.issue(
                            code::CF_VALIDATION_ISOLATED,
                            Some(node),
                            &graph.labels[node],
                            "an incoming or outgoing relation",
                        ));
                    }
                }
            }
            Check::Reachable { roots, reverse } => {
                let mut nodes = Vec::new();
                for key in roots {
                    if let Some(&index) = graph.targets.get(std::slice::from_ref(key)) {
                        nodes.push(index)
                    } else {
                        issues.push(run.issue(
                            code::CF_VALIDATION_MISSING_ROOT,
                            None,
                            key,
                            "a visible root key",
                        ))
                    }
                }
                if nodes.len() != roots.len() {
                    return;
                }
                let reached = graph.reached(&nodes, *reverse);
                let expected = format!(
                    "reachable from {roots:?} ({})",
                    if *reverse { "reverse" } else { "forward" }
                );
                for (node, visited) in reached.into_iter().enumerate() {
                    if !visited {
                        issues.push(run.issue(
                            code::CF_VALIDATION_UNREACHABLE,
                            Some(node),
                            &graph.labels[node],
                            &expected,
                        ))
                    }
                }
            }
        }
    }
}

struct Run<'r, 'a, 'data> {
    rule: &'r GraphRule<'a>,
    view: &'r ExportTableView<'a, 'data>,
    tags: Option<&'r TargetTags>,
}

impl Run<'_, '_, '_> {
    fn issue(
        &self,
        code: &str,
        node: Option<usize>,
        actual: &str,
        expected: &str,
    ) -> ValidationIssue {
        let rule = self.rule;
        let field = &rule.primary.fields[0].meta.name;
        let loc = node.map_or_else(
            || ValidationIssueLocation {
                table: Some(rule.table.into()),
                field: Some(field.clone()),
                ..Default::default()
            },
            |i| location(self.view, i, field),
        );
        let mut issue = ValidationIssue::new(
            code,
            rule.config.severity,
            rule.config.name.as_deref().unwrap_or(rule.kind),
            rule.config
                .message
                .clone()
                .unwrap_or_else(|| format!("{}: expected {expected}, got {actual}", rule.kind)),
            loc,
        );
        issue.target = self.tags.map(|t| t.iter().collect::<Vec<_>>().join(","));
        issue.current_value = Some(actual.into());
        issue.expected = Some(expected.into());
        issue.context.insert(
            "relations".into(),
            rule.relations
                .iter()
                .map(|f| f.name)
                .collect::<Vec<_>>()
                .join(","),
        );
        issue
    }
    fn path_issue(
        &self,
        graph: &Graph,
        path: &[(usize, usize)],
        code: &str,
        expected: &str,
    ) -> ValidationIssue {
        let mut issue = self.issue(code, None, &graph.witness(path), expected);
        let mut sites = path
            .iter()
            .map(|&(node, index)| location(self.view, node, &graph.edges[node][index].field));
        issue.location = sites.next().expect("non-empty graph witness");
        issue.related_locations.extend(sites);
        issue
    }
}
