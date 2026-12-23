# Releasing Codelens

**English** | [简体中文](RELEASE.zh-CN.md)

This guide covers preparing, publishing and rolling back a Codelens release.

## Contents

1. [Prerequisites](#prerequisites)
2. [Versioning](#versioning)
3. [Release steps](#release-steps)
4. [Automation](#automation)
5. [Distribution channels](#distribution-channels)
6. [Rollback](#rollback)
7. [Release checklist](#release-checklist)
8. [Troubleshooting](#troubleshooting)

---

## Prerequisites

### 1. Install the tools

```bash
# Version management
cargo install cargo-release

# Optional local security and dependency checks
cargo install cargo-audit
cargo install cargo-deny

# Cross-compilation (optional)
cargo install cross

# Binary size analysis (optional)
cargo install cargo-bloat
```

### 2. Configure crates.io for manual publishing only

The release workflow publishes both packages. Skip local login for routine
release PRs. For manual recovery, verify ownership of both crates.

```bash
# Sign in to crates.io with an API token
cargo login

# Verify access
cargo owner --list codelens-core
cargo owner --list codelens
```

### 3. Configure GitHub secrets

Add these repository secrets under **Settings > Secrets and variables > Actions**.

| Secret | Purpose | Where to get it |
| --- | --- | --- |
| `CARGO_REGISTRY_TOKEN` | Publish to crates.io | [crates.io tokens](https://crates.io/settings/tokens) |
| `HOMEBREW_TAP_TOKEN` | Update the Homebrew tap | GitHub personal access token with the `repo` scope |

---

## Versioning

### Semantic versioning

Follow [SemVer 2.0.0](https://semver.org/).

- **Major** (x.0.0) for incompatible API changes
- **Minor** (0.x.0) for backward-compatible features
- **Patch** (0.0.x) for backward-compatible fixes

### Prereleases

```
0.1.0-alpha.1  # Internal testing
0.1.0-beta.1   # Public testing
0.1.0-rc.1     # Release candidate
0.1.0          # Stable release
```

### Tag names by language

Each language implementation has its own tag suffix. The table shows naming
examples. Check the repository for the branches currently available.

| Branch | Tag format | Example |
| --- | --- | --- |
| `rust` | `v{version}-rust` | `v0.1.0-rust` |
| `python` | `v{version}-python` | `v1.0.0-python` |
| `go` | `v{version}-go` | `v0.1.0-go` |

### Workspace version

All crates share the version defined in the root `Cargo.toml`.

```toml
[workspace.package]
version = "0.1.0"
```

---

## Release steps

Start with a clean working tree and review the unreleased changes in
`CHANGELOG.md`. Create a release branch from the latest `origin/rust`.
Replace the example version `0.4.4` with the intended version. Choose one
of the two preparation methods below.

```bash
git fetch origin rust
git switch -c release/v0.4.4 origin/rust
```

### Using cargo-release (recommended)

Preview the version bump first. Review the versions, dependency update,
changelog and both `rev:` examples before running the second command.
For a minor or major release, replace `patch` in both commands.
The workspace `release.toml` restricts preparation to `release/*` branches
and disables local publishing, tagging and pushing. The CLI package's
`crates/codelens/release.toml` updates the version references in the docs.

```bash
cargo release patch --no-tag --no-push --no-publish
cargo release patch --no-tag --no-push --no-publish --execute
```

Once the version commit is ready, skip to the release PR step.

### Manual release (fallback)

#### 1. Check the starting point

Confirm you are on the release branch created above with no pending edits.

```bash
git status --short --branch
```

#### 2. Update the version

Check every file below. During an automated release, cargo-release updates
versions and applies the `pre-release-replacements` rules in
`crates/codelens/release.toml`. During the manual v0.1.6 release, all of
these replacements had to be made by hand.

- [ ] Update `version` under `[workspace.package]` in the root `Cargo.toml`.
- [ ] Update the `codelens-core` dependency version in `crates/codelens/Cargo.toml`.
- [ ] In `CHANGELOG.md`, replace `[Unreleased]` with `[X.Y.Z] - YYYY-MM-DD`.
  Add a new empty `## [Unreleased]` section below `<!-- next-header -->`.
  Keep the marker in place so cargo-release can perform both edits next time.
- [ ] Set `rev: vX.Y.Z-rust` in the pre-commit example in `README.md`.
- [ ] Update the same `rev: vX.Y.Z-rust` example in the comments in `.pre-commit-hooks.yaml`.

```bash
# Update the workspace and dependency versions
vim Cargo.toml crates/codelens/Cargo.toml

# Update the changelog
vim CHANGELOG.md

# Update rev in both pre-commit examples
vim README.md .pre-commit-hooks.yaml

# Refresh Cargo.lock
cargo check
```

#### 3. Commit the version changes

```bash
git add Cargo.toml crates/codelens/Cargo.toml Cargo.lock CHANGELOG.md README.md .pre-commit-hooks.yaml
git diff --cached
git commit -m "release: v0.4.4"
```

### Open the release PR and wait for CI

Both preparation methods continue here. Run the checks and push only the
release branch once they pass.

```bash
make check
git push -u origin release/v0.4.4
```

Open a PR titled `release: v0.4.4` against `rust`. Confirm all expected checks
pass, then merge with a merge commit. Record the full merge commit SHA.
Wait for branch CI on that exact commit to pass. Keep using that SHA even
if newer changes reach `rust`.

### Tag the verified merge commit

Replace `MERGE_SHA` below with the recorded SHA. Verify that the commit
is on `rust` and that its version matches the tag. Pushing the tag starts
publication, so confirm the target before proceeding.

```bash
git fetch origin rust
git merge-base --is-ancestor MERGE_SHA origin/rust &&
  git show MERGE_SHA:Cargo.toml | grep -Fx 'version = "0.4.4"' &&
  git tag -a v0.4.4-rust MERGE_SHA -m "Release v0.4.4 (Rust)"
```

```bash
git push origin refs/tags/v0.4.4-rust
```

---

## Automation

A push to `rust` runs the regular CI workflow. After it passes, pushing a
`vX.Y.Z-rust` tag triggers the release workflow.

### CI workflow (ci.yml)

1. **Check** compiles the code.
2. **Format** checks formatting.
3. **Clippy** checks for lint warnings.
4. **Test** runs on Linux, macOS and Windows. Linux also tests without MCP.
5. **MSRV** checks compatibility with the minimum supported Rust version.
6. **Security** audits dependencies.
7. **Docs** checks paired guides and local links, then builds the API docs.

PRs also run the title check and an informational code health comparison.

### Release workflow (release.yml)

1. **Verify Release Source** checks that the tagged commit belongs to the
   history of `rust`, validates the tag and version, checks formatting,
   compilation and Clippy, runs tests, builds docs, audits dependencies and
   checks Rust 1.88 compatibility.
2. **Create Release** creates a draft GitHub release.
3. **Build** compiles and uploads binaries for six targets to the draft.
   - `x86_64-unknown-linux-gnu`
   - `x86_64-unknown-linux-musl`
   - `aarch64-unknown-linux-gnu`
   - `x86_64-apple-darwin`
   - `aarch64-apple-darwin`
   - `x86_64-pc-windows-msvc`
4. **Publish crates** waits for all six builds, then publishes
   `codelens-core` followed by `codelens`.
5. **Publish Release** publishes the draft once the builds and both crates.io
   publications succeed.
6. **Homebrew** updates the formula. The job needs public download URLs to
   fetch the assets and compute checksums, so it waits for publication.

> If the `publish-release` job fails, the release stays in draft and the
> Homebrew formula stays unchanged. Publish the draft manually on GitHub
> Releases, then rerun the Homebrew job in Actions. If it still fails,
> follow [Troubleshooting](#troubleshooting) to update the formula manually.

---

## Distribution channels

### 1. GitHub Releases

Each release includes the following artifacts.

- Prebuilt binaries for each target
- Automatically generated release notes
- Source archives

### 2. crates.io

```bash
# Publish manually if automated publishing fails
cargo publish -p codelens-core
sleep 30  # Wait for the crates.io index to update
cargo publish -p codelens
```

Install the CLI from crates.io with Cargo.

```bash
cargo install codelens
```

### 3. Homebrew (macOS/Linux)

Maintain the formula in the [homebrew-tap](https://github.com/DropFan/homebrew-tap)
repository. Use the following template for `codelens.rb`.

```ruby
class Codelens < Formula
  desc "High performance code analysis tool — stats, health scores, hotspots, and trends"
  homepage "https://github.com/DropFan/codelens"
  version "0.1.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/DropFan/codelens/releases/download/v#{version}-rust/codelens-#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "XXXXXXX"
    end
    on_intel do
      url "https://github.com/DropFan/codelens/releases/download/v#{version}-rust/codelens-#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "XXXXXXX"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/DropFan/codelens/releases/download/v#{version}-rust/codelens-#{version}-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "XXXXXXX"
    end
    on_intel do
      url "https://github.com/DropFan/codelens/releases/download/v#{version}-rust/codelens-#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "XXXXXXX"
    end
  end

  def install
    bin.install "codelens"
  end

  test do
    system "#{bin}/codelens", "--version"
  end
end
```

Install from the tap with Homebrew.

```bash
brew tap DropFan/tap
brew install codelens
```

### 4. Optional distribution channels

- **Scoop** on Windows through a Scoop bucket
- **AUR** on Arch Linux with a PKGBUILD
- **Nix** through nixpkgs
- **Docker** as a published image

---

## Rollback

### Yank a release on crates.io

Yank an affected version to prevent new projects from selecting it.

```bash
# Yank the affected version to prevent new projects from selecting it
cargo yank --version 0.1.0 codelens
cargo yank --version 0.1.0 codelens-core

# Undo a yank
cargo yank --undo --version 0.1.0 codelens
```

### Withdraw a GitHub release

Deleting a tag and its release is an exceptional step. Confirm the impact
and obtain maintainer approval first. Never reuse a published version number.

```bash
# Delete the tag
git tag -d v0.1.0-rust
git push origin :refs/tags/v0.1.0-rust

# Delete the release in the GitHub web interface
```

### Prepare a patch release

Merge the fix into `rust` through a pull request, then follow the
[release steps](#release-steps) to prepare a new patch version.

---

## Release checklist

Before publishing, confirm each item.

- [ ] All tests pass.
- [ ] `CHANGELOG.md` is up to date.
- [ ] The version number is correct.
- [ ] The `rev:` examples in `README.md` and `.pre-commit-hooks.yaml` point to
  the new release. Verify these manually if you bypass cargo-release.
- [ ] The documentation is up to date.
- [ ] `cargo audit` reports no vulnerabilities.
- [ ] All CI checks pass.

After publishing, verify the results.

- [ ] The `publish-release` job has published the GitHub release.
- [ ] The binaries for all targets are available for download.
- [ ] Both crates are published on crates.io.
- [ ] `cargo install codelens` succeeds.
- [ ] The Homebrew formula is up to date, if applicable.

---

## Troubleshooting

### Publishing to crates.io failed

1. Check that `CARGO_REGISTRY_TOKEN` is valid.
2. Confirm that another project has not claimed the crate name.
3. Check the metadata in `Cargo.toml` for missing fields.

### A cross-platform build failed

1. Check the `cross` installation.
2. Confirm that Docker is running. The `cross` tool uses it for builds.
3. Inspect the build logs for the specific error.

### The Homebrew update failed

1. Check the permissions of `HOMEBREW_TAP_TOKEN`.
2. Confirm that the tap repository exists.
3. Update the formula manually and open a pull request.
