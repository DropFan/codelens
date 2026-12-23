# 在 AI 编程工具里使用 codelens

[English](ai-integration.md) | **简体中文**

让 AI 编程代理（Claude Code、Cursor 等）在动手改代码之前，先了解代码库的结构、健康度和风险。三种接入方式：

## 方式一：MCP 服务器（推荐）

codelens 内置 MCP（Model Context Protocol）服务器，代理可以直接调用分析工具：

```bash
# Claude Code
claude mcp add codelens -- codelens mcp
```

Cursor 和其他支持 MCP 的工具可使用以下 `mcp.json` 配置。

```json
{
  "mcpServers": {
    "codelens": { "command": "codelens", "args": ["mcp"] }
  }
}
```

暴露的工具：

| 工具 | 用途 |
|------|------|
| `repo_overview` | 返回文件数、行数、语言分布、复杂度、测试文件数和行数、token 估算 |
| `code_health` | 返回项目评分（A-F）、各维度得分、最差目录与文件。启用 `--no-dup-scan` 时省略重复度 |
| `hotspots` | 变更热点：又复杂又频繁改动的文件（最可能出 bug），含代码年龄、作者集中度和可选的函数级明细。与 CLI 使用相同的扫描范围、配置过滤和 Git 历史语义 |
| `change_coupling` | 变更耦合：总是一起改的文件对（改 A 通常还要改 B）。与 CLI 使用相同的扫描范围、配置过滤和测试文件规则 |
| `file_metrics` | 用 `file` 指定一个源文件，查看行数、圈复杂度、认知复杂度、嵌套深度和健康分。传入目录会返回错误 |

典型用法：代理在改一个文件前先查 `hotspots` 和 `change_coupling`，知道"这个文件风险多高、动它会牵连谁"；改完后用 `code_health` 确认没有劣化。

启动时可以指定自定义语言、扫描过滤条件和评分模型，例如
`codelens mcp --languages-file my.toml --health-model v2`。这些选项对整个服务生效。
更改启动参数或 `.codelens.toml` 后需要重启服务。默认扫描遵循忽略规则、Linguist
属性和智能目录排除规则。要按生成标记或超长行进一步排除文件，启动时加 `--no-min-gen`。

`repo_overview` 的内容对应 CLI JSON 中的 `analysis.summary`。要得到控制台显示的
测试代码与非测试代码行数之比，用 `test_lines.code / (lines.code - test_lines.code)`。
没有测试文件或分母为零时，控制台不展示该比例。

`code_health` 支持 `path` 和 `top`，默认最多列出 10 个目录和 10 个文件。
`since` 仅为兼容旧调用保留，只有热点和耦合查询会按时间筛选。没有匹配文件或有文件
分析失败时，`code_health` 返回包含 `error` 的 JSON，不能作为健康分使用。

`hotspots` 支持 `path`、`since`、`top` 和 `functions`。`path` 会限制可进入结果的
当前文件，并应用 MCP 启动时合并的配置过滤；`functions=true` 会使用与 CLI
`--functions` 相同的批量 Git 历史读取，估算前 10 个文件的函数级热点，每个文件最多列出
5 个函数。单次调用的 `top`
优先于 MCP 启动配置，启动配置再优先于内置默认值 20。时间窗口内没有提交时仍返回
合法的空报告；CLI 会额外在 stderr 显示提示，MCP 保持紧凑 JSON。

`change_coupling` 支持 `path`、`since`、`top`、`focus`、`min_shared`、
`min_coupling`、`max_changeset` 和 `include_tests`。`path` 会限制可进入结果的当前文件；
已删除文件、范围外文件和被配置排除的文件不会进入配对。测试文件默认排除，显式设置
`include_tests` 或将 `focus` 指向测试文件时会保留。单次调用参数优先于 MCP 启动时合并的
配置，未配置时使用 CLI 相同的内置默认值。

MCP 属于默认开启的 cargo feature；如需更小的二进制，可用 `cargo build --no-default-features` 去掉。

## 方式二：Agent Skill（教会代理工作流）

MCP 和裸 CLI 只告诉代理"有哪些工具"，不教"什么时候用、怎么组合、结果怎么读"。
仓库自带一个 Agent Skill（[`skills/codelens/SKILL.md`](../skills/codelens/SKILL.md)），
固化了四个工作流：陌生仓库摸底、改文件前的风险评估（定向耦合 + 函数级热点）、
重构前后留证据对比、CI 质量门禁，外加解读指南（等级含义、常见误导统计、噪音识别）。

安装（Claude Code）：

```bash
mkdir -p ~/.claude/skills/codelens
curl -fsSL https://raw.githubusercontent.com/DropFan/codelens/rust/skills/codelens/SKILL.md \
  -o ~/.claude/skills/codelens/SKILL.md
```

也可以放进单个项目的 `.claude/skills/codelens/` 只对该项目生效。skill 与 MCP
互补：装了 MCP 时 skill 会引导代理优先用 MCP 工具做只读查询。

## 方式三：直接跑 CLI（零配置）

有 Bash 能力的代理不需要 MCP，直接执行命令并读 JSON：

```bash
codelens . -f json                 # 仓库统计（含 token 估算、测试行数、ULOC）、健康分和成本估算
codelens health . -f json          # 健康报告（默认六维度；--no-dup-scan 时省略重复度维度）
codelens health . --baseline main -f json   # 相对 main 分支的健康回归
codelens diff main -f json                   # 改动前后健康分对比（改完代码后验证）
codelens hotspot . -f json --top 10          # 热点文件（含知识孤岛）
codelens hotspot . --functions -f json       # 函数级热点
codelens coupling . -f json                  # 变更耦合（默认排除测试文件，--include-tests 找回）
```

可以把这段加进项目的 `CLAUDE.md` / `AGENTS.md`，代理会自己学会用：

```markdown
## 代码库分析工具
改动前先了解风险：
- `codelens health <path> -f json` — 文件健康分（A-F），低分文件谨慎重构
- `codelens hotspot . -f json` — 高频修改且复杂的文件，改动需额外小心
- `codelens coupling . --for <file> -f json` — 改这个文件通常还要同步改什么（默认不含测试文件配对，需要含测试时加 --include-tests）
```

## 上下文窗口预估

`codelens . --tokens` 会估算整个仓库折合多少 LLM token、能否放进主流模型的上下文窗口，帮助决定"全量喂给模型"还是"分模块处理"。
