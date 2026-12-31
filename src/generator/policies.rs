// SPDX-License-Identifier: Apache-2.0
//! Capability checks run during planning, before any output is opened.
use super::{GeneratorCommonInput, ir};
use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result,
    diagnostic::code::{CF_GENERATOR_INVALID_OPTION, CF_GENERATOR_UNSUPPORTED_OPTION},
};
use serde::Deserialize;

pub(crate) const POLICY_TARGETS: &[&str] = &[
    "rust",
    "cpp",
    "cpp_unreal",
    "angelscript_unreal",
    "typescript",
    "java",
    "csharp",
    "gdscript",
    "lua_table",
    "go",
    "python",
];

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Handling {
    #[default]
    Skip,
    Warn,
    Error,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Policies {
    unsupported_index: Handling,
    unsupported_relation: Handling,
}

impl GeneratorCommonInput<'_> {
    pub(crate) fn policy_diagnostics(&self) -> Result<Vec<Diagnostic>> {
        let Some(raw) = self.options.get("policies") else {
            return Ok(vec![]);
        };
        let language = self.type_id.as_str();
        let error = |message: String| {
            ConfigForgeError::from_diagnostic(
                Diagnostic::new(
                    CF_GENERATOR_INVALID_OPTION,
                    DiagnosticSeverity::Error,
                    message,
                    DiagnosticLocation::default(),
                )
                .with_source("generator.policies")
                .with_target(&self.target_name),
            )
        };
        if !POLICY_TARGETS.contains(&language) {
            return Err(error(format!("export {language} does not accept policies")));
        }
        let p: Policies = raw
            .clone()
            .try_into()
            .map_err(|e| error(format!("invalid policies for {}: {e}", self.task_name)))?;
        if language == "rust"
            || (p.unsupported_index == Handling::Skip && p.unsupported_relation == Handling::Skip)
        {
            return Ok(vec![]);
        }
        let unreal = language == "angelscript_unreal"
            && self
                .options
                .get(language)
                .and_then(|v| v.get("profile"))
                .and_then(|v| v.as_str())
                != Some("sdk");
        let mut warnings = vec![];
        let mut report = |mode: Handling, table: &str, name: &str, feature: &str| -> Result<()> {
            if mode == Handling::Skip {
                return Ok(());
            }
            let severity = if mode == Handling::Error {
                DiagnosticSeverity::Error
            } else {
                DiagnosticSeverity::Warning
            };
            let mut diagnostic = Diagnostic::new(
                CF_GENERATOR_UNSUPPORTED_OPTION,
                severity,
                format!(
                    "{}.{} ({language}): {table}.{name} does not support {feature}",
                    self.target_name, self.task_name
                ),
                DiagnosticLocation {
                    table: Some(table.to_string()),
                    ..Default::default()
                },
            )
            .with_source("generator.policies")
            .with_target(&self.target_name)
            .with_current_value(feature);
            diagnostic
                .context
                .insert("task".into(), self.task_name.clone());
            diagnostic
                .context
                .insert("language".into(), language.to_string());
            if mode == Handling::Error {
                return Err(ConfigForgeError::from_diagnostic(diagnostic));
            }
            warnings.push(diagnostic);
            Ok(())
        };
        // Include specialized declarations before the normal backend projection drops them.
        let model = ir::build_index_model(self.meta, &self.target_tags, true)?;
        for t in model.tables {
            for i in t.indexes {
                let missing = if unreal && !i.unique {
                    Some("non-unique index")
                } else if i.inverted {
                    Some("inverted")
                } else if i.interval.is_some() {
                    Some("interval")
                } else if !i.filter.is_empty() {
                    Some("where")
                } else if i.weight.is_some() {
                    Some("weighted")
                } else if !i.order_by.is_empty() {
                    Some("order_by")
                } else if i.ordered
                    && matches!(
                        language,
                        "angelscript_unreal"
                            | "typescript"
                            | "lua_table"
                            | "gdscript"
                            | "go"
                            | "python"
                    )
                {
                    Some("ordered range")
                } else {
                    None
                };
                if let Some(feature) = missing {
                    report(p.unsupported_index, &t.name, &i.name, feature)?;
                }
            }
            if let Some(raw) = self.meta.table(&t.name) {
                for fk in t.foreign_keys {
                    if unreal {
                        report(p.unsupported_relation, &t.name, &fk.name, "relation")?;
                    }
                    if let Some(reverse) = raw
                        .foreign_keys
                        .iter()
                        .find(|k| k.name == fk.name)
                        .and_then(|k| k.declared_at.reverse_field())
                    {
                        report(p.unsupported_relation, &t.name, reverse, "reverse_field")?;
                    }
                }
            }
        }
        Ok(warnings)
    }
}
