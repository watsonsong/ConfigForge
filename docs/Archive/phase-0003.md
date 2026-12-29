# Phase 0003 Developer Log — Runtime Loading Semantics, Export Task Concurrency, and Build Traceability

## Timebox

- Approximate period: after `phase-0002` through 2026-05-31.
- Snapshot commit range observed locally:
  - `11c8939 refactor: narrow public API and remove dead code`
  - through `7ae4e29 fix(build): write traces for failed builds`

## Scope

Phase 0002 moved ConfigForge toward clearer module ownership and a unified artifact writer. Phase 0003 continued that work by tightening runtime loading contracts, expanding export formats and generated access APIs, and making the build pipeline more concurrent and observable without committing to a full general-purpose DAG executor.

The major work was:

- narrow public API and split large implementation areas into more focused modules;
- harden runtime reader contracts and generated loading behavior across Rust, TypeScript, and C++;
- add tag-gated override sources, scalar list fields, ObjectTable foreign keys, and linked-field relation helpers;
- add gettext POT and Lua table export paths, including global i18n integration in generated code and fixture harnesses;
- unify target exports around explicit exporter dependency contracts and target-local execution views;
- split source read planning, introduce an async provider shell, and overlap Meta link with source reading;
- parallelize normalization, validation, exporter artifact generation, and artifact writes where stable ordering can be preserved;
- add bounded artifact write memory controls;
- add stage-level `BuildTrace` / `--trace-tasks` metrics and fix trace correctness for nested exporter failures and failed builds;
- clean canonical docs so they describe current state and future plans, while this file preserves the historical phase context.

This log is historical context. The current canonical behavior is still defined by `docs/Design/`, `docs/Implementation/`, and `docs/Tech/`.

## Key Decisions and Rationale

### 1. Runtime Loading Should Be Schema-driven and Format-agnostic

Decision:

- Keep generated loading APIs bound to runtime reader contracts rather than to ad hoc format-specific parsing in each language generator.
- Tighten reader behavior around cursor use, optional presence, length/decode limits, and C++ harness expectations.
- Add table lazy loading and TypeScript sync loading without changing exporter file contracts.

Rationale:

- Generated code should remain convenient for runtime projects while preserving one source of truth for format semantics.
- Cursor-based and decode-limit-aware readers reduce accidental over-read and denial-of-service risks.
- Lazy loading lets generated access APIs avoid eagerly decoding every table when callers only need a subset.

Source material:

- `docs/Implementation/09-codegen-module-detail-design.md`
- `docs/Implementation/09a-codegen-runtime-reader-contract.md`
- `runtime/`
- Representative commits:
  - `7c17636 perf(runtime): use cursor readers for runtime loading`
  - `1c0ddb6 feat(runtime): add configurable decode limits`
  - `bcbe090 refactor(codegen): make runtime loading format agnostic`
  - `7211f02 feat(codegen): add table lazy loading`
  - `9384d30 feat(codegen): add TypeScript sync loading APIs`

### 2. Target-visible Data Semantics Need First-class Override, List, and Relation Support

Decision:

- Implement tag-gated override sources as part of source planning.
- Support scalar list fields through shared typed-value parsing.
- Support ObjectTable foreign keys and generated linked-field relation helpers.

Rationale:

- Target-specific builds need deterministic source override behavior without requiring separate project files for every tag combination.
- Lists and linked relations are common game configuration shapes; handling them centrally prevents each exporter or generator from inventing separate interpretations.
- ObjectTable foreign keys let singleton configuration objects participate in the same referential integrity model as collection rows where semantics are well-defined.

Source material:

- `docs/Design/04-meta-model.md`
- `docs/Design/05-data-validation.md`
- `docs/Implementation/05-data-module-detail-design.md`
- `docs/Implementation/09g-codegen-index-and-relation-helpers.md`
- `docs/Implementation/11-foreign-key-detail-design.md`
- Representative commits:
  - `ce97c21 docs(data): design tag-gated override sources`
  - `3974d12 feat(data): support tag-gated override sources`
  - `6207d6c feat(meta): support ObjectTable foreign keys`
  - `2bf6032 feat(meta): support scalar list fields`
  - `1ca323d feat(codegen): add Rust linked field relations`
  - `193f775 feat(codegen): add C++ linked field relations`
  - `54fb450 feat(codegen): add TypeScript linked field relations`

### 3. Exporter Dependency Contracts Should Drive Build Branching

Decision:

- Exporters declare whether they need only linked Meta or both Meta and Data.
- Build normalizes target exports into a target-local execution view and can run MetaOnly and MetaAndData work independently where safe.
- Keep `BuildDagNodeKey` and dependency-plan tests as migration scaffolding, but avoid introducing a general DAG scheduler until there is a demonstrated need.

Rationale:

- The old “runtime data first, codegen second” mental model no longer matched mixed targets such as runtime data + codegen + Lua + POT.
- Dependency contracts give build enough information to avoid unnecessary source reads for code-only targets and to parallelize independent branches.
- A full DAG executor would add scheduler complexity before there are enough node types, cancellation/resource-wait requirements, or multi-target reuse cases to justify it.

