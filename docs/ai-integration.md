# Using Codelens with AI coding tools

**English** | [简体中文](ai-integration.zh-CN.md)

Coding agents such as Claude Code and Cursor can use Codelens to understand
a repository's structure, health and risks before editing code. Choose one
of the three approaches below or combine them.

## Option 1. Run the MCP server (recommended)

Codelens includes a Model Context Protocol (MCP) server. Register it with
Claude Code so the agent can call the analysis tools directly.

```bash
# Claude Code
claude mcp add codelens -- codelens mcp
```

For Cursor and other MCP clients, add this configuration to `mcp.json`.

```json
{
  "mcpServers": {
    "codelens": { "command": "codelens", "args": ["mcp"] }
  }
}
```

| Tool | What it returns |
| --- | --- |
| `repo_overview` | File and line counts, language breakdown, complexity, test file and line counts, and a token estimate. |
| `code_health` | Project grade (A-F), scores by dimension and the lowest-scoring directories and files. `--no-dup-scan` omits duplication. |
| `hotspots` | Complex files that change frequently, with code age, ownership concentration and optional function details. Scope, filters and Git history match the CLI. |
| `change_coupling` | Files that often change together. Scope, filters and test file handling match the CLI. |
| `file_metrics` | Line counts, cyclomatic and cognitive complexity, nesting depth and health score for one source file. Pass its path in `file`. A directory returns an error. |

Before editing a file, use `hotspots` to assess risk and `change_coupling`
to identify related files. After editing, use `code_health` to check for
regressions.

Set custom languages, scan filters and the scoring model at startup, for
example with `codelens mcp --languages-file my.toml --health-model v2`.
These settings apply to the entire server. Restart it after changing the
startup arguments or `.codelens.toml`. Scans respect ignore rules, Linguist
attributes and smart directory exclusions by default. Add `--no-min-gen`
at startup to also exclude files based on generated code markers or
unusually long lines.

`repo_overview` corresponds to `analysis.summary` in the CLI JSON output.
To reproduce the console ratio of test to non-test code, calculate
`test_lines.code / (lines.code - test_lines.code)`. The console omits this
ratio when there are no test files or the denominator is zero.

`code_health` accepts `path` and `top`. By default it lists up to 10 directories
and 10 files. It accepts `since` for backward compatibility. Only hotspots
and coupling queries filter by time. If no files match or any file fails
analysis, the result is a JSON object containing `error`. Treat it as a
failed analysis and discard any score.

`hotspots` accepts `path`, `since`, `top` and `functions`. The path and the
filters loaded at startup restrict which current files can appear.
With `functions=true`, the server uses the same batched Git history reads
as the CLI's `--functions` option to estimate hotspots for up to five
functions in each of the first 10 files. A request's `top` overrides the
startup setting, which defaults to 20. A time window with no commits returns
a valid empty report. The CLI also prints a hint to stderr, while MCP
returns compact JSON.

`change_coupling` accepts `path`, `since`, `top`, `focus`, `min_shared`,
`min_coupling`, `max_changeset` and `include_tests`. Only current files
within `path` can appear in pairs. Deleted files and files excluded by the
configuration are omitted. Test files are excluded unless you enable
`include_tests` or set `focus` to a test file. Request parameters take
precedence over startup settings, followed by the CLI defaults.

MCP is enabled by default. For a smaller binary without MCP, build with
`cargo build --no-default-features`.

## Option 2. Install the Agent Skill

The [Codelens Agent Skill](../skills/codelens/SKILL.md) explains when to
use each tool, how to combine them and how to interpret the results.
The four workflows cover exploring an unfamiliar repository, assessing
risk before an edit with focused coupling and function hotspots, comparing
results before and after a refactor, and enforcing quality checks in CI.
It also explains grades, misleading statistics and common sources of noise.

Install the skill for Claude Code with these commands.

```bash
mkdir -p ~/.claude/skills/codelens
curl -fsSL https://raw.githubusercontent.com/DropFan/codelens/rust/skills/codelens/SKILL.md \
  -o ~/.claude/skills/codelens/SKILL.md
```

For a single project, place the file in that project's
`.claude/skills/codelens/` directory. When MCP is available, the skill
guides the agent to prefer MCP tools for read-only queries.

## Option 3. Run the CLI directly

Agents with Bash access can run these commands and read the JSON output
without configuring MCP.

```bash
codelens . -f json                 # Repository stats (tokens, test lines, ULOC), health and cost estimates
codelens health . -f json          # Six dimensions by default, or five with --no-dup-scan
codelens health . --baseline main -f json   # Check for regressions against main
codelens diff main -f json                   # Compare health before and after edits
codelens hotspot . -f json --top 10          # Hotspots and ownership risk
codelens hotspot . --functions -f json       # Function-level hotspots
codelens coupling . -f json                  # Coupling (add --include-tests to include test files)
```

Add these instructions to your project's `CLAUDE.md` or `AGENTS.md`.

```markdown
## Repository analysis
Check risks before editing.
- `codelens health <path> -f json` reports a grade (A-F). Refactor low-scoring files carefully.
- `codelens hotspot . -f json` identifies complex files that change frequently.
- `codelens coupling . --for <file> -f json` finds files that often change together. Add `--include-tests` to include test files.
```

## Estimating context window usage

Run `codelens . --tokens` to estimate how many tokens the repository uses
and whether it fits in common model context windows. Use the estimate to
decide whether to process the entire repository or work module by module.
