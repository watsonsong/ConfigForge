// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod lsp;
mod review;
mod validators;

use std::{fs, io::Write, path::PathBuf, process::ExitCode};

use clap::{Parser, ValueEnum};
use serde::Serialize;

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity,
    build::{
        ArtifactWriteMode, BuildOptions, DesignerReportFormat, ExecutionOptions, TraceWrite,
        ValidationReportExportConfig, build_target_with_trace,
    },
    diagnostic::code::CF_BUILD_INVALID_OPTION,
};

#[derive(Debug, Parser)]
#[command(
    name = "config-forge",
    version = option_env!("CONFIG_FORGE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
    after_help = "Check project prerequisites with config-forge doctor --help. Query incoming references with config-forge refs --help. Browse rules with config-forge validators --help. Format CFS files with config-forge fmt --help. Start the CFS language server with config-forge lsp --stdio. Generate TOML and YAML schemas with config-forge schema --help.\n\nAI agents: read skills/config-forge/SKILL.md relative to the executable directory in the distribution package."
)]
#[command(about = "Validate and export designer-authored game data", long_about = None)]
struct Cli {
    /// Path to ConfigForge project config.
    #[arg(long)]
    project: PathBuf,
    #[command(flatten)]
    loading: LoadOptions,
    /// Target to build. Repeat for multiple targets.
    #[arg(
        long,
        required_unless_present = "all_targets",
        conflicts_with = "all_targets"
    )]
    target: Vec<String>,
    /// Build every target in project declaration order.
    #[arg(long)]
    all_targets: bool,
    /// Additional target tag for this build. Can be provided multiple times.
    #[arg(long = "tag")]
    extra_tags: Vec<String>,
    /// CPU worker count for parsing, validation, codegen and serialization.
    #[arg(long)]
    jobs: Option<usize>,
    /// Run with one CPU worker, overriding --jobs.
    #[arg(long)]
    serial: bool,
    /// Execute the full build plan without writing artifacts (including reports).
    /// Explicit trace output is still written.
    #[arg(long)]
    dry_run: bool,
    /// Artifact write mode (default temp-commit). Direct writes may leave partial output.
    #[arg(long, value_enum)]
    write_mode: Option<CliWriteMode>,
    /// Write build tracing / metrics as JSON to this path.
    #[arg(long)]
    trace_tasks: Option<PathBuf>,
    /// Export an additional validation report in the selected format.
    #[arg(long, value_enum)]
    report: Option<CliReportFormat>,
    /// Validation report file path; does not override project artifact directories.
    #[arg(long, value_name = "FILE")]
    report_output: Option<PathBuf>,
    /// Optional title for the exported validation report.
    #[arg(long)]
    report_title: Option<String>,
    /// Format used for top-level CLI diagnostics on failure.
    #[arg(long, value_enum, default_value = "human")]
    diagnostic_format: CliDiagnosticFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CliWriteMode {
    Direct,
    TempCommit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CliReportFormat {
    Html,
    Markdown,
    Json,
    Csv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CliDiagnosticFormat {
    Human,
    Json,
}

impl From<CliReportFormat> for DesignerReportFormat {
    fn from(format: CliReportFormat) -> Self {
        match format {
            CliReportFormat::Html => Self::Html,
            CliReportFormat::Markdown => Self::Markdown,
            CliReportFormat::Json => Self::Json,
            CliReportFormat::Csv => Self::Csv,
        }
    }
}

impl From<CliWriteMode> for ArtifactWriteMode {
    fn from(mode: CliWriteMode) -> Self {
        match mode {
            CliWriteMode::Direct => Self::Direct,
            CliWriteMode::TempCommit => Self::TempCommit,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "config-forge doctor",
    bin_name = "config-forge doctor",
    about = "Check selected project inputs and toolchains without publishing artifacts"
)]
struct Doctor {
    #[arg(long, default_value = "ConfigForge.toml")]
    project: PathBuf,
    #[command(flatten)]
    loading: LoadOptions,
    #[arg(long, conflicts_with = "all_targets")]
    target: Option<String>,
    #[arg(long)]
    all_targets: bool,
    #[arg(long = "tag")]
    tags: Vec<String>,
    /// Export checks project inputs only. Runtime also probes generated-code toolchains.
    #[arg(long, value_enum, default_value = "runtime")]
    scope: Scope,
    #[arg(long, value_enum, default_value = "human")]
    diagnostic_format: CliDiagnosticFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
enum Scope {
    Export,
    Runtime,
}

#[derive(Debug, Parser)]
#[command(
    name = "config-forge refs",
    bin_name = "config-forge refs",
    about = "Find direct incoming foreign keys without writing artifacts"
)]
struct Refs {
    #[arg(long, default_value = "ConfigForge.toml")]
    project: PathBuf,
    #[command(flatten)]
    loading: LoadOptions,
    #[arg(long)]
    target: String,
    #[arg(long = "tag")]
    tags: Vec<String>,
    #[arg(long)]
    table: String,
    /// Primary key component. Repeat in index order for composite keys.
    #[arg(long, required = true, allow_negative_numbers = true)]
    key: Vec<String>,
    #[arg(long)]
    jobs: Option<usize>,
    #[arg(long)]
    serial: bool,
    #[arg(long, value_enum, default_value = "human")]
    diagnostic_format: CliDiagnosticFormat,
}

impl Refs {
    fn execute(self, registry: &crate::FrontendRegistry) -> anyhow::Result<bool> {
        let execution = ExecutionOptions::from_cli(self.jobs, self.serial)?;
        let hits = crate::build::query_references(
            self.loading.loader(registry),
            &self.project,
            &self.target,
            &self.tags,
            execution.jobs,
            &self.table,
            &self.key,
        )?;
        if self.diagnostic_format == CliDiagnosticFormat::Json {
            println!(
                "{}",
                serde_json::json!({"schema_version":1,"status":"success","target":self.target,"table":self.table,"key":self.key,"references":hits})
            );
        } else {
            println!(
                "{} {:?}: {} incoming references",
                self.table,
                self.key,
                hits.len()
            );
            for hit in hits {
                let loc = hit.location;
                println!(
                    "{} [{}] {} via {} ({}:{})",
                    loc.table.as_deref().unwrap_or_default(),
                    hit.record_key,
                    loc.field.as_deref().unwrap_or_default(),
                    hit.relation,
                    loc.source_path.unwrap_or_default().display(),
                    loc.source_row_number.unwrap_or_default()
                );
            }
        }
        Ok(true)
    }
}

#[derive(Debug, Parser)]
#[command(
    bin_name = "config-forge schema",
    about = "Print a self-contained draft-07 JSON Schema for TOML or YAML input to stdout"
)]
struct Schema {
    #[arg(value_enum)]
    document: SchemaInput,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SchemaInput {
    /// Domain YAML project or imported fragment.
    YamlProject,
    /// Standalone domain YAML Meta.
    YamlMeta,
    /// ConfigForge.toml or an imported project fragment.
    Project,
    /// Standalone Meta definitions, without project settings.
    Meta,
    /// A single validator object, without the enclosing TOML table.
    Validator,
}

impl Schema {
    fn execute(self) -> anyhow::Result<bool> {
        use crate::config_schema::{Document, generate};
        let doc = match self.document {
            SchemaInput::YamlProject => Document::YamlProject,
            SchemaInput::YamlMeta => Document::YamlMeta,
            SchemaInput::Project => Document::Project,
            SchemaInput::Meta => Document::Meta,
            SchemaInput::Validator => Document::Validator,
        };
        let mut out = std::io::stdout().lock();
        serde_json::to_writer_pretty(&mut out, &generate(doc))?;
        writeln!(out)?;
        Ok(true)
    }
}

#[derive(Debug, clap::Args)]
struct LoadOptions {
    /// Require relative imports inside the project directory.
    #[arg(long)]
    restrict_imports: bool,
    /// Also require all data and asset roots to be relative, existing project directories.
    #[arg(long)]
    isolate_inputs: bool,
}
impl LoadOptions {
    fn loader<'a>(&self, registry: &'a crate::FrontendRegistry) -> crate::ProjectLoader<'a> {
        let mut loader = crate::ProjectLoader::new(registry);
        if self.restrict_imports {
            loader = loader.restrict_imports();
        }
        if self.isolate_inputs {
            loader = loader.isolate_inputs();
        }
        loader
    }
}
#[derive(Parser)]
#[command(bin_name = "config-forge frontends")]
struct Frontends {
    #[arg(long, required = true)]
    json: bool,
}
#[derive(Parser)]
#[command(bin_name = "config-forge inputs")]
struct Inputs {
    #[arg(long)]
    project: std::path::PathBuf,
    #[arg(long, required = true)]
    json: bool,
    #[command(flatten)]
    loading: LoadOptions,
}
#[derive(Parser)]
#[command(
    bin_name = "config-forge lsp",
    about = "Serve CFS editor requests over standard input/output"
)]
struct Lsp {
    /// Use LSP framing over stdin and stdout.
    #[arg(
        long,
        required_unless_present_any = ["check_project", "index_data"],
        conflicts_with_all = ["check_project","index_data"]
    )]
    stdio: bool,
    /// Validate saved schema defaults and data for all targets, emitting editor JSON.
    #[arg(long)]
    check_project: Option<PathBuf>,
    /// Index saved data cells, enum declarations, foreign keys and asset candidates.
    #[arg(long, conflicts_with = "check_project")]
    index_data: Option<PathBuf>,
}
#[derive(Parser)]
#[command(bin_name = "config-forge fmt", about = "Format a CFS module in place")]
struct Format {
    /// Fail if the file needs formatting, without writing it.
    #[arg(long)]
    check: bool,
    file: PathBuf,
}

