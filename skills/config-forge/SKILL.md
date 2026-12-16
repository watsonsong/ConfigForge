---
name: config-forge
description: Edit, validate, troubleshoot or export game configuration in a ConfigForge project with ConfigForge.toml, Meta definitions and CSV or XLSX sources. Use for project data and schema work, not development of the Rust CLI itself.
---

# ConfigForge

Locate the project's pinned executable and check `config-forge --version`. Read
ConfigForge.toml, its imports, the selected target's exports and any tag overrides.
Use the project's actual target names and paths. If several targets are affected,
validate each. Examples are a separate download and are never required.

Read [source and schema guidance](references/sources.md) before editing.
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
