# Codelens 架构

[English](ARCHITECTURE.md) | **简体中文**

## 1. 系统全貌

理解 Codelens 可以从 **`AnalysisResult`** 入手。它记录一组文件的扫描结果。
健康检查据此评分，热点分析把这些数据与 Git 历史结合，快照则把数据保存下来。
比较两份已有快照时，Codelens 可以直接读历史数据，无需再次打开源文件。

下图箭头表示调用方向。Rust 应用可以直接调用核心库，GitHub Action 和 pre-commit
钩子则通过命令行使用 Codelens。

```mermaid
flowchart TD
    subgraph Binary["codelens"]
        CLI["CLI"] --> App["命令处理与共享函数"]
        MCP["MCP 服务"] --> App
        MCP --> Cache["内存中的扫描缓存"]
    end
    subgraph Core["codelens-core"]
        Scan["文件分析"]
        Git["Git 客户端"]
        Insights["评分与其他分析"]
        Snapshots["快照存储"]
        Render["报告格式化"]
    end
    Shell["终端、GitHub Action、pre-commit"] --> CLI
    Agent["编程代理"] --> MCP
    Rust["Rust 应用"] --> Scan
    Cache --> Scan
    App --> Scan
    App --> Git
    MCP --> Git
    App --> Snapshots
    App --> Insights
    MCP --> Insights
    App --> Render
```

## 2. 设计目标

- **尽量复用扫描结果。** 默认命令只扫描一次就能生成代码统计、健康评分和成本估算。
  增加输出格式时可以复用报告。引入基线时，可能还要扫描一次历史版本。
- **让比较有意义。** 路径、参与分析的文件和实际测得的指标都会影响分数。
  比较前需要先确认两边的输入可比。
- **区分零和未知。** 某种语言缺少函数识别规则，与一个文件里确实没有函数，
  对评分和自动检查有不同的含义。

## 3. 两个 Rust 包的职责

| 包 | 负责什么 | 调用边界 |
| --- | --- | --- |
| [`codelens-core`](../crates/codelens-core/src/lib.rs) | 语言规则、文件遍历、指标测量、读取 Git、快照、分析算法和报告格式化 | `analyze(paths, config)` 返回扫描结果。库的调用方自行选择后续分析和输出方式。 |
| [`codelens`](../crates/codelens/src/main.rs) | 参数校验、合并配置、执行命令、MCP 服务、输出位置和进程退出码 | 依赖核心库。其中 [`commands`](../crates/codelens/src/commands/mod.rs) 模块还包含 CLI 与 MCP 共用的函数。 |

两个包在[工作区](../Cargo.toml)中共享版本号。[可执行程序所在的包](../crates/codelens/Cargo.toml)
默认启用 MCP。关闭默认功能后，构建时会去掉 MCP 入口和相关可选运行时依赖，
CLI 和核心分析能力仍可使用。

## 4. 从输入路径到扫描结果

[分析流程](../crates/codelens-core/src/analyzer/pipeline.rs)先检查输入路径并去除冗余的扫描根目录，
再收集行数据。例如，同时传入 `crates` 和 `crates/codelens` 时，同一个源文件应只统计一次。
剩余的根目录逐个处理，每个根目录内部并行遍历。

```mermaid
flowchart TD
    Roots["路径与 Config"] --> Prep["去除重复扫描路径，构建语言注册表"]
    Prep --> Walk["ParallelWalker 与路径过滤"]
    Walk --> Worker["工作线程读取文件并调用 FileAnalyzer"]
    Walk -->|跳过或出错| Queue["容量有限的结果队列"]
    Worker --> Queue
    Worker --> Extra["行哈希和内联测试测量值"]
    Queue --> Collect["并发收集文件、跳过原因和错误"]
    Collect --> Finish["补齐文件指标，汇总项目统计"]
    Extra --> Finish
    Finish --> Result["AnalysisResult"]
```