enum Request {
    Format(Format),
    Lsp(Lsp),
    Inputs(Inputs),
    Frontends,
    Snapshot(review::Snapshot),
    Diff(review::Diff),
    Impact(review::Impact),
    Schema(Schema),
    Validators(validators::Validators),
    Refs(Refs),
    Build(Cli),
    Doctor(Doctor),
}
impl Request {
    fn parse(args: &[std::ffi::OsString]) -> Result<Self, clap::Error> {
        if args.get(1).is_some_and(|s| s == "fmt") {
            Format::try_parse_from(&args[1..]).map(Self::Format)
        } else if args.get(1).is_some_and(|s| s == "lsp") {
            Lsp::try_parse_from(&args[1..]).map(Self::Lsp)
        } else if args.get(1).is_some_and(|s| s == "inputs") {
            Inputs::try_parse_from(&args[1..]).map(Self::Inputs)
        } else if args.get(1).is_some_and(|s| s == "frontends") {
            Frontends::try_parse_from(&args[1..]).map(|_| Self::Frontends)
        } else if args.get(1).is_some_and(|s| s == "snapshot") {
            review::Snapshot::try_parse_from(&args[1..]).map(Self::Snapshot)
        } else if args.get(1).is_some_and(|s| s == "diff") {
            review::Diff::try_parse_from(&args[1..]).map(Self::Diff)
        } else if args.get(1).is_some_and(|s| s == "impact") {
            review::Impact::try_parse_from(&args[1..]).map(Self::Impact)
        } else if args.get(1).is_some_and(|s| s == "schema") {
            Schema::try_parse_from(&args[1..]).map(Self::Schema)
        } else if args.get(1).is_some_and(|s| s == "validators") {
            validators::Validators::try_parse_from(&args[1..]).map(Self::Validators)
        } else if args.get(1).is_some_and(|s| s == "refs") {
            Refs::try_parse_from(&args[1..]).map(Self::Refs)
        } else if args.get(1).is_some_and(|s| s == "doctor") {
            Doctor::try_parse_from(&args[1..]).map(Self::Doctor)
        } else {
            Cli::try_parse_from(args).map(Self::Build)
        }
    }
    fn execute(self, registry: &crate::FrontendRegistry) -> anyhow::Result<bool> {
        match self {
            Self::Format(cli) => lsp::format_file(&cli.file, cli.check),
            Self::Inputs(cli) => {
                let (_, audit) = crate::ProjectConfig::inspect_imports(
                    &cli.project,
                    cli.loading.loader(registry),
                )?;
                println!(
                    "{}",
                    serde_json::to_string(
                        &serde_json::json!({"modules":audit.files,"roots":audit.roots})
                    )?
                );
                Ok(true)
            }
            Self::Lsp(Lsp {
                index_data: Some(path),
                ..
            }) => lsp::index_data(&path, registry),
            Self::Lsp(options) => match options.check_project {
                Some(path) => lsp::check_project(&path, registry),
                None => lsp::run(),
            },
            Self::Frontends => {
                println!(
                    "{}",
                    serde_json::to_string(&registry.descriptors().collect::<Vec<_>>())?
                );
                Ok(true)
            }
            Self::Schema(cli) => cli.execute(),
            Self::Snapshot(cli) => cli.execute(registry),
            Self::Diff(cli) => cli.execute(),
            Self::Impact(cli) => cli.execute(),
            Self::Build(cli) => run_with_args(cli, registry).map(|_| true),
            Self::Validators(cli) => cli.execute(),
            Self::Refs(cli) => cli.execute(registry),
            Self::Doctor(cli) => cli.execute(registry),
        }
    }
}
impl Doctor {
    fn execute(self, registry: &crate::FrontendRegistry) -> anyhow::Result<bool> {
        let checks = crate::build::doctor::inspect(
            self.loading.loader(registry),
            &self.project,
            self.target.as_deref(),
            self.all_targets,
            &self.tags,
            self.scope == Scope::Runtime,
        )?;
        let failed = checks.iter().filter(|c| c.status == "fail").count();
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        let warnings = checks.iter().filter(|c| c.warning.is_some()).count();
        let mut message = format!(
            "{} passed, {failed} failed",
            checks.len() - failed - warnings
        );
        if warnings > 0 {
            message.push_str(&format!(
                ", {warnings} warning{}",
                if warnings == 1 { "" } else { "s" }
            ));
        }
        match self.diagnostic_format {
            CliDiagnosticFormat::Json => {
                let diagnostics = checks
                    .iter()
                    .filter(|c| c.status == "fail" || c.warning.is_some())
                    .map(|c| {
                        if let Some(warning) = &c.warning {
                            return warning.clone();
                        }
                        let mut diagnostic = Diagnostic::new(
                            crate::diagnostic::code::CF_DOCTOR_CHECK_FAILED,
                            DiagnosticSeverity::Error,
                            &c.detail,
                            DiagnosticLocation::default(),
                        )
                        .with_target(&c.target)
                        .with_source(&c.name)
                        .with_domain("build")
                        .with_hint(&c.hint);
                        diagnostic.context.insert("task".into(), c.task.clone());
                        diagnostic
                    })
                    .collect::<Vec<_>>();
                let json = serde_json::json!({
                    "schema_version": 1,
                    "status": if failed == 0 {"ok"} else {"error"},
                    "message": message,
                    "project": self.project,
                    "platform": os,
                    "arch": arch,
                    "scope": self.scope,
                    "checks": checks,
                    "diagnostics": diagnostics,
                });
                if failed == 0 {
                    println!("{json}")
                } else {
                    eprintln!("{json}")
                }
            }
            CliDiagnosticFormat::Human => {
                println!(
                    "ConfigForge Doctor | {os} {arch} | {} | {:?}",
                    self.project.display(),
                    self.scope
                );
                for c in checks {
                    let owner = if c.task.is_empty() {
                        c.target
                    } else {
                        format!("{}/{}", c.target, c.task)
                    };
                    println!(
                        "[{}] {owner} {}  {}",
                        c.status.to_uppercase(),
                        c.name,
                        c.detail
                    );
                    if !c.hint.is_empty() {
                        println!("  {}", c.hint)
                    }
                }
                println!("{message}");
            }
        }
        Ok(failed == 0)
    }
}
pub fn run() -> anyhow::Result<()> {
    let args = std::env::args_os().collect::<Vec<_>>();
    let request = Request::parse(&args).unwrap_or_else(|e| e.exit());
    anyhow::ensure!(
        request.execute(&crate::FrontendRegistry::default())?,
        "project environment checks failed"
    );
    Ok(())
}

