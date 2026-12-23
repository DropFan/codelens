# Contributing to Codelens

Use the `rust` branch for the Rust library, CLI, MCP server and GitHub Action.
Issues and pull requests are welcome in English or Chinese.
Follow our [code of conduct](CODE_OF_CONDUCT.md) and use the
[security policy](SECURITY.md) for private reports.

## Start a change

1. Search [issues](https://github.com/DropFan/codelens/issues) and
   [pull requests](https://github.com/DropFan/codelens/pulls) for related work.
   Include the Codelens version, OS, command, minimal input and expected and
   actual results when reporting a bug. Remove private data from examples.
2. Discuss new dependencies, changes to public interfaces or scoring rules,
   and large refactors in an issue first. Small fixes and documentation edits
   can go straight to a pull request.
3. Fork the repository if you need a place to push. Start a short-lived branch
   from the latest upstream `rust`. Use `<type>/<short-description>`, for
   example `fix/mcp-cache` or `docs/language-examples`.

## Build and test

Install Git and stable Rust with rustfmt and Clippy. The minimum supported
Rust version is **1.88**. Run commands from the workspace root.

```sh
cargo run --locked -p codelens -- --help
cargo test --locked -p codelens-core --test output_compatibility
```

For code changes, run the relevant tests while working. Before requesting
review, run `make check` with Make and Bash, or run the individual Cargo
checks below. The [CI workflow](.github/workflows/ci.yml) tests all
features on three platforms and also checks the CLI without MCP on Linux.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test --locked -p codelens --no-default-features
```

The last check builds API docs with warnings treated as errors. This example
uses a POSIX shell.

```sh
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
```

For Markdown-only edits, run `make guides` to check local links and paired
translations, then check examples and rendering. CI also checks
the minimum Rust version, runs tests on Linux, macOS and Windows, and audits
dependencies. With Rust 1.88 installed via rustup, run `make msrv` locally.
Use `make bench` to run both benchmark suites. Report any skipped checks.

The informational PR health report compares `crates/` with the base commit
using a fixed release of Codelens. See the Actions job summary for the
results. A score change does not block merging.

## Keep changes easy to review

- Share analysis and scoring in `codelens-core`. Keep argument handling, exit
  codes and MCP requests in `codelens`. Use English for identifiers, code
  comments and Rustdoc. See the [development guide](docs/DEVELOPMENT.md)
  for examples and test locations.
- Reproduce a bug with a failing test, then include the fix and regression
  test together. For performance changes, include reproducible measurements.
- Preserve public Rust APIs, CLI flags and exit codes, machine-readable output,
  MCP tools, Action inputs and outputs, and saved snapshots. Explain any
  incompatible change and how users can migrate.
- Update affected help text, examples and docs. Add user-visible changes to
  [Unreleased](CHANGELOG.md#unreleased) in English. Leave version bumps and
  release tags to maintainers.

## Git conventions

Keep one logical change per commit. Separate unrelated refactoring, formatting
and dependency updates. Each commit should build and pass its relevant tests.
Review the staged diff and exclude local tool settings, credentials, reports
and build artifacts. Include `Cargo.lock` when dependency changes require it.

Use `<type>(<scope>): <subject>` for commits and PR titles. The scope is
optional. Use letters, numbers, periods, underscores or hyphens in scopes.
An optional `!` before the colon signals a breaking change. Use a short
imperative subject without a trailing period. English
is preferred, Chinese is welcome. Use the body to explain why the change is
needed and mention any migration steps.

```text
fix(mcp): refresh cached results when ignore rules change
test(output): cover CSV column order
docs: explain how to add a language
```

| Type | Use |
| --- | --- |
| `feat`, `fix`, `perf` | New behavior, bug fixes, performance improvements |
| `refactor`, `style` | Internal restructuring or formatting without behavior changes |
| `test`, `docs` | Tests or documentation |
| `ci`, `build`, `deps`, `chore` | Automation, builds, dependencies or maintenance |
| `revert`, `release` | Reverting changes or preparing a release |

Choose a scope that identifies the affected area, such as `cli`, `mcp`,
`analyzer`, `config`, `health`, `output` or `git`.

## Open and merge a pull request

1. Push your topic branch and open a PR against `DropFan/codelens:rust`.
   Keep it focused on one outcome. Link the issue if one exists.
2. Describe the problem, the change and how you verified it. Show before
   and after examples for CLI or report changes. Call out compatibility
   risks and any checks you skipped.
3. Address review comments on the same branch. If conflicts arise, merge
   the latest upstream `rust` into your branch, resolve them and rerun the
   affected tests. Avoid rewriting shared history. Never force-push to
   `rust` or move a published release tag.
4. Maintainers check that the expected CI jobs passed on the latest revision
   and review discussions are resolved. Use a merge commit by default to
   preserve individual commits. If that option is unavailable, ask the
   maintainer before switching merge methods. Follow the
   [release guide](docs/RELEASE.md) for publishing.

The [proposed branch rules](.github/rulesets/rust.json) are a disabled
template. Committing this file does not change GitHub settings. Before
activation, verify the check names on a real PR, including a fork PR.
The template requires a PR and resolved review threads, permits merge
commits, and blocks deletion and force pushes. It allows a sole maintainer
to merge without a second reviewer. The health report stays advisory.