1. **筛选路径。** [遍历器](../crates/codelens-core/src/walker/parallel.rs)处理忽略文件、
   目录深度和符号链接设置。[过滤器](../crates/codelens-core/src/filter/chain.rs)检查
   Codelens 自身的状态目录、用户指定的规则和默认排除项。使用 `--all` 后，显式过滤规则和
   版本控制元数据的排除规则仍然生效。
2. **读取文件并识别语言。** 每个工作线程复用自己的字节缓冲区。
   [文件分析器](../crates/codelens-core/src/analyzer/file.rs)检查 Linguist 属性，优先采用可识别的
   语言覆盖设置，再按文件名或扩展名识别，必要时读取首行的解释器声明。它还会检查语言筛选、
   二进制内容、可选的生成文件和重复文件过滤条件，以及行数限制。
3. **测量指标。** [按字节扫描的状态机](../crates/codelens-core/src/analyzer/counter.rs)
   区分代码、注释、字符串和空行。[复杂度分析器](../crates/codelens-core/src/analyzer/complexity.rs)
   使用语言规则识别函数、控制流和嵌套深度。[补充测量](../crates/codelens-core/src/analyzer/measurements.rs)
   保留完整文件统计，并在语言规则支持时单独记录内联测试区域。
4. **收集与汇总。** 工作线程把文件统计或跳过原因放进最多容纳 1,000 条结果的队列。
   收集线程在遍历期间同时取走结果。若等所有工作线程结束才开始取数据，队列满后工作线程
   就可能一直等待。全部根目录处理完后，分析流程才会补齐各文件的重复行数、附上区域数据并生成汇总。

两个与重复有关的开关作用不同。`--no-duplicates` 跳过内容重复的整份文件。
`--no-dup-scan` 关闭[行级重复分析](../crates/codelens-core/src/analyzer/duplication.rs)。
启用行级分析时，程序去掉每行首尾空白，排除空行，按不同哈希值的数量估算唯一行数（ULOC）。
处理后不足 8 字节的行仍计入 ULOC，但不参与重复度评分。

## 5. 数据模型

下图选取了[扫描结果类型](../crates/codelens-core/src/analyzer/stats.rs)中的主要字段。
箭头表示包含关系。每条命令最终产出的内容由另外一组[报告类型](../crates/codelens-core/src/output/format.rs)表示。

```mermaid
flowchart TD
    A["AnalysisResult"] --> F["files：每个路径一份 FileStats"]
    A --> S["summary：Summary"]
    A --> C["耗时、成功文件数、跳过数和错误数"]
    F --> L["LineStats 和 Complexity"]
    F --> D["路径、语言、大小和重复行数"]
    S --> Totals["总量、token 估算、测试统计和 ULOC"]
    S --> Languages["by_language：LanguageSummary"]
    S --> Regions["health_regions：按路径保存的 HealthRegions"]
    Regions --> Parts["生产代码和测试代码各一份 RegionStats"]
```

`FileStats` 描述完整文件。一个含内联测试的源文件还可以分出生产代码和测试代码两个逻辑区域。
v2 可以分别使用它们，项目总量仍只统计一次完整文件。汇总数据还记录了是否执行重复行和
内联测试检测。没有做重复行检测时，不能据此认定重复行数为零。

过滤和失败分别计数。例如，无法识别语言的文件可以按过滤处理，读取失败则会增加
`error_files`。即使部分文件分析失败，调用方仍可能拿到 `AnalysisResult`。
各命令需要自行判断这些数据是否足够。

## 6. 各项分析使用哪些数据

