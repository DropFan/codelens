---
name: codelens
description: >-
  Analyze codebase health with the codelens CLI: code stats, health scores
  (A-F), change hotspots, change coupling, ref-to-ref health diffs, and CI
  quality gates. Use this skill whenever the user asks about code quality,
  code health, technical debt, refactoring risk, "which files are risky or
  need refactoring", "what usually changes together", knowledge silos / bus
  factor, sizing up an unfamiliar repository, proving a refactor actually
  helped, or wiring a quality gate into CI or pre-commit — even when the user
  never mentions codelens by name. Also use it before large refactors to
  capture a baseline, and after them to measure the delta.
---

# Codelens: code health analysis workflows

Codelens is a fast code analysis CLI (Rust). It reads a source tree (and its
git history) and answers: how big is this codebase, how healthy is it, where
are the risky files, what changes together, and did this change make things
better or worse.

## Ground rules

- **`--help` is the source of truth.** Run `codelens --help` and
  `codelens <subcommand> --help` for flags, defaults, and output formats.
  This skill teaches workflows and interpretation; do not assume flag
  details from memory.
- **Use `-f json` when you consume the output yourself.** The console
  format is for humans. Explore the JSON shape with `jq` keys rather than
  assuming a schema.
- **Prefer MCP for quick read-only queries** when connected. Use
  `repo_overview` for summary counts, `code_health` for the current score,
  `file_metrics` for one source file, and `hotspots` or `change_coupling`
  for Git history. Only the two history tools apply `since`. Check for an
  `error` field before interpreting the result.
- Set custom languages, filters and scoring at server startup, e.g.
  `codelens mcp --languages-file my.toml --health-model v2`. Use the CLI
  for one-off overrides, diffs, snapshots, gates and cost estimates.
