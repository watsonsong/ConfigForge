# ConfigForge Project Index

ConfigForge is a schema-driven game configuration export tool that validates designer-authored data and generates runtime-ready artifacts.

## Start here

Use the closest row below. Consult the [map](Documentation/README.md) for other topics, the [status matrix](Documentation/Design/README.md) for support boundaries and the [module outline](Documentation/Implementation/01-module-outline.md) for cross-module changes. Read [code style](Documentation/code-style.md) before editing Rust or committing. Check the [glossary](Documentation/glossary.md) when changing concepts.

Use source, tests and runnable fixtures to establish current behavior. When these disagree with Design, identify whether the implementation or the documented contract needs correction. DevLogs are historical evidence only.

## Task routing

Start with the row closest to the change. Follow related links when the change crosses module boundaries.

| Task | Product or workflow | Implementation and verification |
| --- | --- | --- |
| Project, imports, TOML Schema | [Configuration](Documentation/Design/03-configuration.md) | [Project](Documentation/Implementation/03-project-module-detail-design.md), [Schema](Documentation/Implementation/06-validation-module-detail-design.md#612-配置文件-schema) |
| Meta, fields, expanded values | [Meta](Documentation/Design/04-meta-model.md) | [Meta implementation](Documentation/Implementation/04-meta-module-detail-design.md), [expanded values](Documentation/Implementation/12-struct-expanded-value-detail-design.md) |
| CSV/XLSX, ObjectTable, resolver | [Sources](Documentation/Design/03-configuration.md#34-source-declaration), [views](Documentation/Design/05-data-validation.md) | [Data](Documentation/Implementation/05-data-module-detail-design.md) |
| Validation, diagnostics, reports | [Validation](Documentation/Design/05-data-validation.md), [rules](Documentation/Design/09-builtin-validators.md), [report](Documentation/Design/10-designer-validation-report.md) | [Validation](Documentation/Implementation/06-validation-module-detail-design.md), [diagnostics](Documentation/Implementation/02-diagnostic-module-detail-design.md) |
| FK, refs, linked helpers | [Meta](Documentation/Design/04-meta-model.md), [FK checks](Documentation/Design/05-data-validation.md#58-foreign-key-validation) | [FK](Documentation/Implementation/11-foreign-key-detail-design.md), [helpers](Documentation/Implementation/09g-codegen-index-and-relation-helpers.md), [relations](tests/cli_integration/relations.rs) |
| Assets, schema docs | [Assets](Documentation/Design/08-asset-validation-and-manifest.md), [schema docs](Documentation/Design/11-schema-doc-generator.md) | [Asset resolver](src/asset/), [diagrams](Documentation/Implementation/14-schema-doc-html-relationship-diagrams.md) |
| Build, doctor, targets, concurrency | [Pipeline](Documentation/Design/02-execution-pipeline.md), [CLI](Documentation/Design/06-export-cli.md) | [Build](Documentation/Implementation/10-build-module-detail-design.md), [task system](Documentation/Tech/task-system-design.md) |
| Artifact paths, dry-run, publication | [Export](Documentation/Design/06-export-cli.md) | [Artifact](Documentation/Implementation/07-artifact-module-detail-design.md), [filesystem](Documentation/Tech/platform-filesystem-semantics.md) |
| Generators, data, POT, Lua, binary | [Export](Documentation/Design/06-export-cli.md), [generator index](Documentation/Implementation/10-build-module-detail-design.md#内置生成器索引) | [Data toolkit](Documentation/Implementation/08-exporter-module-detail-design.md), [Lua](Documentation/Implementation/09i-lua-embedded-data-generator.md), [binary](Documentation/Implementation/13-runtime-binary-format-detail-design.md), [reader](Documentation/Implementation/09a-codegen-runtime-reader-contract.md) |
| Codegen, runtimes | [Export](Documentation/Design/06-export-cli.md), [type mappings](Documentation/Design/13-engine-mappings.md) | [Code toolkit and backend topics](Documentation/Implementation/09-codegen-module-detail-design.md), [adapters](Documentation/Implementation/09e-codegen-runtime-adapters.md) |
| Testing, coverage, CI | [QA](Documentation/Design/12-qa.md), [environment](Documentation/Tech/development-environment.md) | [Test matrix](Documentation/Tech/test-ci-matrix.md), [coverage](Documentation/Tech/unit-test-coverage.md), [troubleshooting](Documentation/Tech/ci-troubleshooting.md) |
| Documentation | [User guides](Documentation/Guides/README.md), [documentation map](Documentation/README.md) | [Maintenance and HTML generation](Documentation/Tech/documentation-maintenance.md) |

## Agent Working Rules

1. Keep `AGENTS.md` as the short project index; place detailed designs under `Documentation/`.
2. Every meaningful product design conversation should update the consolidated documents under [`Documentation/Design/`](Documentation/Design/).
3. Put program implementation design and module-level detailed design under `Documentation/Implementation/`.
4. Put technical configuration, execution workflows, third-party library selection, dependency version constraints, and tooling decision rationale under [`Documentation/Tech/`](Documentation/Tech/).
5. Keep current contracts and known limitations in the relevant topic. Link to code for declarations and to tests for examples.
6. Keep uncommitted proposals, measurements and decision evidence in [DevLogs](Documentation/DevLogs/README.md). Remove redundant snapshots and completed checklists.
7. Prefer small, typed Rust modules with unit tests near the logic and integration tests under `tests/`.
8. Keep generated/exported outputs out of version control unless they are intentional fixtures.
9. Run `cargo fmt` and `cargo test` before considering a code change complete. Ensure the relevant integration tests and runtime harness checks are covered, not only unit tests; when changing testable logic, evaluate whether unit-test coverage remains sufficient and add focused tests where coverage is weak. Run `cargo lint` for code changes when the local toolchain has Clippy available.
10. Keep module dependencies one-way as defined in [`Documentation/Implementation/01-module-outline.md`](Documentation/Implementation/01-module-outline.md); do not introduce cycles for convenience.
11. Reuse Cargo caches. Run disposable experiments with `python3 tools/agent_work.py run -- COMMAND` and write scratch files under `$AGENT_WORK`. See [agent cleanup](.agents/skills/config-forge-agent-cleanup/SKILL.md) before reclaiming shared space. For scratch crates, write an independent manifest with an empty `[workspace]` to prevent `cargo init` from editing the parent workspace.
