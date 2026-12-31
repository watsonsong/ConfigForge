# ConfigForge 文档地图

ConfigForge 是一款面向 Excel 和 CSV 的游戏导表工具。它校验表格内容，为客户端和服务端分别生成配置数据和查询代码。

**支持语言**　C# · C++ · GDScript (Godot) · TypeScript · Lua · Go · Java · Kotlin/JVM · Rust

第一次使用，跟着[快速开始](Manual/README.md)导出一把铁剑。已有工程可以直接[按语言接入](Manual/runtime-integration.md)。

## 按任务进入

| 读者 | 从这里开始 | 深入阅读 |
| --- | --- | --- |
| 策划 | [改表与排错](Manual/editing.md) | [最小工程](Manual/first-project.md)、[校验器示例](Manual/first-project.md#运行校验器示例) |
| 客户端和服务端 | [运行时接入](Manual/runtime-integration.md) | [语言能力矩阵](Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)、[引擎映射](Design/13-engine-mappings.md) |
| QA | [验收与断言](Design/12-qa.md) | [测试矩阵](Tech/test-ci-matrix.md)、[参考工程](../tests/fixtures/standard_project/) |
| 工具开发者 | [模块与依赖](Implementation/01-module-outline.md) | [生成器源码索引](Implementation/10-build-module-detail-design.md#内置生成器索引)、[代码规范](code-style.md) |
| AI Agent | [工作规则和任务路由](../AGENTS.md) | [实现状态](Design/README.md#当前实现状态矩阵)、[术语表](glossary.md) |

## 参考与教程

[错误码字典](Manual/errors.md) · [配置参数速查](Manual/parameters.md) · 发布时从项目 Schema 生成参数表。

[标准工程导出示例](Manual/catalog.zh-CN.md) · [Validator and export examples](Manual/catalog.en.md) · 根据现有配方和客户端目标生成。

[DSL 语法参考](Manual/dsl.md) · [English field guide](Manual/english.md) · 本地构建时从手册和标准工程插入示例。

[CFS 语法迁移](Design/03-configuration.md#cfs-语法迁移) · [前端与编辑器迁移清单](Implementation/16-editor-language-service.md#cfs-前端与编辑器迁移清单)

[前端注册与加载](Implementation/03-project-module-detail-design.md#33-文件前端) · [跨格式导入规则](Design/03-configuration.md#文件导入与可见性)

[零基础 00](Manual/html/index.html#lab-sword)从修改一把铁剑开始。[入门篇 01～06](Manual/html/index.html#lab-bare)从药剂共享额度讲到配套发布。[进阶篇 07～12](Manual/html/index.html#lab-lookup)用标准工程演练道具查询、经验门槛、抽奖和来源反查。[存储篇 13～14](Manual/html/index.html#lab-dense)演示跨度与抽取成本，配套[选型与排错](Manual/index-operations.md)。[建模篇 15～17](Manual/tutorial/modeling.md)从[任务枚举](Manual/html/index.html#lab-enums)开始，练习结构列表和多态片段。各篇均可离线操作，支持逐课重置。另见[入门讲义](Manual/tutorial/README.md)、[进阶讲义](Manual/tutorial/indexes.md)、[索引设计](Design/04a-index.md)、[Index Cookbook](Manual/index-cookbook.md)和[设计手册](Design/html/index.html#design-0)。

## 权威说明放在哪里

[Manual](Manual/README.md) 给出操作步骤。产品行为查 [Design](Design/README.md)，模块接口和依赖查 [Implementation](Implementation/01-module-outline.md)，工程流程查 [Tech](Tech/)，历史取舍和测量记录查[归档](Archive/README.md)。核实现状时对照源码、测试与可运行示例，遇到差异时先区分实现缺陷和文档过期。

- 工程配置与路径由 Design 03 定义，表结构与外键声明由 04 定义，目标过滤与数据校验由 05 定义。
- 执行阶段查 02，CLI 与发布行为查 06，实际调度查 Implementation 10。
- 资源、规则、报告和表文档分别查 08～11。校验器参数以当前版本的 [CLI 目录](Design/06-export-cli.md#662-查询内置校验器)为准。

## 产品专题

- [概览](Design/01-overview.md) · [流程](Design/02-execution-pipeline.md) · [配置](Design/03-configuration.md) · [Meta](Design/04-meta-model.md) · [Index](Design/04a-index.md) · [校验](Design/05-data-validation.md) · [导出与CLI](Design/06-export-cli.md)
- [资源](Design/08-asset-validation-and-manifest.md) · [校验器](Design/09-builtin-validators.md) · [规则扩展](Design/09a-validator-extensions.md) · [配方](Design/09b-validator-recipes.md) · [预期组](Design/09c-expected-groups.md)
- [报告](Design/10-designer-validation-report.md) · [表文档](Design/11-schema-doc-generator.md) · [QA](Design/12-qa.md) · [引擎映射](Design/13-engine-mappings.md)

## 实现专题

- [依赖](Implementation/01-module-outline.md) · [诊断](Implementation/02-diagnostic-module-detail-design.md) · [工程](Implementation/03-project-module-detail-design.md) · [Meta](Implementation/04-meta-module-detail-design.md) · [数据](Implementation/05-data-module-detail-design.md) · [校验](Implementation/06-validation-module-detail-design.md) · [产物](Implementation/07-artifact-module-detail-design.md) · [数据工具](Implementation/08-exporter-module-detail-design.md)
- [代码生成](Implementation/09-codegen-module-detail-design.md) · [读取契约](Implementation/09a-codegen-runtime-reader-contract.md) · [适配器](Implementation/09e-codegen-runtime-adapters.md) · [共享模型](Implementation/09f-codegen-core-model-and-options.md) · [索引与关系](Implementation/09g-codegen-index-and-relation-helpers.md) · [接口与测试](Implementation/09h-codegen-generator-api-and-tests.md)
- [Rust](Implementation/09b-codegen-rust-backend.md) · [C++](Implementation/09c-codegen-cpp-backend.md) · [TypeScript](Implementation/09d-codegen-typescript-backend.md) · [Lua](Implementation/09i-lua-embedded-data-generator.md) · [Unreal](Implementation/09j-codegen-cpp-unreal-backend.md) · [C#](Implementation/09k-codegen-csharp-backend.md) · [Java](Implementation/09l-codegen-java-backend.md) · [GDScript 后端](Implementation/09m-codegen-gdscript-backend.md) · [Go 后端](Implementation/09n-codegen-go-backend.md)
- [构建](Implementation/10-build-module-detail-design.md) · [外键](Implementation/11-foreign-key-detail-design.md) · [展开路径](Implementation/12-struct-expanded-value-detail-design.md) · [二进制](Implementation/13-runtime-binary-format-detail-design.md) · [关系图](Implementation/14-schema-doc-html-relationship-diagrams.md) · [预期组](Implementation/15-expected-group-validation.md) · [编辑器与语言服务](Implementation/16-editor-language-service.md)

## 工程实践

[品牌图标与横幅](brand/README.md) · [文档维护与 Design HTML](Tech/documentation-maintenance.md) · [Development Environment Guide](Tech/development-environment.md) · [Test and CI Matrix](Tech/test-ci-matrix.md) · [Godot GDScript 开发计划](Tech/gdscript-plan.md) · [Go 验收记录](Tech/go-plan.md) · [Python 后端开发计划](Tech/python-plan.md) · [Kotlin/JVM 验证](Tech/kotlin-plan.md) · [Unreal AngelScript 双目标计划](Tech/angelscript-plan.md) · [CLI 构建性能基线](Tech/build-benchmarks.md) · [CI 排错与开发注意事项](Tech/ci-troubleshooting.md) · [单元测试覆盖率评估](Tech/unit-test-coverage.md) · [任务系统与并发执行技术设计](Tech/task-system-design.md) · [C++ Runtime Reader 三方依赖 CMake 集成指南](Tech/cpp-runtime-dependencies.md) · [平台文件系统语义与路径处理策略](Tech/platform-filesystem-semantics.md)

维护时以源码、测试和可运行示例核实现状。更新对应专题和状态矩阵，术语变化同步[术语表](glossary.md)。文档检查与 HTML 刷新见[维护流程](Tech/documentation-maintenance.md)。
