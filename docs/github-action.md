# Codelens GitHub Action

**English** | [简体中文](github-action.zh-CN.md)

Use Codelens in CI to fail a pull request check when project health falls
below a threshold or regresses against a baseline. The Action writes the
report to the step summary and updates a single comment on the PR.

CLI versions that support `--emit` generate Markdown, JSON and a badge from
one scan. If you pin an older CLI with `version`, the Action falls back to
three scans.

## Quick start

```yaml
name: Code Health
on:
  pull_request:

permissions:
  contents: read
  pull-requests: write   # Required to comment on the PR

jobs:
  health:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0        # Fetch the baseline branch
      - uses: DropFan/codelens@rust
        with:
          health-model: 'v2'                            # Optional, defaults to v1
          fail-under: 'C'                                # Minimum grade
          baseline: 'origin/${{ github.base_ref }}'      # Regression baseline
          fail-on-regression: 'true'
```

This example checks both an absolute threshold and changes against the
baseline. A project grade below C fails the check even if the grade has
stayed the same. Remove `fail-under` to check only for changes against the
baseline. With v2, insufficient comparison data also fails the regression
check.

## Inputs

| Input | Default | Description |
| --- | --- | --- |
| `path` | `.` | Paths to analyze, separated by spaces. |
| `version` | `latest` | Codelens release tag. The `baseline` check requires a release newer than `v0.1.5-rust`. The Action reports an error if the installed CLI lacks support. |
| `health-model` | Empty | Set to `v1` or `v2`. If empty, the CLI reads `.codelens.toml` and defaults to v1. |
| `fail-under` | Empty | Fail below a grade (A/B/C/D) or numeric score (0-100). With v2, insufficient data also fails this check. |
| `baseline` | Empty | Git ref for comparison. For PRs, use `origin/${{ github.base_ref }}`. |
| `fail-on-regression` | `false` | Fail on regressions or insufficient v2 comparison data. Setting this to `true` without a `baseline` produces an error. |
| `summary` | `true` | Write the report to the step summary. |
| `comment` | `true` | Post or update a PR comment on `pull_request` events. |

## Outputs

| Output | Description |
| --- | --- |
| `score` | Project health score (0-100). |
| `grade` | Project health grade (A-F). |
| `assessment` | `scored`, `insufficient-data` or `unknown` if an older CLI omits the field. |
| `model` | Effective scoring model, such as `default` or `default-v2`. |
| `gate` | `passed` or `failed`. |

## Health badge

The Action generates `codelens-badge.json` in the shields.io endpoint
format. When v2 has too little data, the badge displays a neutral
`insufficient data` label. Publish the file to a gist or `gh-pages` to
display a live badge in your README.

Use the following step in a workflow that runs on `main`. The PR workflow
above skips this step. Replace `<GIST_ID>` with your gist ID.

```yaml
      - name: Update badge gist
        if: github.ref == 'refs/heads/main'
        env:
          GH_TOKEN: ${{ secrets.BADGE_GIST_TOKEN }}   # Requires gist access
        run: gh gist edit <GIST_ID> codelens-badge.json
```

Add the badge to your README.

```markdown
![code health](https://img.shields.io/endpoint?url=https://gist.githubusercontent.com/<USER>/<GIST_ID>/raw/codelens-badge.json)
```

## Usage notes

- **Shallow clones.** The default checkout depth is 1. Use `fetch-depth: 0`
  when comparing against a baseline. The Action tries to fetch a missing
  ref, but a full checkout is more reliable.
- **Private repositories.** The Action downloads binaries from public
  releases, so private repositories need no extra download configuration.
- **PR comments.** Fork PRs typically have a read-only `GITHUB_TOKEN`.
  If posting a comment fails, the Action logs a warning and preserves the
  check result. Set `comment` to `false` to use only the step summary.