| 操作 | 输入 | 结果 |
| --- | --- | --- |
| [默认命令](../crates/codelens/src/commands/mod.rs) | 当前扫描结果 | `CombinedReport`，包含 `analysis`、`health` 和 `estimation` |
| [health](../crates/codelens/src/commands/health.rs) | 当前扫描结果，可选快照或 Git 版本作为基线 | `HealthReport`，可附带 `RegressionReport` |
| [hotspot](../crates/codelens/src/commands/hotspot.rs) | 当前文件和 Git 历史 | 按风险排序的文件，附带变更频率、复杂度、文件年龄和作者信息 |
| [coupling](../crates/codelens/src/commands/coupling.rs) | 符合条件的路径和 Git 提交 | 经常一起修改的文件对 |
| [diff](../crates/codelens/src/commands/diff.rs) | 一个 Git 版本，以及当前工作树或另一个 Git 版本 | 指标变化和健康度回归 |
| [trend](../crates/codelens/src/commands/trend.rs) | 保存时扫描当前文件，列举和比较时读取已有数据 | 保存快照、列出快照或生成趋势报告 |
| [estimate](../crates/codelens/src/commands/estimate.rs) | 扫描汇总和成本参数 | 单个模型的估算，或对比 COCOMO Basic、COCOMO II、Putnam 和 LOCOMO |

### 评分与回归

[健康评分](../crates/codelens-core/src/insight/health.rs)根据所选的
[评分模型](../crates/codelens-core/src/insight/scoring/mod.rs)采用两种计算方式。

- **v1** 是兼容旧结果的默认模型。它先汇总所有参与分析的文件的原始指标，再计算项目分数。
- **v2** 排除指定的非代码语言，逐个文件评分。它把测试文件和能识别的内联测试单独统计。
  有生产代码时，主分数取自生产代码。只有测试代码时，则用测试代码作为主评分范围。
  缺少测量值的维度不参与计算，剩余权重按比例重新分配。

v2 项目分数由两部分组成。先按分数从低到高排序，从低分端取满总权重的 10% 作为低分组。
项目分数取全部参评文件加权平均分的 90%，加上低分组加权平均分的 10%。每个文件的权重取代码行数的平方根，最小为 1。这样既限制了超大文件
对总分的影响，也让低分文件在总分中有所体现。测量覆盖率低于 60% 时，v2 报告
`insufficient-data`。这里的覆盖率指评分模型中实际能测量的部分。

[比较前的准备](../crates/codelens/src/commands/compare.rs)包括对齐路径、从两边移除子模块文件，
以及校验两份结果。Git 版本需要在临时工作树中重新分析，快照中已经保存了测量数据。
`health --baseline` 先尝试查找快照，找不到再按 Git 版本处理。

主分数和 `--fail-under` 使用当前测量结果。[回归计算](../crates/codelens-core/src/insight/health/regression.rs)
则按双方都具备的指标重新评分。例如，与缺少重复度数据的旧快照比较时，主报告可以包含重复度，
比较时却要省略这一维度。等级下降、分数下降至少 5 分或新增 F 级文件都可能导致回归检查失败。
如果主评分范围在生产代码和纯测试代码之间切换，则不据此判定项目整体退步，文件级检查仍然生效。

### Git 历史与时间变化

[Git 客户端](../crates/codelens-core/src/git/mod.rs)通过运行 Git 命令读取数据。
[热点分析](../crates/codelens-core/src/insight/hotspot.rs)按提交频率和圈复杂度对当前文件排序，
文件年龄和作者集中度提供补充信息。函数级热点将历史修改片段和当前函数的行号范围相匹配，
估算各函数被修改的次数。

[变更耦合](../crates/codelens-core/src/insight/coupling.rs)用两个文件共同出现的提交次数，
除以两个文件各自提交次数的平均值。程序在按路径过滤之前判断整次提交是否过大。
过大的提交不计入共同变更次数，仍计入单个文件的提交次数。默认排除测试文件，
除非明确要求包含测试，或指定某个测试文件作为分析对象。

