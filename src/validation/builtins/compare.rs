// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::cmp::Ordering;

use crate::{
    Result,
    meta::{ExportCondition, LinkedMetaModel, TargetTags, ValidationSeverity, ValidatorMeta},
};

use super::common::{
    ComparisonKey, optional_bool, required_string, scalar_field_kind, validate_allowed_params,
    validator_config_error, validator_field,
};
use crate::validation::diagnostic::ValidationIssueLocation;
use crate::validation::registry::{
    CompiledValidator, ValidatorFactory, ValidatorLocation, ValidatorScope,
};
use crate::validation::{ValidationContext, ValidationIssue};

pub struct CompareValidatorFactory;

impl ValidatorFactory for CompareValidatorFactory {
    fn kind(&self) -> &'static str {
        "compare"
    }

    fn scope(&self) -> ValidatorScope {
        ValidatorScope::Record
    }

    fn compile<'meta>(
        &self,
        meta: &'meta ValidatorMeta,
        location: ValidatorLocation<'meta>,
        linked_meta: &'meta LinkedMetaModel<'meta>,
    ) -> Result<Box<dyn CompiledValidator<'meta> + 'meta>> {
        let ValidatorLocation::Table { table_name } = location else {
            return Err(validator_config_error(
                "compare",
                "compare validator must be declared on a table".to_owned(),
                "field scope",
                "table scope",
                "Move the compare validator to [[tables.validators]].",
            ));
        };
        match super::common::optional_string(meta, "compare", "mode")?.as_deref() {
            Some("pairwise" | "set") => {
                return super::constraints::pairwise(meta, location, linked_meta);
            }
            Some("scalar") | None => {}
            Some(mode) => {
                return Err(validator_config_error(
                    "compare",
                    "invalid mode".into(),
                    mode,
                    "scalar, pairwise or set",
                    "Check compare.mode",
                ));
            }
        }
        let table = super::common::linked_table(linked_meta, "compare", table_name)?;
        let config = CompareConfig::compile(meta, table)?;
        Ok(Box::new(CompareValidator {
            table_name,
            config,
            severity: meta.severity,
            export_when: meta.export_when.clone(),
            validator_name: meta.name.clone().unwrap_or_else(|| self.kind().to_owned()),
            message: meta.message.clone(),
        }))
    }
}

struct CompareValidator<'meta> {
    table_name: &'meta str,
    config: CompareConfig,
    severity: ValidationSeverity,
    export_when: ExportCondition,
    validator_name: String,
    message: Option<String>,
}

impl<'meta> CompiledValidator<'meta> for CompareValidator<'meta> {
    fn kind(&self) -> &'static str {
        "compare"
    }

    fn validate<'data>(
        &self,
        ctx: &ValidationContext<'meta, 'data>,
        issues: &mut Vec<ValidationIssue>,
    ) {
        if !should_run(&self.export_when, ctx.target_tags.as_ref()) {
            return;
        }
        let Some(table_view) = ctx.export_view.table(self.table_name) else {
            return;
        };
        let paths = [&self.config.left, &self.config.right];
        if paths.iter().any(|path| {
            path.contains('.')
                && !super::common::field_visible(table_view, path, ctx.target_tags.as_ref())
        }) {
            return;
        }
        for (visible_row_index, visible_row) in table_view.visible_rows.iter().enumerate() {
            if table_view.table.rows.get(visible_row.row_index).is_none() {
                continue;
            }
            for lhs in super::common::occurrences(table_view, visible_row_index, &self.config.left)
            {
                let rhs = super::common::sibling_path(&lhs, &self.config.right);
                let paths = [lhs.as_ref(), rhs.as_ref()];
                if paths
                    .iter()
                    .any(|path| super::common::parent_missing(table_view, visible_row_index, path))
                {
                    continue;
                }
                let left =
                    ComparisonKey::read(table_view, visible_row_index, &lhs, self.config.kind);
                let right =
                    ComparisonKey::read(table_view, visible_row_index, &rhs, self.config.kind);

                if left.is_empty() || right.is_empty() {
                    if self.config.skip_if_either_empty {
                        continue;
                    }
                    issues.push(self.issue(
                        ctx,
                        visible_row.row_index,
                        visible_row.source_row_number,
                        paths,
                        crate::diagnostic::code::CF_VALIDATION_COMPARE_OPERAND_MISSING,
                        "has empty operand".to_owned(),
                    ));
                    continue;
                }
                let Some(ordering) = left.partial_cmp(&right) else {
                    continue;
                };
                if !self.config.op.matches(ordering) {
                    let mut issue = self.issue(
                        ctx,
                        visible_row.row_index,
                        visible_row.source_row_number,
                        paths,
                        crate::diagnostic::code::CF_VALIDATION_COMPARE_FAILED,
                        format!(
                            "expected `{}` {} `{}`, got `{left}` and `{right}`",
                            lhs,
                            self.config.op.as_str(),
                            rhs
                        ),
                    );
                    issue.current_value = Some(left.to_string());
                    issue.expected = Some(format!("{} {right}", self.config.op.as_str()));
                    issue.context.extend([
                        ("left_value".into(), left.to_string()),
                        ("right_value".into(), right.to_string()),
                        ("op".into(), self.config.op.as_str().into()),
                    ]);
                    issues.push(issue);
                }
            }
        }
    }
}