Source material:

- `docs/Implementation/10-build-module-detail-design.md`
- `docs/Tech/task-system-design.md`
- Representative commits:
  - `817f60c refactor(build): unify target exports and project input`
  - `e5ec050 feat(registry): add exporter dependency contract`
  - `666946e feat(build): add target export DAG executor`
  - `64d2dd1 refactor(build): clarify export dependency contracts`
  - `6e91753 test(build): add DAG migration baseline guards`
  - `74182ef feat(build): add target dependency plan`

### 4. Prefer Deterministic Parallelism Over Maximum Throughput

Decision:

- Parallelize source reads, normalization, validation, exporter planning/generation, and artifact writes only where result order and diagnostics can be stabilized.
- Join or merge parallel results by plan order, declaration order, or stable diagnostic keys.
- Collect validation reports before failing when possible.

Rationale:

- Config build output must be reproducible across local, CI, and platform environments.
- Users should not see nondeterministic first errors just because tasks finish in a different order.
- Collecting more validation reports improves feedback quality without allowing invalid exports to proceed.

Source material:

- `docs/Implementation/05-data-module-detail-design.md`
- `docs/Implementation/06-validation-module-detail-design.md`
- `docs/Implementation/10-build-module-detail-design.md`
- Representative commits:
  - `4846bcd refactor(data): split source read planning`
  - `4df7d01 test(data): harden source read concurrency`
  - `2b3c4bb feat(data): add async provider shell`
  - `cb04dfd feat(build): overlap meta link and source read`
  - `41cd077 feat(validation): parallelize table normalization`
  - `fa8cc5a feat(validation): collect validation reports before failing`
  - `7c097a5 feat(validation): parallelize target view validation`
  - `3a8faba feat(build): parallelize artifact generation`

### 5. Add Artifact Write Memory Bounds Before Streaming Generation

Decision:

- Introduce `ArtifactWriteLimits` and apply it to the artifact writer queue.
- Expose CLI controls for fixed memory limit and available-memory percentage.
- Keep the existing `Vec<Artifact>` generation boundary for now.

Rationale:

- Writer-queue bounds provide an immediate guardrail for large artifact sets without redesigning every exporter as a streaming producer.
- A future streaming generator can reduce generation peak memory, but the bounded writer is still useful as the final back-pressure layer.
- CLI memory controls make the behavior explicit and testable in CI.

Source material:

- `docs/Implementation/07-artifact-module-detail-design.md`
- `docs/Design/06-export-cli.md`
- `docs/Tech/task-system-design.md`
- Representative commit:
  - `56b334e feat(build): bound artifact writes by memory budget`

### 6. Build Traceability Is Valuable Without a Full DAG Executor

Decision:

- Implement stage-level `BuildTrace` and CLI `--trace-tasks <FILE>` first.
- Record stable stage names, relative start, duration, success/failure status, and execution resource settings.
- Return trace on failed stage-oriented builds through `BuildErrorWithTrace` so the CLI can write trace JSON before propagating the original error.

Rationale:

- The current build structure has a small number of meaningful stages; stage-level metrics answer the immediate performance/debugging questions.
- A general executor would only be justified if future work introduces enough node reuse, resource waits, remote cancellation, or multi-target scheduling complexity.
- Failure-path traces are especially useful when diagnosing slow or broken builds; losing trace data on error made the CLI flag much less useful.

Source material:

- `docs/Implementation/10-build-module-detail-design.md`
- `docs/Tech/task-system-design.md`
- Representative commits:
  - `1d8f01f feat(build): add stage trace metrics`
  - `a6b819b fix(build): mark exporter trace failures`
  - `7ae4e29 fix(build): write traces for failed builds`

### 7. i18n and Lua Export Should Use the Same Export Task Model

Decision:

- Add gettext POT export and Lua table export as regular exporter tasks.
- Add generated global i18n function hooks and fixture harness coverage rather than treating i18n as an external post-process.

Rationale:

- Text extraction and Lua embedded-data output are runtime-facing artifacts and should participate in target filtering, artifact path checks, and build ordering like other exporters.
- Keeping them inside the exporter registry validates the dependency-contract model against more than JSON/MessagePack/codegen.

Source material:

- `docs/Implementation/08-exporter-module-detail-design.md`
- `docs/Implementation/09i-lua-embedded-data-generator.md`
- `docs/Design/06-export-cli.md`
- Representative commits:
  - `834f0e2 docs(i18n): design gettext POT data export`
  - `04974d0 feat(i18n): add gettext POT export and translation helpers`
  - `9df1d93 feat(codegen): add i18n global function mode`
  - `6bdc38c test(fixtures): use global i18n in standard project`
  - `dee66ef test(fixtures): load gettext catalogs in global i18n harnesses`
  - `fb11b4d docs(lua): design embedded data generator`
  - `5b90bf7 feat(exporter): add Lua table export`

### 8. Canonical Docs Should Record Current State, Not Historical Phase Progress

Decision:

- Keep `Design/`, `Implementation/`, and `Tech/` documents focused on current state and future planning.
- Move phase history, removed approaches, and rationale snapshots into Archive.
- Update canonical build/task docs to describe stage-level tracing as the completed Phase 12 scope rather than preserving obsolete executor migration status text.

Rationale:

- Historical phase text can mislead future contributors if it sits next to canonical design language.
- Archive preserve why a decision was made without forcing every old plan to remain current.

Source material:

- `AGENTS.md`
- `docs/README.md`
- `docs/Design/README.md`
- `docs/Tech/task-system-design.md`
- Representative commits:
  - `4d03b83 docs: align documentation with current implementation`
  - `7418188 docs: reorganize and align documentation`
  - `396168f docs(tech): document filesystem path conflict limits`
  - `dd0bce8 docs(build): finish target exports cleanup`

## Alternatives Considered or Deferred

### Full General DAG Executor in This Phase

- Considered: replace hand-written target-stage orchestration with a generic DAG executor and scheduler.
- Deferred: current task graph is small enough that a full executor would add complexity without clear immediate benefits. The project kept target-local dependency keys and tests as scaffolding while delivering stage-level traceability first.

### Node-level Tracing and Critical Path Analysis

- Considered: report per-node spans, resource wait time, critical path, and cancellation propagation.
- Deferred: current `BuildTrace` intentionally records only stable stage boundaries. Node-level spans can be added later if a real executor or remote provider cancellation path creates demand.

### Fully Streaming Artifact Generation

- Considered: stream exporter/codegen output directly into a bounded writer pipeline.
- Deferred: bounded write queue limits are in place, but exporters still materialize artifacts. Streaming generation should be paired with exporter API changes and peak-memory instrumentation.

### Remote/Spreadsheet Providers in the Async Shell

- Considered: immediately implement remote or spreadsheet providers on top of the new async provider shell.
- Deferred: local CSV remains the only concrete provider. The shell and concurrency tests prepare the execution model without committing to provider-specific retry, backoff, credential, or cancellation policy.

### Trace Serialization Before CLI Validation

- Considered: make `--trace-tasks` available for failures before build starts, such as invalid CLI resource flags.
- Deferred: current trace is build-stage trace. CLI argument/configuration validation errors that occur before `build_target_with_trace()` do not have a meaningful build trace yet.

## Source Material

Primary canonical documents updated or referenced during this phase:

- `docs/Design/03-configuration.md`
- `docs/Design/04-meta-model.md`
- `docs/Design/05-data-validation.md`
- `docs/Design/06-export-cli.md`
- `docs/Implementation/05-data-module-detail-design.md`
- `docs/Implementation/06-validation-module-detail-design.md`
- `docs/Implementation/07-artifact-module-detail-design.md`
- `docs/Implementation/08-exporter-module-detail-design.md`
- `docs/Implementation/09-codegen-module-detail-design.md`
- `docs/Implementation/09a-codegen-runtime-reader-contract.md`
- `docs/Implementation/09g-codegen-index-and-relation-helpers.md`
- `docs/Implementation/09i-lua-embedded-data-generator.md`
- `docs/Implementation/10-build-module-detail-design.md`
- `docs/Implementation/11-foreign-key-detail-design.md`
- `docs/Tech/platform-filesystem-semantics.md`
- `docs/Tech/task-system-design.md`
- `docs/Tech/unit-test-coverage.md`
- `AGENTS.md`

Representative commits:

```text
11c8939 refactor: narrow public API and remove dead code
7c17636 perf(runtime): use cursor readers for runtime loading
f516259 refactor: split meta and validation modules
e255dab refactor: split codegen modules
4d03b83 docs: align documentation with current implementation
3974d12 feat(data): support tag-gated override sources
6207d6c feat(meta): support ObjectTable foreign keys
2bf6032 feat(meta): support scalar list fields
1c0ddb6 feat(runtime): add configurable decode limits
1ca323d feat(codegen): add Rust linked field relations
193f775 feat(codegen): add C++ linked field relations
54fb450 feat(codegen): add TypeScript linked field relations
7211f02 feat(codegen): add table lazy loading
9384d30 feat(codegen): add TypeScript sync loading APIs
04974d0 feat(i18n): add gettext POT export and translation helpers
9df1d93 feat(codegen): add i18n global function mode
5b90bf7 feat(exporter): add Lua table export
817f60c refactor(build): unify target exports and project input
e5ec050 feat(registry): add exporter dependency contract
666946e feat(build): add target export DAG executor
74182ef feat(build): add target dependency plan
4846bcd refactor(data): split source read planning
2b3c4bb feat(data): add async provider shell
cb04dfd feat(build): overlap meta link and source read
41cd077 feat(validation): parallelize table normalization
fa8cc5a feat(validation): collect validation reports before failing
7c097a5 feat(validation): parallelize target view validation
3a8faba feat(build): parallelize artifact generation
56b334e feat(build): bound artifact writes by memory budget
1d8f01f feat(build): add stage trace metrics
a6b819b fix(build): mark exporter trace failures
7ae4e29 fix(build): write traces for failed builds
```