- If `codelens` is not installed: `brew install DropFan/tap/codelens` or
  `cargo install codelens` (source: https://github.com/DropFan/codelens).

## Workflow 1 — Size up an unfamiliar repository

Use when onboarding onto a codebase or before estimating work in it.

```bash
codelens .                      # stats + health + cost estimate in one report
codelens health . --top 10      # worst files and directories, A-F grades
codelens health . --health-model v2  # file-first scoring + confidence
codelens health . --health-model v1  # reproduce historical scores
codelens hotspot .              # risky files: frequently changed AND complex
codelens estimate . --model cocomo2  # cost and schedule for a single model
```

Read it in this order: overall size and language mix → project grade →
which directories drag the grade down → which files are hotspots. A file
that is both a hotspot and low-graded is where bugs most likely live; that
is the first place to be careful in.

The hotspot table also flags **knowledge islands**: risky files owned
almost entirely by one author. Treat those as review/bus-factor risks, not
just code-quality risks.

## Workflow 2 — Risk assessment before touching a file

Use before editing or refactoring a specific file the user cares about.

```bash
codelens hotspot . --functions          # which functions absorb the churn
codelens coupling . --for <FILE>        # what usually changes together with it
codelens health <dir-of-file> --top 5   # local health context
```

Interpretation:

- Coupling percentages are `shared commits / average commits of the pair`.
  High coupling with a file *outside* its module is a hidden dependency —
  plan to touch both, or you will ship half a change.
- Test files are excluded from coupling by default (a test changing with
  its implementation is expected, not a hidden dependency). Add
  `--include-tests` when the user explicitly wants the test blast radius;
  pointing `--for` at a test file includes tests automatically.
- `--functions` estimates churn from Git diff hunks for up to 10 hotspot
  files and 5 functions per file. Missing details can reflect these limits.
- An empty coupling result usually means the default noise thresholds are
  too strict for a low-churn file, not that nothing is coupled — lower
  `--min-shared` and `--min-coupling` and retry before concluding the file
  is isolated.

## Workflow 3 — Prove a refactor helped (or catch a regression)

Capture evidence, don't guess. Two interchangeable approaches:

**Git refs** (no preparation needed):

```bash
codelens diff <BASE-REF>                # base ref vs working tree
codelens diff <REF-A>..<REF-B>          # two refs
```

**Snapshots** (works without clean refs, persists across sessions):

```bash
codelens trend --save --label before-refactor    # before starting
codelens health . --baseline latest              # after: delta vs snapshot
```

Report the movement, not just the endpoint: "health 79.7 (C) → 84.2 (B),
file-size dimension F → A" is the sentence the user wants. Per-file grade
drops listed by `diff` are the regressions to fix before shipping.

Snapshots store measurements. `trend --save` takes no `--health-model` flag.
Choose the model once at comparison time with
`codelens health . --baseline latest --health-model v2` or
`codelens diff main --health-model v2`. It applies to both sides. v2 comparisons
automatically limit old snapshots to measurements available on both sides.
A switch between `tests-only` and `production` is reported as a scope change
and excluded from project-score regression checks.

## Workflow 4 — Quality gates in CI

Use when the user wants declining code health to block PRs.

```bash
codelens health . --fail-under B                        # absolute gate
codelens health . --baseline main --fail-on-regression  # only NEW debt fails
codelens diff main --fail-on-regression                 # ref-to-ref gate
```

Choosing a gate: `--fail-under` enforces a floor (legacy debt counts);
`--fail-on-regression` implements "clean as you code" (only changes fail
the gate, pre-existing debt never does) — usually the right default for
older codebases. With v2, measurement coverage below 60% is
`insufficient-data`: keep the numeric value as an estimate, but never let it
pass either gate.

The official GitHub Action exposes the same choice and reports the effective
model and assessment:

```yaml
- uses: DropFan/codelens@rust
  id: codelens
  with:
    health-model: 'v2'
    baseline: 'origin/${{ github.base_ref }}'
    fail-on-regression: 'true'
# Read steps.codelens.outputs.model and steps.codelens.outputs.assessment.
```

See the repository README for the full Action and pre-commit wiring.

## Interpretation guide (stable concepts)

- **Grades**: A is healthy, C is "needs attention", F marks serious debt.
  The default v1 pipeline preserves historical scores, including the original
  function matcher and all-bracket nesting metric. Use `--health-model v2` to
  score files first and aggregate those files directly across production
  languages; per-language scores explain the composition rather than feeding
  a second project-level weighting pass. v2 reports test health separately.
- **Hotspot = churn × complexity.** Frequently changed simple files are
  fine; complex stable files are fine; the intersection is where defects
  cluster. Age and author concentration qualify the risk.
- **A dimension can be legitimately absent.** On very large repositories,
  `--no-dup-scan` skips duplication collection to save memory; the health
  score then omits that dimension and renormalizes — it is *not* scored as
  perfect. Machine-readable output names the scoring model so you can tell.
- **Scan scope** follows ignore rules, Linguist attributes and smart
  directory exclusions by default. Add `--no-min-gen` to also skip files
  with generated markers or unusually long lines. Check the counted files
  with `codelens . --by-file`.
- **Ordinary test stats count separate test FILES only.** They can show a
  near-zero Test Files/Test Ratio for languages that inline tests into source
  files. v2 health reports separately score configured inline test regions
  (currently Rust `#[cfg(test)]` and Zig `test` blocks); do not use the
  ordinary ratio alone to claim that such a project lacks tests.

## Situational flags worth knowing

| Situation | Flag |
|---|---|
| Huge repo, memory pressure | `--no-dup-scan` |
| File-first health with confidence and inline-test separation | `--health-model v2` |
| Reproduce a historical health gate | `--health-model v1` |
| Agent-consumed output | `-f json` (also: csv, markdown, html, openmetrics; SARIF excludes trend/estimate) |
| Unrecognized in-house language / DSL | `--languages-file <toml>` (schema in README) |
| Extension counted as wrong language | `--count-as ext:lang` |
| Monorepo subtree | pass the subdirectory as the path argument |

Anything else: `codelens <subcommand> --help`.