impl<'meta> CompareValidator<'meta> {
    fn issue(
        &self,
        ctx: &ValidationContext<'meta, '_>,
        row_index: usize,
        source_row_number: Option<usize>,
        paths: [&str; 2],
        code: &'static str,
        violation: String,
    ) -> ValidationIssue {
        let row_number = source_row_number.unwrap_or(row_index + 1);
        let message = self.message.clone().unwrap_or_else(|| {
            format!(
                "table `{}` row {} compare {}",
                self.table_name, row_number, violation
            )
        });
        let mut issue = ValidationIssue::new(
            code,
            self.severity,
            self.validator_name.clone(),
            message,
            ValidationIssueLocation {
                table: Some(self.table_name.to_owned()),
                field: Some(if self.config.left.contains("[]") {
                    paths[0].into()
                } else {
                    format!("{},{}", paths[0], paths[1])
                }),
                row_index: Some(row_index),
                source_row_number,
                ..Default::default()
            },
        );
        if self.config.left.contains("[]") {
            super::common::set_element_index(&mut issue, paths[0]);
            issue.related_locations.push(ValidationIssueLocation {
                field: Some(paths[1].into()),
                ..issue.location.clone()
            });
        }
        issue.target = ctx.target_tags.as_ref().map(format_target_tags);
        issue
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum CompareOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CompareOp {
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "==" => Some(Self::Eq),
            "!=" => Some(Self::Ne),
            "<" => Some(Self::Lt),
            "<=" => Some(Self::Le),
            ">" => Some(Self::Gt),
            ">=" => Some(Self::Ge),
            _ => None,
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        }
    }

    pub(super) fn matches(self, ordering: Ordering) -> bool {
        match self {
            Self::Eq => ordering == Ordering::Equal,
            Self::Ne => ordering != Ordering::Equal,
            Self::Lt => ordering == Ordering::Less,
            Self::Le => matches!(ordering, Ordering::Less | Ordering::Equal),
            Self::Gt => ordering == Ordering::Greater,
            Self::Ge => matches!(ordering, Ordering::Greater | Ordering::Equal),
        }
    }
}

struct CompareConfig {
    left: String,
    right: String,
    op: CompareOp,
    kind: super::common::ScalarFieldKind,
    skip_if_either_empty: bool,
}

impl CompareConfig {
    fn compile(meta: &ValidatorMeta, table: &crate::meta::LinkedTableMeta<'_>) -> Result<Self> {
        validate_allowed_params(meta.kind.as_str(), meta)?;
        let left = required_string(meta, "compare", "left")?;
        let right = required_string(meta, "compare", "right")?;
        let op = CompareOp::parse(&required_string(meta, "compare", "op")?).ok_or_else(|| {
            validator_config_error(
                "compare",
                "validator `compare` parameter `op` must be one of ==, !=, <, <=, >, >=".to_owned(),
                meta.params
                    .get("op")
                    .map_or_else(|| "missing parameter".to_owned(), ToString::to_string),
                "one of ==, !=, <, <=, >, >=",
                "Use a supported comparison operator.",
            )
        })?;
        super::common::same_scope("compare", &left, &right)?;
        let left_field = validator_field(table, "compare", &left)?;
        let right_field = validator_field(table, "compare", &right)?;
        let left_kind = scalar_field_kind(left_field).ok_or_else(|| {
            validator_config_error(
                "compare",
                format!(
                    "table `{}` field `{left}` validator `compare` only supports scalar fields",
                    table.meta.name
                ),
                &left,
                "scalar field",
                "Choose an int, float, string, text, asset, or enum field.",
            )
        })?;
        let right_kind = scalar_field_kind(right_field).ok_or_else(|| {
            validator_config_error(
                "compare",
                format!(
                    "table `{}` field `{right}` validator `compare` only supports scalar fields",
                    table.meta.name
                ),
                &right,
                "scalar field",
                "Choose an int, float, string, text, asset, or enum field.",
            )
        })?;
        if left_kind != right_kind || !left_kind.is_comparable() {
            return Err(validator_config_error(
                "compare",
                format!(
                    "table `{}` validator `compare` requires compatible comparable field types",
                    table.meta.name
                ),
                format!("{left:?} vs {right:?}"),
                "matching comparable scalar field types",
                "Use fields with the same comparable type for both operands.",
            ));
        }
        Ok(Self {
            left,
            right,
            op,
            kind: left_kind,
            skip_if_either_empty: optional_bool(meta, "compare", "skip_if_either_empty")?
                .unwrap_or(true),
        })
    }
}

fn should_run(export_when: &ExportCondition, target_tags: Option<&TargetTags>) -> bool {
    if let Some(target_tags) = target_tags {
        export_when.matches(target_tags)
    } else {
        export_when.matches(&TargetTags::empty())
    }
}

fn format_target_tags(target_tags: &TargetTags) -> String {
    let tags = target_tags.iter().collect::<Vec<_>>();
    if tags.is_empty() {
        "<empty>".to_owned()
    } else {
        tags.join(",")
    }
}
