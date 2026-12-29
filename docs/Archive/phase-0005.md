# Phase 0005 Developer Log — Schema Docs Stabilization and Builtin Color / Vector Value Types

## Timebox

- Approximate period: after `phase-0004` through 2026-06-14.
- Snapshot range observed locally:
  - after the Phase 0004 backend/runtime reader expansion;
  - through the current Color / Vector builtin value type completion work before the phase log commit.

## Scope

Phase 0004 left ConfigForge with a broad multi-language codegen matrix, sink-first artifact output, and C# / Java runtime reader templates. Phase 0005 focused on two product-quality tracks:

- stabilize schema documentation as a first-class collaboration artifact;
- finish the remaining `color` / `vector` builtin value type work across validation, reporting, codegen mappings, standard fixtures, and documentation.

The major work was:

- lock down schema doc behavior and output quality for target-aware table docs;
- remove stale schema-doc TODOs after current behavior was documented as stable;
- add Color / Vector builtin validators and validation report enrichment;
- carry Color / Vector schema metadata into the CodeModel IR for backend mapping decisions;
- add engine/profile mapping support for C#, C++, Java, TypeScript Cocos Creator, and Unreal C++ defaults;
- add standard project C# Unity / .NET targets and CLI integration coverage;
- update design and implementation docs so Color / Vector builtin value types are no longer described as unimplemented;
- delete the completed Color / Vector TODO after all remaining steps were closed.

This log is historical context. The canonical behavior remains in `docs/Design/`, `docs/Implementation/`, and `docs/Tech/`.

## Key Decisions and Rationale

### 1. Schema Metadata Should Travel with Validation Reports

Decision:

- Enrich designer-facing validation report issues with schema metadata for builtin value fields.
- Render the metadata in Markdown, CSV, and HTML reports.

Rationale:

- Color / Vector failures are much easier to understand when the report shows source format, channel range, color space, vector components, and units.
- Report generation already has access to linked Meta in build export flow, so the enrichment can be centralized instead of repeated per renderer.

Source material:

- `src/validation/report/model.rs`
- `src/validation/report/render.rs`
- `src/generator/validation_report/mod.rs`
- `src/validation/report/tests.rs`

### 2. Builtin Validators Should Compile Against Field Metadata

Decision:

- Add dedicated `color` and `vector` builtin validator factories.
- Validate configuration against the field type and field metadata before evaluating data rows.

Rationale:

- Generic range checks cannot express Color alpha policy, channel policy, or vector magnitude cleanly.
- Compile-time metadata checks prevent misleading runtime failures, for example a normalized color validator attached to a byte-channel field.

Source material:

- `src/validation/builtins/color.rs`
- `src/validation/builtins/vector.rs`
- `src/validation/registry.rs`
- `src/validation/tests.rs`

### 3. Codegen Must Use CodeModel Metadata, Not Meta Re-parsing

Decision:

- Store Color / Vector options on `CodeField::builtin_options`.
- Let backends consume `CodeBuiltinFieldOptions` when they need mapping or decode behavior.

Rationale:

- CodeModel is the language-neutral boundary for code generation.
- Backends should not re-derive engine mapping details from raw Meta fields, and should not infer byte-vs-normalized color behavior from target type names.

Source material:

- `src/code_artifact/ir.rs`
- `src/code_artifact/tests.rs`
- `src/generator/csharp/types.rs`

### 4. Profiles Provide Defaults; Type Mappings Provide Escape Hatches

Decision:

- Keep profile defaults for common engines and language ecosystems.
- Add explicit override tables for C#, C++, and Java, plus Cocos import path configuration for TypeScript.

Rationale:

- Most projects want a zero-config path for common targets such as .NET, Unity, Unreal, and Cocos Creator.
- Engine teams and server tooling often use custom math/color libraries, so generated API types need safe, explicit override points.
- Keeping overrides at target/export config level preserves Meta as engine-neutral schema.

Source material:

- `src/generator/csharp/mod.rs`
- `src/generator/cpp/mod.rs`
- `src/generator/java/mod.rs`
- `src/generator/typescript/mod.rs`
- `docs/Design/03-configuration.md`

### 5. Standard Fixture Targets Should Prove Real Build Paths

Decision:

- Add `client_unity` and `server_dotnet` targets to the standard project fixture.
- Cover both targets through CLI integration tests instead of only backend unit tests.

Rationale:

- Backend unit tests prove code snippets, but standard fixture targets prove Project config, target filtering, export task parsing, generated file writing, and real fixture schema/data all work together.
- Unity and .NET are representative client/server C# profiles for Color / Vector mapping coverage.

Source material:

- `tests/fixtures/standard_project/ConfigForge.toml`
- `tests/cli_integration/standard_project.rs`
