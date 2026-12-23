# Codelens architecture

**English** | [简体中文](ARCHITECTURE.zh-CN.md)

## 1. System overview

The central object is an **`AnalysisResult`**. It describes what Codelens
measured in a set of files. Commands choose what to do with those measurements.
A health check scores them, a hotspot query joins them with Git history, and
a snapshot saves them for later. A trend comparison can read two snapshots
without opening the source files again.

The arrows below show calls. A Rust application can enter through the library
without the CLI. The GitHub Action and pre-commit hooks run the CLI.

```mermaid
flowchart TD
    subgraph Binary["codelens"]
        CLI["CLI"] --> App["Command handlers and shared functions"]
        MCP["MCP server"] --> App
        MCP --> Cache["In-memory scan cache"]
    end
    subgraph Core["codelens-core"]
        Scan["File analysis"]
        Git["Git client"]
        Insights["Scoring and other analyses"]
        Snapshots["Snapshot storage"]
        Render["Report formatters"]
    end
    Shell["Terminal, GitHub Action, pre-commit"] --> CLI
    Agent["Coding agent"] --> MCP
    Rust["Rust application"] --> Scan
    Cache --> Scan
    App --> Scan
    App --> Git
    MCP --> Git
    App --> Snapshots
    App --> Insights
    MCP --> Insights
    App --> Render
```

## 2. Design goals

- **Measure once, reuse the result.** The default command builds statistics,
  health and cost estimates from one scan. Extra output formats reuse the
  report. A comparison may need an additional scan for the baseline.
- **Keep comparisons meaningful.** Paths, selected files and available
  measurements affect the score. Both sides must use comparable inputs.
- **Preserve the difference between zero and unknown.** A language with no
  function detector and a file with zero functions provide different evidence.
  Scoring and automation need to distinguish those cases.

## 3. Workspace boundaries

| Package | Responsibilities | Key boundary |
| --- | --- | --- |
| [`codelens-core`](../crates/codelens-core/src/lib.rs) | Language rules, file traversal, measurements, Git access, snapshots, analysis algorithms and renderers | `analyze(paths, config)` returns measurements. Library callers select any further analyses and output. |
| [`codelens`](../crates/codelens/src/main.rs) | Argument validation, configuration, command execution, MCP, output destinations and process exit codes | Depends on the core library. Its [`commands`](../crates/codelens/src/commands/mod.rs) module also contains functions shared with MCP. |

The [workspace](../Cargo.toml) versions both crates together. The
[binary package](../crates/codelens/Cargo.toml) enables MCP by default.
Disabling its default features removes the MCP entry point and its optional
runtime dependencies while keeping the CLI and core analysis available.

## 4. From paths to measurements

[The pipeline](../crates/codelens-core/src/analyzer/pipeline.rs) checks input
paths and removes redundant roots before collecting any line data. For
example, scanning both `crates` and `crates/codelens` should count each
physical source file once. The remaining roots are visited in turn, with
parallel work inside each walk.

```mermaid
flowchart TD
    Roots["Paths and Config"] --> Prep["Deduplicate roots and build language registry"]
    Prep --> Walk["ParallelWalker and path filters"]
    Walk --> Worker["Worker reads bytes and runs FileAnalyzer"]
    Walk -->|Skips and errors| Queue["Bounded result queue"]
    Worker --> Queue
    Worker --> Extra["Line hashes and inline test measurements"]
    Queue --> Collect["Concurrent collector: files, skips, errors"]
    Collect --> Finish["Finalize per-file and project statistics"]
    Extra --> Finish
    Finish --> Result["AnalysisResult"]
```

1. **Select paths.** The [walker](../crates/codelens-core/src/walker/parallel.rs)
   applies ignore files, depth and symlink settings. The [filter chain](../crates/codelens-core/src/filter/chain.rs)
   checks Codelens state directories, explicit patterns and default exclusions.
   With `--all`, explicit filters and version-control metadata exclusions still apply.
2. **Read and classify.** Each worker reuses a byte buffer. The
   [file analyzer](../crates/codelens-core/src/analyzer/file.rs) checks Linguist
   attributes, resolves language overrides, then uses filename or extension
   rules and a shebang fallback. It checks language filters, binary content,
   optional generated-file and duplicate-file filters, and line limits.
