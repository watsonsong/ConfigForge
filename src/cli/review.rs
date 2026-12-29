// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{CliDiagnosticFormat, ExecutionOptions};
use clap::Parser;
use std::{io::Write, path::PathBuf};

fn print_json(value: &impl serde::Serialize) -> anyhow::Result<()> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

#[derive(Debug, Parser)]
#[command(
    bin_name = "config-forge snapshot",
    about = "Print a target's visible records and dependencies as JSON"
)]
pub(super) struct Snapshot {
    #[arg(long, default_value = "ConfigForge.toml")]
    project: PathBuf,
    /// Require relative imports inside the project directory.
    #[arg(long)]
    restrict_imports: bool,
    #[arg(long)]
    target: String,
    #[arg(long = "tag")]
    tags: Vec<String>,
    #[arg(long)]
    jobs: Option<usize>,
    #[arg(long)]
    serial: bool,
    #[arg(long, value_enum, default_value = "human")]
    pub(super) diagnostic_format: CliDiagnosticFormat,
}

impl Snapshot {
    pub(super) fn execute(self, registry: &crate::FrontendRegistry) -> anyhow::Result<bool> {
        let execution = ExecutionOptions::from_cli(self.jobs, None, None, self.serial)?;
        print_json(&crate::build::snapshot(
            super::loader(registry, self.restrict_imports),
            &self.project,
            &self.target,
            &self.tags,
            execution.jobs,
        )?)?;
        Ok(true)
    }
}

#[derive(Debug, Parser)]
#[command(
    bin_name = "config-forge diff",
    about = "Compare target snapshots and trace incoming references as JSON"
)]
pub(super) struct Diff {
    #[arg(long)]
    baseline: PathBuf,
    #[arg(long)]
    current: PathBuf,
    #[arg(long, default_value_t=8, value_parser=clap::value_parser!(u8).range(1..=64))]
    depth: u8,
    #[arg(long)]
    fail_on_change: bool,
    #[arg(long, value_enum, default_value = "human")]
    pub(super) diagnostic_format: CliDiagnosticFormat,
}

impl Diff {
    pub(super) fn execute(self) -> anyhow::Result<bool> {
        let baseline = crate::build::read_snapshot(&self.baseline)?;
        let current = crate::build::read_snapshot(&self.current)?;
        let report = baseline.compare(&current, self.depth)?;
        print_json(&report)?;
        Ok(!self.fail_on_change || report["changed"] == false)
    }
}

#[derive(Debug, Parser)]
#[command(
    bin_name = "config-forge impact",
    about = "Trace incoming references to one snapshot record as JSON"
)]
pub(super) struct Impact {
    #[arg(long)]
    current: PathBuf,
    #[arg(long)]
    table: String,
    /// Repeat in primary index order. Omit for an object table.
    #[arg(long, allow_negative_numbers = true)]
    key: Vec<String>,
    #[arg(long, default_value_t=8, value_parser=clap::value_parser!(u8).range(1..=64))]
    depth: u8,
    #[arg(long, value_enum, default_value = "human")]
    pub(super) diagnostic_format: CliDiagnosticFormat,
}

impl Impact {
    pub(super) fn execute(self) -> anyhow::Result<bool> {
        let snapshot = crate::build::read_snapshot(&self.current)?;
        print_json(&snapshot.impact(self.table, self.key, self.depth)?)?;
        Ok(true)
    }
}