/// Execute a CLI request (including argv[0]) with an application registry.
pub fn run_with_registry(
    args: &[std::ffi::OsString],
    registry: &crate::FrontendRegistry,
) -> anyhow::Result<bool> {
    Request::parse(args)?.execute(registry)
}

pub fn run_main() -> ExitCode {
    let args = std::env::args_os().collect::<Vec<_>>();
    let cli = match Request::parse(&args) {
        Ok(cli) => cli,
        Err(error) => {
            let json_option = |option: &str| {
                let inline = std::ffi::OsString::from(format!("{option}=json"));
                args.windows(2)
                    .any(|pair| pair[0] == option && pair[1] == "json")
                    || args.contains(&inline)
            };
            let json = json_option("--diagnostic-format")
                || (args.get(1).is_some_and(|s| s == "validators") && json_option("--format"));
            if error.use_stderr() && json {
                let diagnostic = cli_option_error(
                    error.to_string(),
                    "invalid CLI arguments",
                    "valid CLI arguments",
                );
                render_cli_error(&diagnostic.into(), CliDiagnosticFormat::Json);
            } else {
                let _ = error.print();
            }
            return ExitCode::from(error.exit_code() as u8);
        }
    };
    let diagnostic_format = match &cli {
        Request::Snapshot(c) => c.diagnostic_format,
        Request::Diff(c) => c.diagnostic_format,
        Request::Impact(c) => c.diagnostic_format,
        Request::Format(_)
        | Request::Lsp(_)
        | Request::Inputs(_)
        | Request::Frontends
        | Request::Schema(_) => CliDiagnosticFormat::Human,
        Request::Build(c) => c.diagnostic_format,
        Request::Validators(c) => c.diagnostics(),
        Request::Refs(c) => c.diagnostic_format,
        Request::Doctor(c) => c.diagnostic_format,
    };
    match cli.execute(&crate::FrontendRegistry::default()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            render_cli_error(&error, diagnostic_format);
            ExitCode::FAILURE
        }
    }
}

