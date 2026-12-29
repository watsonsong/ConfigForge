---
name: config-forge
description: Edit, validate, troubleshoot or export game configuration in a ConfigForge project with TOML, YAML or CFS entry files, indexes, Meta definitions and CSV or XLSX sources. Use for project data and schema work, not development of the Rust CLI itself.
---

# ConfigForge

Use the complete config-forge directory from the matching Skill ZIP or platform
package, including agents and references. If the CLI and Skill come from different
builds, check the installed help and schemas before relying on an example.

Locate the project's pinned executable and check `config-forge --version`. Read
the selected project entry (default ConfigForge.toml, explicit --project for .yaml, .yml or .cfs), its direct imports, the selected target's exports and any tag overrides.
Use the project's actual target names and paths. If several targets are affected,
validate each. Examples are a separate download and are never required.

## Check the installed configuration contract

Keep each file in its current format. The CLI selects the parser by extension
for both the entry and its imports. Use `.toml`, `.yaml`, `.yml` or `.cfs`.
An unknown or missing extension is an error. Use `--project` for nondefault
entry files. Check every field option against the installed schema or CLI.
Remove unsupported properties only after confirming what the author intended.
Before editing TOML, query the relevant schema from the pinned CLI. Use
`project` for ConfigForge.toml and imports (including fragments with assets),
`meta` for pure Meta declarations, and `validator` for a single rule object.
Use the validator catalog to check scope, parameters and examples. For YAML use yaml-project or yaml-meta. For CFS (.cfs), follow local
declarations and validate with the CLI. Replace
`range` with the relevant kind. These queries work without a project.

```sh
config-forge schema project
config-forge schema meta
config-forge schema validator
config-forge schema yaml-project
config-forge schema yaml-meta
config-forge validators list
config-forge validators describe range
```

For editor setup, inspect existing Taplo and YAML schema associations. For
VS Code diagnostics and mixed imports, see [source guidance](references/sources.md). Keep
schema files synchronized with the project's CLI version. Schema checks
cannot resolve imports, foreign keys or source values. Verify with a dry run.

## Edit and validate the project

Read [source and schema guidance](references/sources.md) before editing.
For indexes, query selection, weighted draws, runtime lookup failures and
generated table documentation, read [index guidance](references/indexes.md).
Check key order, missing values, generated names and target visibility before
editing. Report export, compilation or module load, and query checks separately.
For deletion or key changes, query references **before** changing the source.
An empty result covers only declared direct foreign keys visible to that target.
Repeat `--key` in index order for composite keys.

These commands run from the optional standard example directory. Substitute the
real project, target, table and key. Use a trusted toolchain for doctor, which
checks prerequisites and may invoke version probes.

```sh
config-forge doctor --project ConfigForge.toml --target client --scope export
config-forge refs --project ConfigForge.toml --target client --table classes --key 1 --diagnostic-format json
config-forge --project ConfigForge.toml --target client --dry-run --diagnostic-format json
```

Check exit status. Read JSON errors on stderr and successful refs results on
stdout. For argument errors check command help. For validation errors trace the
reported table, field and record to the source, correct the cause and repeat
the dry run. Dry runs suppress generated files and reports. Omit explicit
`--trace-tasks` to avoid writing a trace.

When export is requested, review configured output paths and rerun the verified
build without `--dry-run`. Report targets checked, files written and unresolved
diagnostics. Do not claim that a dry run updated runtime data.
