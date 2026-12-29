# Editing sources

Follow imports to the table declaration. Check field types, defaults, indexes,
foreign keys, target filters and validators before choosing a value. Inspect
the configured data files, sheet names and mappings. Check all contributing
sources for duplicate keys and overrides.

Edit the authoritative CSV or XLSX for value changes. Preserve encoding, header
rows, formulas, unrelated sheets and text keys with leading zeros. For schema
changes update Meta and the affected source columns together. Check existing
project conventions for list delimiters and expanded structures.

Keep generated runtime files and code out of manual edits. Validate affected
client and server targets separately, since their visible fields can differ.

## Mixed projects and VS Code

Identify the entry from the build command. A YAML or CFS file may only declare
types. Pass the actual entry to `--project`, keep extensions on relative imports
and check visibility from the file using each name. Follow direct imports there
before adding a declaration. A transitive dependency alone does not expose it.

For static CFS highlighting without navigation, check workspace trust, the
matching CLI on PATH or `configforge.languageServer.path`, and the selected
project (`configforge.languageServer.projects` for nested entries). Respect the
user's trust settings. Save schema and data edits before running
`ConfigForge: Validate Project Data and Assets`. Refresh the data index after
asset changes and rerun validation.

Review CSV fixes in context, including the individual list element or JSON
branch. The Excel preview only copies suggestions. Verify the original sheet,
row and column before updating the workbook. Recheck saved inputs with the
pinned CLI for each affected target and tag set. Editor references alone cannot
establish that a key is safe to remove.