fn run_with_args(cli: Cli, registry: &crate::FrontendRegistry) -> anyhow::Result<()> {
    let execution = ExecutionOptions::from_cli(cli.jobs, cli.serial)?;
    let artifact_write_mode = if cli.dry_run {
        ArtifactWriteMode::DryRun
    } else {
        cli.write_mode.unwrap_or(CliWriteMode::TempCommit).into()
    };
    let validation_report = match cli.report {
        Some(format) => Some(ValidationReportExportConfig {
            format: format.into(),
            output: cli.report_output.clone().ok_or_else(|| {
                cli_option_error(
                    "--report-output must be set when --report is used".to_owned(),
                    "--report without --report-output",
                    "--report-output file when --report is used",
                )
            })?,
            title: cli.report_title.clone(),
        }),
        None => {
            if cli.report_output.is_some() || cli.report_title.is_some() {
                return Err(cli_option_error(
                    "--report-output and --report-title require --report".to_owned(),
                    "--report-output/--report-title without --report",
                    "--report format when report output options are provided",
                )
                .into());
            }
            None
        }
    };
    // Hold the project lock until the optional trace has also been written.
    let mut publication_lock = None;
    let names = cli.target.iter().map(String::as_str).collect::<Vec<_>>();
    let label = if cli.all_targets {
        "all targets".to_owned()
    } else {
        cli.target.join(", ")
    };
    let build_result = build_target_with_trace(
        cli.loading.loader(registry),
        BuildOptions {
            project_path: &cli.project,
            target_name: &label,
            extra_tags: &cli.extra_tags,
            execution,
            artifact_write_mode,
            validation_report,
        },
        &names,
        cli.trace_tasks.as_deref(),
        &mut publication_lock,
    );
    let output = match build_result {
        Ok(output) => output,
        Err(error) => {
            let trace_result =
                write_trace_if_requested(cli.trace_tasks.as_ref(), &error.trace, error.trace_write);
            return Err(match trace_result {
                Ok(()) => error.error,
                Err(trace_error) => error.error.with_diagnostics(trace_error.diagnostics()),
            }
            .into());
        }
    };
    write_trace_if_requested(cli.trace_tasks.as_ref(), &output.trace, TraceWrite::Replace)
        .map_err(|error| error.with_diagnostics(output.diagnostics.clone()))?;
    if cli.diagnostic_format == CliDiagnosticFormat::Json {
        eprintln!(
            "{}",
            serde_json::to_string_pretty(&CliDiagnosticOutput {
                schema_version: 1,
                status: "success",
                message: format!("target `{}` succeeded", output.trace.target),
                diagnostics: output.diagnostics,
            })?
        );
    } else {
        for warning in output.warnings {
            eprintln!("warning: {warning}");
        }
    }
    if cli.dry_run {
        println!(
            "artifact plan ({} entries):",
            output.artifacts.entries.len()
        );
        for entry in &output.artifacts.entries {
            println!(
                "  {} ({} bytes, written: {})",
                entry.path.display(),
                entry.bytes,
                entry.written
            );
        }
        println!("target `{}` dry-run succeeded", output.trace.target);
    } else {
        if let Some(summary) = output.artifacts.publication {
            println!(
                "temp-commit added={} updated={} unchanged={} removed={} reports={}",
                summary.added, summary.updated, summary.unchanged, summary.removed, summary.reports
            );
        }
        println!("target `{}` built", output.trace.target);
    }
    Ok(())
}