[diff](../crates/codelens-core/src/insight/diff.rs)比较两份代码树的分析结果。
`A...B` 比较合并基点与 B，`A..B` 直接比较两个版本。
[trend](../crates/codelens-core/src/insight/trend.rs)比较已保存的汇总数据并列出各语言的变化。
两条路径都使用 `compute_delta`，其中只有 diff 还会判断健康度是否退步。

## 7. CLI 与 MCP 如何共用代码

[main.rs](../crates/codelens/src/main.rs)调用[命令行解析器](../crates/codelens/src/cli.rs)
并分发命令。执行 `codelens mcp` 时，同一程序会启动常驻服务。下图用热点查询展示两条调用路径。

```mermaid
flowchart TD
    CLI["CLI hotspot"] --> Args["命令行参数与配置"]
    Args --> Fresh["新扫描"]
    Args --> History["Git 历史"]
    MCP["MCP hotspots"] --> Request["工具参数与服务配置"]
    Request --> Cached["缓存命中或新扫描"]
    Request --> History
    Fresh --> Shared["commands::hotspot::analyze_hotspots_from_history"]
    Cached --> Shared
    History --> Shared
    Shared --> Core["核心库计算热点"]
    Core --> Report["HotspotReport"]
    Report --> Pretty["CLI 选择格式和输出位置"]
    Report --> JSON["MCP 返回 JSON"]
```

[MCP 请求处理函数](../crates/codelens/src/mcp.rs)把耗时分析放到专门执行阻塞操作的线程上。
MCP 和 CLI 共用可执行程序中 `commands` 模块的部分函数，负责选择评分模型、
验证健康检查的扫描结果，以及组织热点和耦合分析。两种入口调用相同的底层算法。
MCP 直接把结果序列化，错误也用 JSON 返回。命令行的格式选择、提示和退出码由 CLI 单独处理。

## 8. 输出和失败行为

[命令行报告模块](../crates/codelens/src/commands/reporting.rs)选择
[核心库中的格式化器](../crates/codelens-core/src/output/mod.rs)，将结果写到标准输出或文件。
`health --emit` 可以把一份报告交给多个格式化器。默认命令的 HTML 仪表盘还会尝试读取
最近 90 天的 Git 历史来补充热点和耦合，并与最近一次快照比较。
没有可用历史或快照时，仪表盘会说明原因。

安装 Codelens 后，在本仓库根目录分别运行以下命令。

```sh
codelens crates -f json
codelens health crates --health-model v2 -f json
codelens health crates --health-model v2 -f json --fail-under 100
codelens health crates --health-model v2 -f json --min-lines 99999999
```

第一条命令返回组合报告。第二条命令中，`run_health` 校验扫描结果、选择 v2 模型，
调用 `health::score` 评分，再将结果包装成 `Report::Health` 交给 JSON 格式化器。
因此读取第一条命令的分数用 `health.score`，读取第二条的分数用顶层的 `score`。
使用默认配置分析本仓库时，最后两条命令展示了不同的失败路径。

| 条件 | 命令行行为 |
| --- | --- |
| 扫描有效，分数低于要求 | 先[判断是否达标](../crates/codelens/src/commands/health/gate.rs)，按要求写出报告，再返回退出码 1。 |
| 没有匹配文件，或扫描时出现文件错误 | 评分前就拒绝这份扫描结果，返回退出码 1，不生成健康报告。 |

诊断信息写入标准错误。调用方需要同时检查退出码和报告是否生成。
静默模式会关闭终端报告，仍可显式指定输出文件。

## 9. 配置与语言规则

[配置合并](../crates/codelens/src/commands/settings.rs)从默认值开始，先应用配置文件，
再应用用户显式传入的命令行选项。默认在工作目录查找 `.codelens.toml`。
`--config` 指定配置文件，`--no-config` 跳过加载。
[配置文件](../crates/codelens-core/src/config/file.rs)中 `languages_file` 的相对路径以配置文件所在目录为准。

