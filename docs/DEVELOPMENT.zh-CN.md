# Codelens 开发规范

[English](DEVELOPMENT.md) | **简体中文**

本文适用于 `rust` 分支。环境准备、本地检查命令、Git 提交格式和 PR 流程见
[贡献指南](../CONTRIBUTING.md)。发布步骤见[发布指南](RELEASE.zh-CN.md)。
从输入到生成报告的完整过程见[架构指南](ARCHITECTURE.zh-CN.md)。

## 代码放在哪里

先确认改动影响的是分析结果、展示方式，还是调用方式。以健康评分为例，
`codelens-core` 计算分数，输出模块负责报告格式，CLI 决定命令是否以失败状态退出。

| 改动 | 入口 | 职责 |
| --- | --- | --- |
| 文件分析 | [analyzer](../crates/codelens-core/src/analyzer/mod.rs) | 处理单个文件、汇总统计、计算复杂度 |
| 语言识别 | [languages.toml](../crates/codelens-core/languages.toml)、[registry.rs](../crates/codelens-core/src/language/registry.rs) | 定义语法规则，处理文件名和扩展名冲突 |
| 健康评分、热点、趋势 | [insight](../crates/codelens-core/src/insight/mod.rs) | 从分析结果或 Git 历史计算指标，供 CLI 和 MCP 共用 |
| 报告输出 | [output](../crates/codelens-core/src/output/mod.rs) | 从同一份报告生成不同格式，保持指标含义一致 |
| 参数与配置 | [cli.rs](../crates/codelens/src/cli.rs)、[settings.rs](../crates/codelens/src/commands/settings.rs) | 定义和校验参数，加载配置，合并默认值与用户输入 |
| 命令执行 | [commands](../crates/codelens/src/commands/mod.rs) | 调用核心库，写入报告，处理退出码 |
| MCP 服务 | [mcp.rs](../crates/codelens/src/mcp.rs)、[request.rs](../crates/codelens/src/mcp/request.rs)、[cache.rs](../crates/codelens/src/mcp/cache.rs) | 转换请求、复用核心分析逻辑、管理缓存 |

## 编码约定

- `docs/` 下的公开文档提供中英双语版本。英文用 `name.md`，简体中文用
  `name.zh-CN.md`。两版在页首互相链接，引用其他指南时优先链接同语言版本，
  并在同一个 PR 中同步更新两版。
- 遵循 rustfmt 和 Clippy。标识符、注释和 Rustdoc 使用英文。注释解释设计原因、
  边界条件或兼容性限制。需要关闭某项检查时说明原因，并尽量缩小生效范围。
- 默认使用私有可见性。模块间共享优先考虑 `pub(super)` 或 `pub(crate)`。
  新增公开接口时，在 Rustdoc 说明输入、返回值和可能的错误，必要时给出示例。
- 核心库通过 [Error 和 Result](../crates/codelens-core/src/error.rs) 返回可处理的错误。
  命令层使用 `anyhow::Context` 补充操作和路径。处理非法输入、文件读写错误或 Git 命令失败时，
  避免使用 `unwrap()`、`expect()` 或 `panic!()`。确实不会失败的内部操作应说明依据。
- CLI 的诊断信息写入标准错误，标准输出留给报告。MCP 使用标准输入输出传输消息，
  避免把调试文本混入协议数据。
- 按职责组织模块。一个函数同时承担解析、计算和渲染时，优先拆出可独立测试的逻辑。
  例如[健康检查的判断逻辑](../crates/codelens/src/commands/health/gate.rs)可以直接用报告测试。
- 优先复用已有依赖。引入新依赖前说明用途、替代方案和对最低 Rust 版本的影响。
  仅供 MCP 使用的代码和依赖应能通过 `mcp` 功能开关关闭。

## 常见改动怎么验证

修复缺陷时先用最小输入重现问题，确认测试在修复前失败，再一起提交修复和回归测试。
单元测试放在相邻的 `#[cfg(test)]` 模块中。跨模块交互、命令行和公开接口的测试放在
对应 crate 的 `tests/` 下。

### 新增语言或修改识别规则

1. 检查内置语言定义中是否已有语言使用该扩展名或文件名。发生冲突时明确默认归属并补测试，
   例如 `.m` 的 Objective-C 和 MATLAB 识别规则。
2. 提供最小代码样例，检查语言、代码行、注释行和空行数量。按需覆盖字符串中的注释符、
   多行注释和嵌套注释。
3. 分析入口复用 [build_registry](../crates/codelens-core/src/lib.rs)，按内置定义、
   自定义语言文件、`--count-as` 的顺序应用规则。验证用户覆盖仍然生效。

### 修改配置、CLI 或 MCP

- 明确配置项的默认值、合法范围和错误提示。通常按命令行显式参数、配置文件、内置默认值
  的优先级取值。测试参数省略、显式覆盖和非法输入，更新帮助、示例和用户文档。
- 同一批输入经 CLI 和 MCP 分析时，比较对应结果。可参考
  [热点分析一致性测试](../crates/codelens/tests/hotspot_cli_mcp.rs)。修改过滤、路径或
  语言规则时，验证 MCP 缓存会在输入变化后刷新。
- 保持已有选项、默认行为、退出码、MCP 工具名和请求字段兼容。修改 GitHub Action 时，
  同步核对 [action.yml](../action.yml)、[使用指南](github-action.zh-CN.md)和
  [Action 测试](../crates/codelens/tests/action_contract.rs)。

### 修改评分、快照或报告

- 用固定输入验证分数、等级、阈值边界和数据不足时的行为。对比基准时使用同一评分模型，
  说明评分变化是否需要重建基准，并验证旧快照仍能读取。
- 检查 JSON 字段名、类型和可选字段，CSV 表头和列顺序，以及各格式的精度和缺省值。
  参考[输出兼容性测试](../crates/codelens-core/tests/output_compatibility.rs)和
  [趋势报告测试](../crates/codelens-core/tests/trend_output_compatibility.rs)。
  更新预期输出前先核对差异，在 PR 中解释用户能看到的变化。
- 必须引入不兼容变更时，先讨论影响范围，给出旧用法、新用法和迁移步骤，
  并在[变更日志](../CHANGELOG.md#unreleased)中明确标注。

### 跨平台与性能

- 用临时目录和独立的测试仓库，显式设置测试提交身份。避免依赖开发者的 Git 配置、
  当前目录名称、路径分隔符或系统换行符。固定输出样例遵循
  [.gitattributes](../.gitattributes)。
- 性能优化可使用[计数基准](../crates/codelens-core/benches/counting.rs)或
  [完整流程基准](../crates/codelens-core/benches/workflows.rs)。在同一环境和输入下比较
  修改前后结果，记录工具链、数据规模、运行命令和耗时，同时确认分析结果符合预期。