fn cli_option_error(
    message: String,
    current: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_BUILD_INVALID_OPTION,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation::default(),
        )
        .with_source("cli.options")
        .with_domain("build")
        .with_current_value(current)
        .with_expected(expected)
        .with_hint("Check the supplied CLI options and subcommand help."),
    )
}

fn write_trace_if_requested(
    trace_path: Option<&PathBuf>,
    trace: &crate::BuildTrace,
    mode: TraceWrite,
) -> crate::Result<()> {
    if let Some(trace_path) = trace_path {
        let trace_json = serde_json::to_string_pretty(trace)?;
        match mode {
            TraceWrite::Suppress => return Ok(()),
            TraceWrite::CreateNew => fs::File::create_new(trace_path)
                .and_then(|mut f| f.write_all(trace_json.as_bytes())),
            TraceWrite::Replace => fs::write(trace_path, trace_json),
        }
        .map_err(|source| ConfigForgeError::WriteFile {
            path: trace_path.clone(),
            source,
        })?;
    }
    Ok(())
}

fn render_cli_error(error: &anyhow::Error, format: CliDiagnosticFormat) {
    match format {
        CliDiagnosticFormat::Human => eprintln!("error: {error}"),
        CliDiagnosticFormat::Json => match render_error_json(error) {
            Ok(json) => eprintln!("{json}"),
            Err(json_error) => eprintln!(
                "error: failed to serialize diagnostic output: {json_error}; original error: {error}"
            ),
        },
    }
}