3. **Measure.** A [byte-level state machine](../crates/codelens-core/src/analyzer/counter.rs)
   distinguishes code, comments, strings and blank lines. The
   [complexity analyzer](../crates/codelens-core/src/analyzer/complexity.rs)
   uses language rules to measure functions, control flow and nesting.
   [Supplemental measurements](../crates/codelens-core/src/analyzer/measurements.rs)
   preserve whole-file statistics while recording supported inline test regions.
4. **Collect and finalize.** Workers send file statistics or skip reasons through
   a queue with room for 1,000 results. A collector drains it while the walk
   is running. Waiting for all workers first could leave them blocked on a full
   queue. Once all roots finish, the pipeline fills in duplication counts,
   attaches region data and builds the summary.

Two options control different kinds of duplication. `--no-duplicates` skips
repeated whole-file content. `--no-dup-scan` disables [line-level analysis](../crates/codelens-core/src/analyzer/duplication.rs).
With line analysis enabled, distinct hashes of trimmed nonblank lines give
the unique line count (ULOC). Lines under eight trimmed bytes still contribute
to ULOC but are excluded from duplication scoring.

## 5. Data model

This diagram shows selected fields of the [scan types](../crates/codelens-core/src/analyzer/stats.rs).
The arrows mean “contains”. The separate [report types](../crates/codelens-core/src/output/format.rs)
describe the result of a specific command.

```mermaid
flowchart TD
    A["AnalysisResult"] --> F["files: FileStats per path"]
    A --> S["summary: Summary"]
    A --> C["elapsed, scanned_files, skipped_files, error_files"]
    F --> L["LineStats and Complexity"]
    F --> D["path, language, size, duplicate_lines"]
    S --> Totals["Totals, tokens, test counts and ULOC"]
    S --> Languages["by_language: LanguageSummary"]
    S --> Regions["health_regions: HealthRegions by path"]
    Regions --> Parts["production and tests: RegionStats"]
```

`FileStats` describes a whole file. A source file with inline tests can also
have two logical regions. These regions give v2 separate inputs without
double-counting the file in the project totals. The summary records whether
duplication and inline test detection ran. A skipped measurement must not be
interpreted as evidence of zero duplication.

Filtered files and failures have distinct counters. For example, an
unrecognized language can produce a filtered result. A read failure increments
`error_files`. A caller can receive an `AnalysisResult` even when some files
failed, so each command must decide whether it has enough data.

## 6. Analyses and their inputs

| Operation | Input | Result |
| --- | --- | --- |
| [Default command](../crates/codelens/src/commands/mod.rs) | Current scan | `CombinedReport` with `analysis`, `health` and `estimation` |
| [health](../crates/codelens/src/commands/health.rs) | Current scan, optionally a snapshot or Git ref | `HealthReport` with an optional `RegressionReport` |
| [hotspot](../crates/codelens/src/commands/hotspot.rs) | Current files and Git history | Ranked files with change frequency, complexity, age and authorship |
| [coupling](../crates/codelens/src/commands/coupling.rs) | Eligible paths and Git commits | Pairs of files frequently changed together |
| [diff](../crates/codelens/src/commands/diff.rs) | A Git ref and either the working tree or another ref | Metric deltas and health regressions |
| [trend](../crates/codelens/src/commands/trend.rs) | Current scan for save, stored data for list and comparison | A saved snapshot, a list or a trend report |
| [estimate](../crates/codelens/src/commands/estimate.rs) | Scan summary and cost assumptions | One estimate or a comparison of COCOMO Basic, COCOMO II, Putnam and LOCOMO |

### Health and regression

[Health scoring](../crates/codelens-core/src/insight/health.rs) dispatches
through the selected [scoring model](../crates/codelens-core/src/insight/scoring/mod.rs).

- **v1** is the compatibility default. It aggregates raw metrics over the
  full set of files before computing the project score.
- **v2** excludes designated non-code languages and scores individual files.
  It separates test files and recognized inline test regions. Production code
  determines the primary score when available. A test-only scan uses the tests
  as its primary scope. Missing dimensions are omitted and the remaining
  weights are normalized.

