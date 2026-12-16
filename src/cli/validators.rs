// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{CliDiagnosticFormat, cli_option_error};
use crate::validation::catalog::{self, COMMON, Entry, Parameter};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::{self, Write};

#[derive(Debug, Parser)]
#[command(
    bin_name = "config-forge validators",
    about = "Browse built-in validators without loading a project"
)]
pub(super) struct Validators {
    #[command(subcommand)]
    command: Action,
    /// Output format. Markdown includes the complete parameter reference.
    #[arg(long, value_enum, default_value = "human", global = true)]
    format: Format,
    #[arg(long, value_enum, default_value = "human", global = true)]
    diagnostic_format: CliDiagnosticFormat,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// List explicitly configurable validators in alphabetical order.
    List {
        #[arg(long, value_enum)]
        scope: Option<Scope>,
    },
    /// Show one validator's parameters, defaults and TOML example.
    Describe { kind: String },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Format {
    Human,
    Json,
    Markdown,
}
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Scope {
    Field,
    Record,
    Table,
}

impl Validators {
    pub(super) fn diagnostics(&self) -> CliDiagnosticFormat {
        if matches!(self.format, Format::Json) {
            CliDiagnosticFormat::Json
        } else {
            self.diagnostic_format
        }
    }

    pub(super) fn execute(self) -> anyhow::Result<bool> {
        let mut entries = catalog::entries();
        let single = match self.command {
            Action::List { scope } => {
                if let Some(scope) = scope.and_then(|s| s.to_possible_value()) {
                    entries.retain(|entry| entry.scope == scope.get_name());
                }
                false
            }
            Action::Describe { kind } => {
                entries.retain(|entry| entry.rule.kind == kind);
                if entries.is_empty() {
                    return Err(cli_option_error(
                        format!("Unknown validator `{kind}`. Run config-forge validators list."),
                        kind,
                        "a built-in validator kind",
                    )
                    .into());
                }
                true
            }
        };
        let mut out = io::stdout().lock();
        match self.format {
            Format::Json => {
                let json = if single {
                    serde_json::json!({"schema_version":1,"common_parameters":COMMON,"validator":entries[0]})
                } else {
                    serde_json::json!({"schema_version":1,"common_parameters":COMMON,"validators":entries})
                };
                serde_json::to_writer_pretty(&mut out, &json)?;
                writeln!(out)?;
            }
            Format::Human if !single => {
                for entry in entries {
                    writeln!(
                        out,
                        "{:<22} {:<7} {}",
                        entry.rule.kind, entry.scope, entry.rule.summary
                    )?;
                }
            }
            _ => reference(&mut out, &entries, matches!(self.format, Format::Markdown))?,
        }
        Ok(true)
    }
}

fn reference(out: &mut impl Write, entries: &[Entry], markdown: bool) -> io::Result<()> {
    if markdown {
        writeln!(
            out,
            "# ConfigForge validator reference\n\n## Common parameters\n"
        )?;
        parameters(out, COMMON, true)?;
    }
    for entry in entries {
        if markdown {
            writeln!(out, "\n## `{}` ({})\n", entry.rule.kind, entry.scope)?;
        } else {
            writeln!(
                out,
                "{} ({})\n[[{}]]",
                entry.rule.kind, entry.scope, entry.declaration
            )?;
        }
        writeln!(out, "{}\n", entry.rule.summary)?;
        if !markdown {
            writeln!(out, "Common parameters:")?;
            parameters(out, COMMON, false)?;
            writeln!(out, "\nRule parameters:")?;
        }
        parameters(out, entry.rule.parameters, markdown)?;
        if markdown {
            writeln!(out, "\n```toml\n{}\n```", entry.example)?;
        } else {
            writeln!(out, "\nExample:\n{}", entry.example)?;
        }
    }
    Ok(())
}

fn parameters(out: &mut impl Write, params: &[Parameter], markdown: bool) -> io::Result<()> {
    if params.is_empty() {
        return writeln!(out, "No rule-specific parameters.");
    }
    for p in params {
        let mark = if markdown { "`" } else { "" };
        write!(
            out,
            "- {mark}{}{mark} ({}, {})",
            p.name,
            p.ty,
            if p.required { "required" } else { "optional" }
        )?;
        if let Some(default) = p.default {
            write!(out, ", default {mark}{default}{mark}")?;
        }
        if !p.choices.is_empty() {
            write!(
                out,
                ", choices {mark}{}{mark}",
                p.choices.join(&format!("{mark}, {mark}"))
            )?;
        }
        writeln!(out)?;
    }
    Ok(())
}