fn render_error_json(error: &anyhow::Error) -> serde_json::Result<String> {
    let diagnostics = error
        .downcast_ref::<ConfigForgeError>()
        .map(diagnostics_from_config_error)
        .unwrap_or_default();
    serde_json::to_string_pretty(&CliDiagnosticOutput {
        schema_version: 1,
        status: "error",
        message: error.to_string(),
        diagnostics,
    })
}

fn diagnostics_from_config_error(error: &ConfigForgeError) -> Vec<Diagnostic> {
    error.diagnostics()
}

#[derive(Debug, Serialize)]
struct CliDiagnosticOutput {
    schema_version: u32,
    status: &'static str,
    message: String,
    diagnostics: Vec<Diagnostic>,
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use crate::{
        Diagnostic, DiagnosticLocation, DiagnosticSeverity,
        diagnostic::code::{CF_DATA_INVALID_TYPE, CF_META_DUPLICATE_TABLE_NAME},
        meta::{MetaDiagnostic, MetaDiagnosticCode, meta_diagnostics_to_report},
    };

    use super::*;

    #[test]
    fn json_error_output_preserves_structured_diagnostic_fields() {
        let diagnostic = Diagnostic::new(
            CF_DATA_INVALID_TYPE,
            DiagnosticSeverity::Error,
            "invalid integer",
            DiagnosticLocation {
                table: Some("items".to_owned()),
                field: Some("level".to_owned()),
                row_index: Some(0),
                source_row_number: Some(2),
                source_column_name: Some("level".to_owned()),
                ..DiagnosticLocation::default()
            },
        )
        .with_source("validation.table")
        .with_target("client")
        .with_current_value("abc")
        .with_expected("integer")
        .with_hint("use digits only");
        let error: anyhow::Error = ConfigForgeError::from_diagnostic(diagnostic).into();

        let json = render_error_json(&error).expect("json should render");
        let output: Value = serde_json::from_str(&json).expect("json should parse");

        assert_eq!(output["status"], "error");
        assert_eq!(output["diagnostics"][0]["code"], CF_DATA_INVALID_TYPE);
        assert_eq!(output["diagnostics"][0]["severity"], "error");
        assert_eq!(output["diagnostics"][0]["source"], "validation.table");
        assert_eq!(output["diagnostics"][0]["target"], "client");
        assert_eq!(output["diagnostics"][0]["current_value"], "abc");
        assert_eq!(output["diagnostics"][0]["expected"], "integer");
        assert_eq!(output["diagnostics"][0]["hint"], "use digits only");
        assert_eq!(output["diagnostics"][0]["location"]["table"], "items");
        assert_eq!(
            output["diagnostics"][0]["location"]["source_column_name"],
            "level"
        );
    }

