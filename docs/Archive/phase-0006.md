# Phase 0006 Developer Log — ObjectTable Multi-source / Override Sources Stabilization

## Timebox

- Approximate period: after `phase-0005` through 2026-06-14.
- Snapshot range observed locally:
  - after schema docs and builtin Color / Vector stabilization;
  - through ObjectTable CSV `sources` / `override_sources` promotion to Stable.

## Scope

Phase 0006 focused on moving `override_sources` from an Implemented MVP centered on CollectionTable row override to a Stable CSV contract that also covers ObjectTable multi-source materialization.

The major work was:

- allow ObjectTable to declare CSV `sources` and `override_sources` while preserving existing ObjectTable restrictions around indexes, row export, fragments, polymorphic mode, and FK target use;
- extend source planning so ObjectTable source refs use the `ObjectKeyValueRows` layout, default `data_start_row = 2`, empty override primary keys, and target-tag filtering for override sources;
- materialize ObjectTable base sources with field-path split merge into one singleton object;
- apply ObjectTable override sources as exact field-path patches against already-materialized base fields;
- preserve key-level source trace so validation errors for patched fields point at the override CSV key row;
- update standard project fixtures and CLI integration coverage to exercise default and tag-gated ObjectTable override output;
- promote the Design / Implementation documentation status for CSV `override_sources` to Stable and remove the completed TODO.

This log is historical context. The canonical behavior remains in `docs/Design/`, `docs/Implementation/`, and `docs/Tech/`.

## Key Decisions and Rationale

### 1. ObjectTable Multi-source Means Field-path Split Merge

Decision:

- Treat every ObjectTable source as a singleton object fragment expressed by field paths.
- Merge base sources only when their field paths are disjoint.

Rationale:

- ObjectTable has no record identity or primary index; field path is the natural address for a constant object value.
- Disjoint merge avoids ambiguity and gives duplicate field paths a clear error with a clear fix: move replacement values to `override_sources`.

Source material:

- `src/data/loader.rs`
- `src/data/tests.rs`
- `docs/Design/04-meta-model.md`
- `docs/Implementation/05-data-module-detail-design.md`

### 2. ObjectTable Override Is Patch-only, Not Upsert

Decision:

- Override sources may only patch field paths that already exist after base materialization.
- Missing target paths are errors.

Rationale:

- Allowing patch sources to add new paths would blur base split merge, target-specific base materialization, and override semantics.
- Patch-only behavior keeps target-gated hotfixes safe and predictable.

Source material:

- `src/data/loader.rs`
- `src/data/tests.rs`
- `tests/fixtures/standard_project/meta/misc.toml`

### 3. Cell Source Trace Owns ObjectTable Diagnostic Location

Decision:

- Store the physical source path in `CellSourceInfo` and prefer cell source over singleton row source for field-level validation diagnostics.
- Retag ObjectTable cells during merge and override so the final materialized value carries its true source.

Rationale:

- After multi-source merge, a singleton `RowSourceInfo` can no longer represent the source of every field in the object.
- Designers need invalid override values to point to the override file/key row, not to the first base source or logical row fallback.

Source material:

- `src/data/model.rs`
- `src/data/csv.rs`
- `src/validation/table.rs`
- `src/validation/tests.rs`

### 4. Stable Scope Remains CSV-only

Decision:

- Promote `override_sources` to Stable for CSV CollectionTable and CSV ObjectTable behavior only.
- Keep non-CSV providers, base source `export_when`, CollectionTable split merge, and override upsert out of scope.

Rationale:

- The implemented behavior now has end-to-end tests and fixture coverage.
- Expanding providers or base target selection would add new caching and materialization contracts that should be designed separately.

Source material:

- `docs/Design/README.md`
- `docs/Design/03-configuration.md`
- `docs/Implementation/10-build-module-detail-design.md`
