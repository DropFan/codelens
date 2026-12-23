# Codelens development guide

**English** | [简体中文](DEVELOPMENT.zh-CN.md)

This guide covers the `rust` branch. See [Contributing](../CONTRIBUTING.md)
for setup, local checks, commit conventions and pull requests. Maintainers
can find publishing instructions in the [release guide](RELEASE.md).
See the [architecture guide](ARCHITECTURE.md) to trace a scan from input
to report.

## Where to make a change

Start by identifying which behavior you want to change. For example,
`codelens-core` calculates the health score, the output module formats it,
and the CLI decides whether the command should exit with a failure status.

| Area | Start here | Responsibility |
| --- | --- | --- |
| File analysis | [analyzer](../crates/codelens-core/src/analyzer/mod.rs) | Analyze individual files, aggregate statistics and compute complexity. |
| Language detection | [languages.toml](../crates/codelens-core/languages.toml), [registry.rs](../crates/codelens-core/src/language/registry.rs) | Define syntax rules and resolve filename and extension conflicts. |
| Health, hotspots and trends | [insight](../crates/codelens-core/src/insight/mod.rs) | Compute metrics from analysis results or Git history for both the CLI and MCP. |
| Report output | [output](../crates/codelens-core/src/output/mod.rs) | Render the same report in multiple formats and keep metric definitions consistent. |
| Arguments and configuration | [cli.rs](../crates/codelens/src/cli.rs), [settings.rs](../crates/codelens/src/commands/settings.rs) | Define and validate arguments, load configuration and apply overrides. |
| Command execution | [commands](../crates/codelens/src/commands/mod.rs) | Call the core library, write reports and set exit codes. |
| MCP server | [mcp.rs](../crates/codelens/src/mcp.rs), [request.rs](../crates/codelens/src/mcp/request.rs), [cache.rs](../crates/codelens/src/mcp/cache.rs) | Translate requests, reuse the core analysis logic and manage the cache. |

## Coding conventions

- Keep public guides in `docs/` bilingual. Use `name.md` for English and
  `name.zh-CN.md` for Simplified Chinese. Link the two versions at the top,
  link to related guides in the same language and update both in the same PR.
- Follow rustfmt and Clippy. Use English for identifiers, comments and Rustdoc.
  Explain design decisions, edge cases and compatibility constraints in comments.
  Document any lint exceptions and keep them as narrow as possible.
- Keep items private by default. Use `pub(super)` or `pub(crate)` for internal
  sharing. Document inputs, return values and possible errors for new public
  APIs in Rustdoc. Include examples where useful.
- Return recoverable errors through [Error and Result](../crates/codelens-core/src/error.rs)
  in the core library. In commands, use `anyhow::Context` to identify the
  operation and path. Avoid `unwrap()`, `expect()` and `panic!()` for invalid
  input, file I/O errors and Git failures. If an internal operation cannot
  fail, explain what guarantees that.
- Send CLI diagnostics to stderr and reserve stdout for reports. The MCP
  server exchanges messages over stdin and stdout. Keep debug output off
  that channel.
- Group code by responsibility. If a function parses, computes and renders,
  extract logic you can test independently. For example, you can test the
  [health gate](../crates/codelens/src/commands/health/gate.rs) directly
  with a report.
- Prefer existing dependencies. Before adding one, explain its purpose,
  alternatives and impact on the minimum supported Rust version. Keep
  MCP-only code and dependencies behind the `mcp` feature.

## Testing common changes

For a bug fix, reproduce the problem with a minimal input and confirm that
the test fails before the fix. Commit the fix and regression test together.
Put unit tests in a nearby `#[cfg(test)]` module. Use the relevant crate's
`tests/` directory for interactions between modules, CLI behavior and public
APIs.

### Adding a language or changing detection rules

1. Check whether another built-in language already claims the filename or
   extension. Choose and test a default for conflicts, as with Objective-C
   and MATLAB for `.m` files.
2. Use a small source sample to check the detected language and the counts
   of code, comment and blank lines. Where relevant, cover comment markers
   inside strings, multiline comments and nested comments.
3. Reuse [build_registry](../crates/codelens-core/src/lib.rs) in analysis
   entry points. It loads built-in definitions, then the custom language
   file, then applies `--count-as`. Verify that user overrides still work.

### Changing configuration, the CLI or MCP

- Define defaults, valid ranges and error messages. Explicit CLI arguments
  generally take precedence over configuration files, which override built-in
  defaults. Test omitted options, explicit overrides and invalid input.
  Update help text, examples and user documentation.
- Compare CLI and MCP results for the same inputs. See the
  [hotspot comparison tests](../crates/codelens/tests/hotspot_cli_mcp.rs).
  When changing filters, path handling or language rules, check that the
  MCP cache refreshes when those inputs change.
- Preserve existing flags, defaults, exit codes, MCP tool names and request
  fields. For GitHub Action changes, check [action.yml](../action.yml),
  the [Action guide](github-action.md) and the
  [Action tests](../crates/codelens/tests/action_contract.rs) together.

### Changing scores, snapshots or reports

- Use fixed inputs to check scores, grades, threshold boundaries and behavior
  when data is insufficient. Use the same scoring model on both sides of a
  baseline comparison. Explain whether users need to rebuild their baselines
  and verify that older snapshots still load.
- Check JSON field names, types and optional fields, CSV headers and column
  order, and precision and defaults across formats. See the
  [output compatibility tests](../crates/codelens-core/tests/output_compatibility.rs)
  and [trend report tests](../crates/codelens-core/tests/trend_output_compatibility.rs).
  Review each difference before updating expected output. Explain any
  user-visible changes in the PR.
- If a breaking change is necessary, discuss its impact first. Show the old
  and new usage, provide migration steps and flag the change in the
  [changelog](../CHANGELOG.md#unreleased).

### Portability and performance

- Use temporary directories and isolated test repositories. Set the commit
  identity explicitly in Git tests. Avoid assumptions about local Git settings,
  directory names, path separators or line endings. Follow
  [.gitattributes](../.gitattributes) for output fixtures.
- For performance changes, use the [counting benchmarks](../crates/codelens-core/benches/counting.rs)
  or [workflow benchmarks](../crates/codelens-core/benches/workflows.rs).
  Compare the same input in the same environment before and after the change.
  Record the toolchain, input size, commands and timings. Verify that the
  analysis still produces the expected results.