    #[test]
    fn json_error_output_preserves_meta_validation_diagnostics() {
        let mut meta_diagnostic = MetaDiagnostic::new(
            MetaDiagnosticCode::DuplicateTableName,
            "duplicate table `items`",
        );
        meta_diagnostic.location.table = Some("items".to_owned());
        let error: anyhow::Error =
            ConfigForgeError::MetaValidation(meta_diagnostics_to_report(vec![meta_diagnostic]))
                .into();

        let json = render_error_json(&error).expect("json should render");
        let output: Value = serde_json::from_str(&json).expect("json should parse");

        assert_eq!(output["status"], "error");
        assert_eq!(
            output["message"],
            "meta validation failed: meta.validate: Error CF_META_DUPLICATE_TABLE_NAME: duplicate table `items` (table `items`) [检查 [[tables]] 的 name，确保同一 MetaModel 内全局唯一。]"
        );
        assert_eq!(
            output["diagnostics"][0]["code"],
            CF_META_DUPLICATE_TABLE_NAME
        );
        assert_eq!(output["diagnostics"][0]["severity"], "error");
        assert_eq!(
            output["diagnostics"][0]["message"],
            "duplicate table `items`"
        );
        assert_eq!(output["diagnostics"][0]["source"], "meta.validate");
        assert_eq!(output["diagnostics"][0]["domain"], "meta");
        assert_eq!(
            output["diagnostics"][0]["hint"],
            "检查 [[tables]] 的 name，确保同一 MetaModel 内全局唯一。"
        );
        assert_eq!(
            output["diagnostics"][0]["explanation"],
            "Meta 中声明了重复的 table name，导致后续 link 和导出无法稳定解析表引用。"
        );
        assert_eq!(output["diagnostics"][0]["location"]["table"], "items");
    }
}