[语言注册表](../crates/codelens-core/src/language/registry.rs)从
[内置定义](../crates/codelens-core/languages.toml)开始构建。
`build_registry` 随后加载自定义语言文件，最后应用 `--count-as`。
自定义语言与已有语言 ID 相同时，会整条替换已有定义。识别具体文件时，
如果 Linguist 指定了可识别的语言，程序会优先采用它。

## 10. 缓存与快照

| 比较项 | [MCP 分析缓存](../crates/codelens/src/mcp/cache.rs) | [趋势快照](../crates/codelens-core/src/insight/trend.rs) |
| --- | --- | --- |
| 用途 | 在一次服务运行期间复用扫描结果 | 跨会话比较历史数据 |
| 存放位置 | 内存，最多保存 8 个请求路径的结果 | 第一个扫描根目录下的 `.codelens/snapshots/` |
| 内容 | 请求路径、观测到的文件系统状态和共享扫描结果 | 带版本的扫描结果、时间戳、可选标签、可用的 Git 元数据，以及新版快照中的扫描范围 |
| 复用条件 | 再次检查文件系统状态 | 两边都有扫描范围记录时检查是否兼容 |

缓存命中仍需要遍历文件元数据。程序检查路径、类型、大小和修改时间，也跟踪相关的上级忽略文件和
外部语言定义。只有扫描前后观测到的状态一致，才会缓存新结果。热点和耦合查询仍然单独读取
Git 历史。更改启动参数或 `.codelens.toml` 后需要重启服务。

`trend --save` 会扫描所有指定的根目录，快照保存在第一个根目录下。
快照格式 v2 引入可迁移路径，v3 添加扫描范围记录，包含过滤规则和语言设置。
快照格式版本与健康评分模型版本相互独立。两边都有范围记录时，`trend` 比较和
`health --baseline` 会拒绝范围不一致的数据。旧快照缺少这些信息时，需要自行确认当时的扫描条件。

## 11. 外部集成

- [GitHub Action](../action.yml) 安装已发布的 CLI，运行 `health`，读取 JSON 字段，
  用退出状态判断检查结果。Markdown 用于任务摘要和可选的 PR 评论。详见 [Action 指南](github-action.zh-CN.md)。
- [pre-commit 钩子](../.pre-commit-hooks.yaml)调用已安装的可执行程序，不传入暂存文件名。
  默认的健康检查钩子对整个项目使用 C 级门槛。
- [AI 客户端](ai-integration.zh-CN.md)可以通过标准输入输出使用 MCP，也可以直接调用 CLI。
  [Agent Skill](../skills/codelens/SKILL.md)描述工作流程，具体分析由 MCP 服务或 CLI 执行。

## 12. 设计取舍与改动影响

| 设计 | 收益 | 成本或限制 |
| --- | --- | --- |
| 扫描期间保留文件统计和行哈希 | 多份报告可以复用扫描结果，也可以跨文件识别重复行。 | 队列容量限制了待处理的消息数，保存指标和哈希的内存仍会随输入规模增长。 |
| 用临时工作树分析 Git 版本 | 历史版本和当前代码使用同一个文件分析器。 | 需要本地具备相应的 Git 对象、临时磁盘空间和创建工作树的权限。 |
| 用元数据判断缓存是否可用 | 重复请求可以跳过对未变化文件的解析。 | 遍历目录仍有开销。如果内容改变而受跟踪的元数据保持不变，缓存可能无法察觉。 |
| CLI 与 MCP 共用命令模块中的函数 | 两种入口可以采用一致的历史筛选和评分规则。 | 即使核心库没有改动，修改 `commands` 也可能影响 MCP。 |

新增指标时，从文件测量开始，依次检查汇总、快照兼容性、评分和使用该指标的报告。
只修改展示时，先看格式化器，再确认哪些调用方使用该格式。
[开发规范](DEVELOPMENT.zh-CN.md)列出了常见改动对应的回归测试。