For v2 the project score combines 90% of the weighted mean with 10% of the
mean for the lowest-scoring 10% of total weight. File weights are proportional
to the square root of code lines, with a minimum of one. This limits the
influence of very large files while keeping poorly scoring files visible.
Below 60% measurement coverage, v2 reports `insufficient-data`. Coverage
here measures how much of the scoring model could be evaluated.

[Comparison preparation](../crates/codelens/src/commands/compare.rs)
aligns paths, removes submodule files from both sides and validates both
results. A Git ref is scanned in a temporary worktree. A snapshot already
contains measurements. For `health --baseline`, snapshot resolution takes
precedence over Git ref lookup.

The main score and `--fail-under` use current measurements. The
[regression calculation](../crates/codelens-core/src/insight/health/regression.rs)
scores both sides with shared inputs. For example, when comparing with an
older snapshot that lacks duplication data, the comparison can omit that
dimension even when the main report includes it. A grade drop, a loss of at
least five points or a new F-grade file can fail the regression check. A
switch between production and test-only scope suppresses the project-level
regression decision. File checks still apply.

### History and time

The [Git client](../crates/codelens-core/src/git/mod.rs) runs Git commands.
A [hotspot](../crates/codelens-core/src/insight/hotspot.rs) ranks a current
file by commit frequency and cyclomatic complexity. Age and author
concentration add context. Function-level hotspots estimate touches by
matching historical change hunks against current function spans.

[Coupling](../crates/codelens-core/src/insight/coupling.rs) divides shared
commits by the average of the two files' commit counts. Oversized commits
are excluded from pair counts based on their size before path filtering.
They still contribute to each file's commit count. Tests are excluded by
default unless requested or selected as the focus.

[Diff](../crates/codelens-core/src/insight/diff.rs) compares analyzed trees.
`A...B` starts at the merge base, while `A..B` compares the two refs directly.
[Trend](../crates/codelens-core/src/insight/trend.rs) compares saved summaries
and reports changes by language. Both paths reuse `compute_delta`. Only the
diff path also evaluates health regressions.

## 7. How CLI and MCP share code

[main.rs](../crates/codelens/src/main.rs) calls the [CLI parser](../crates/codelens/src/cli.rs)
and dispatches the command. With `codelens mcp`, the same binary starts a
long-lived server. The diagram follows two requests for hotspots.

```mermaid
flowchart TD
    CLI["CLI hotspot"] --> Args["CLI flags and configuration"]
    Args --> Fresh["New scan"]
    Args --> History["Git history"]
    MCP["MCP hotspots"] --> Request["Tool arguments and server configuration"]
    Request --> Cached["Cached or new scan"]
    Request --> History
    Fresh --> Shared["commands::hotspot::analyze_hotspots_from_history"]
    Cached --> Shared
    History --> Shared
    Shared --> Core["Core hotspot calculation"]
    Core --> Report["HotspotReport"]
    Report --> Pretty["CLI formatter and output destination"]
    Report --> JSON["MCP JSON response"]
```

The [MCP handlers](../crates/codelens/src/mcp.rs) use blocking tasks for
analysis. They reuse functions in the binary's `commands` module for
selecting the scoring model, validating health scans and assembling hotspot
and coupling reports. Both entry points call the same underlying algorithms.
MCP serializes results directly and returns errors as JSON. CLI-specific
formatting, messages and exit codes stay on the CLI path.

## 8. Output and failure behavior

[CLI reporting](../crates/codelens/src/commands/reporting.rs) selects a
[core formatter](../crates/codelens-core/src/output/mod.rs) and writes to
stdout or a file. `health --emit` can send one report to several formatters.
The default HTML dashboard also tries to add hotspots and coupling from
90 days of Git history and a comparison with the latest snapshot. Missing
history or snapshots produce explanatory notes.

Try these commands from the repository root with Codelens installed.

```sh
codelens crates -f json
codelens health crates --health-model v2 -f json
codelens health crates --health-model v2 -f json --fail-under 100
codelens health crates --health-model v2 -f json --min-lines 99999999
```

The first command returns the combined document. In the second,
`run_health` checks the scan, selects the v2 model and calls `health::score`.
It wraps the result in `Report::Health` and sends it to the JSON formatter.
Read `health.score` from the first command and the top-level `score` from
the second. The last two commands illustrate different
failure paths for this source tree with default settings.

| Condition | CLI behavior |
| --- | --- |
| Valid scan, score below the requested threshold | Evaluate the [gate](../crates/codelens/src/commands/health/gate.rs), write the requested report, then return exit code 1. |
| No matching files or a scan with file errors | Reject the scan before scoring. Return exit code 1 without a health report. |

Diagnostics go to stderr. A caller should check the exit code **and** whether
a report was produced. Quiet mode suppresses terminal reports but still
allows explicit file output.

## 9. Configuration and language rules

[Configuration resolution](../crates/codelens/src/commands/settings.rs)
starts with defaults, applies the selected configuration file, then applies
explicit CLI options. The default lookup checks `.codelens.toml` in the
working directory. `--config` selects a file and `--no-config` skips loading.
A relative `languages_file` in a [configuration file](../crates/codelens-core/src/config/file.rs)
is resolved relative to that file's directory.

The [language registry](../crates/codelens-core/src/language/registry.rs)
starts with [built-in definitions](../crates/codelens-core/languages.toml).
`build_registry` loads any custom language file, then applies `--count-as`.
A custom definition with an existing ID replaces the entire definition.
A recognized Linguist override can still select a language for an individual
file before ordinary detection.

## 10. Cache and snapshots

| Property | [MCP analysis cache](../crates/codelens/src/mcp/cache.rs) | [Trend snapshots](../crates/codelens-core/src/insight/trend.rs) |
| --- | --- | --- |
| Purpose | Reuse a scan during a server session | Compare measurements across sessions |
| Lifetime | In memory, up to eight requested paths | Files in `.codelens/snapshots/` under the first requested root |
| Contents | Requested path, observed filesystem state and shared scan result | Versioned result, timestamp, optional label, Git metadata when available and scan scope in newer snapshots |
| Reuse | Compare observed state before reuse | Check compatible scopes when both sides record them |

A cache hit still requires a metadata walk. The cache checks paths, types,
sizes and modification times, including relevant parent ignore files and
external language definitions. It stores a new result only if the observed
state matches before and after the scan. Hotspot and coupling requests read
Git history separately. Restart the server after changing startup options
or `.codelens.toml`.

`trend --save` scans every requested root. The CLI stores the snapshot under
the first one. Snapshot format v2 introduced portable paths and v3 added
scan scope, including filters and language settings. These version numbers
are independent of the health model. When both scopes are recorded,
`trend` comparisons and `health --baseline` reject mismatches. For older
snapshots without that information, verify the original inputs yourself.

## 11. Integration boundaries

- The [GitHub Action](../action.yml) installs a released CLI, runs `health`,
  reads JSON fields and uses the exit status for the check. Markdown feeds
  the summary and optional PR comment. See the [Action guide](github-action.md).
- The [pre-commit hooks](../.pre-commit-hooks.yaml) invoke the installed
  binary without passing staged filenames. The default health hook checks
  the project against grade C.
- [AI clients](ai-integration.md) can use MCP over standard input and output
  or invoke the CLI. The [Agent Skill](../skills/codelens/SKILL.md)
  documents workflows. The server and CLI perform the analysis.

## 12. Design trade-offs and change impact

| Decision | Benefit | Cost or limit |
| --- | --- | --- |
| Keep per-file data and line hashes during the scan | Multiple reports can reuse one analysis and account for duplicates across files. | The bounded queue limits pending messages. Retained metrics and hashes still grow with input size. |
| Analyze Git refs in temporary worktrees | The same file analyzer handles historical and current trees. | Comparing refs needs available Git objects, temporary disk space and permission to create worktrees. |
| Reuse metadata to validate cached scans | Repeated requests can skip parsing unchanged files. | Directory traversal still costs time. Content changes that preserve the tracked metadata can go undetected. |
| Share command functions between CLI and MCP | History filters and scoring choices can agree across clients. | A change inside `commands` can affect MCP even when the core library is unchanged. |

When adding a metric, trace it from file measurement through aggregation,
snapshot compatibility and scoring to the affected reports. For a display
change, start at the formatter and check which consumers use it. The
[development guide](DEVELOPMENT.md) maps common changes to regression tests.
