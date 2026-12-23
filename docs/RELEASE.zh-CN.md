# Codelens 发布流程

[English](RELEASE.md) | **简体中文**

本文档描述 codelens 的完整发布流程，遵循 Rust 生态最佳实践。

## 目录

1. [发布前准备](#发布前准备)
2. [版本管理](#版本管理)
3. [发布步骤](#发布步骤)
4. [自动化发布](#自动化发布)
5. [发布渠道](#发布渠道)
6. [回滚流程](#回滚流程)
7. [发布检查清单](#发布检查清单)
8. [常见问题](#常见问题)

---

## 发布前准备

### 1. 安装必要工具

```bash
# 版本管理工具
cargo install cargo-release

# 本地安全审计与依赖检查工具（可选）
cargo install cargo-audit
cargo install cargo-deny

# 跨平台编译工具（可选）
cargo install cross

# 二进制大小优化分析（可选）
cargo install cargo-bloat
```

### 2. 仅在手动发布时配置 crates.io

发布工作流会自动发布两个包。日常准备发布 PR 无需在本地登录。手动恢复时要检查两个包的所有者。

```bash
# 登录 crates.io（需要 API token）
cargo login

# 验证登录状态
cargo owner --list codelens-core
cargo owner --list codelens
```

### 3. 配置 GitHub Secrets

在仓库 Settings → Secrets and variables → Actions 中添加：

| Secret 名称 | 用途 | 获取方式 |
|------------|------|---------|
| `CARGO_REGISTRY_TOKEN` | crates.io 发布 | https://crates.io/settings/tokens |
| `HOMEBREW_TAP_TOKEN` | Homebrew 更新 | GitHub PAT with repo scope |

---

## 版本管理

### 语义化版本

遵循 [SemVer 2.0.0](https://semver.org/)：

- **MAJOR** (x.0.0): 不兼容的 API 变更
- **MINOR** (0.x.0): 向后兼容的功能新增
- **PATCH** (0.0.x): 向后兼容的问题修复

### 预发布版本

```
0.1.0-alpha.1  # 内测版本
0.1.0-beta.1   # 公测版本
0.1.0-rc.1     # 候选发布版本
0.1.0          # 正式版本
```

### 多语言分支 Tag 命名

各语言实现使用独立的 tag 后缀。下表展示命名示例，实际分支以仓库为准。

| 分支 | Tag 格式 | 示例 |
|------|---------|------|
| `rust` | `v{version}-rust` | `v0.1.0-rust` |
| `python` | `v{version}-python` | `v1.0.0-python` |
| `go` | `v{version}-go` | `v0.1.0-go` |

### 版本同步

workspace 中所有 crate 共享版本号，在根 `Cargo.toml` 中定义：

```toml
[workspace.package]
version = "0.1.0"
```

---

## 发布步骤

从最新的 `origin/rust` 创建短期发布分支。以下示例使用 `0.4.4`，请替换为目标版本。
先确认工作区干净，检查 `CHANGELOG.md` 中的待发布内容。以下两种方式任选一种。

```bash
git fetch origin rust
git switch -c release/v0.4.4 origin/rust
```

### 使用 cargo-release（推荐）

先预演，核对版本号、依赖版本、变更日志和两个 `rev:` 示例，再执行第二条命令。
默认准备 patch 版本。需要 minor 或 major 时，替换两条命令中的 `patch`。
仓库的 `release.toml` 限制在 `release/*` 分支上准备版本，禁用本地发布、打标签和推送。
`crates/codelens/release.toml` 负责更新文档中的版本引用。

```bash
cargo release patch --no-tag --no-push --no-publish
cargo release patch --no-tag --no-push --no-publish --execute
```

构建版本提交后，直接进入下方的发布 PR 步骤。

### 手动发布流程（兜底）

#### 1. 确认起点

确认当前分支是上面创建的发布分支，且没有未提交的修改。

```bash
git status --short --branch
```

#### 2. 更新版本

以下文件**必须逐一手动更新**。走 cargo release 时版本号由命令本身 bump，其余替换
由 `crates/codelens/release.toml` 的 `pre-release-replacements` 自动完成；手动发版没有任何机制兜底
（v0.1.6 手动发版时这些替换规则完全没有生效，全靠人工记得修改才没出错）：

- [ ] 根 `Cargo.toml`：`[workspace.package]` 中的 `version`
- [ ] `crates/codelens/Cargo.toml` 中的 `codelens-core` 依赖版本
- [ ] `CHANGELOG.md`：将 `[Unreleased]` 改为 `[X.Y.Z] - YYYY-MM-DD`，并在
  `<!-- next-header -->` 标记下方补回一个空的 `## [Unreleased]` 段
  （cargo release 会自动做这两步，标记行请勿删除）
- [ ] `README.md`：pre-commit 示例中的 `rev: vX.Y.Z-rust`
- [ ] `.pre-commit-hooks.yaml`：注释示例中的 `rev: vX.Y.Z-rust`

```bash
# 编辑 Cargo.toml 中的版本号
vim Cargo.toml crates/codelens/Cargo.toml

# 更新 CHANGELOG.md
vim CHANGELOG.md

# 更新 README.md 与 .pre-commit-hooks.yaml 中的 rev:
vim README.md .pre-commit-hooks.yaml

# 更新 Cargo.lock
cargo check
```

#### 3. 提交版本变更

```bash
git add Cargo.toml crates/codelens/Cargo.toml Cargo.lock CHANGELOG.md README.md .pre-commit-hooks.yaml
git diff --cached
git commit -m "release: v0.4.4"
```

### 提交发布 PR 并等待 CI

自动和手动准备版本后，都要运行下面的检查。检查通过后只推送发布分支。

```bash
make check
git push -u origin release/v0.4.4
```

向 `rust` 提交标题为 `release: v0.4.4` 的 PR，确认预期检查全部通过，
用 Merge Commit 合并。记录合并提交的完整 SHA，等待 `rust` 分支上该提交的 CI 通过。
如果主分支又有新提交，仍使用发布 PR 的合并提交。

### 给已验证的合并提交打标签

将示例中的 `MERGE_SHA` 替换为刚才记录的完整 SHA。确认它已合入 `rust`，
并核对该提交的版本号。推送标签会触发正式发布，执行前请再次确认。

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

## 自动化发布

推送 `rust` 分支提交时运行普通 CI。普通 CI 通过后，推送 `vX.Y.Z-rust` 标签触发发布流程。

### CI 流程 (ci.yml)

1. **Check** - 编译检查
2. **Format** - 代码格式检查
3. **Clippy** - Lint 检查
4. **Test** - 跨平台测试 (Linux/macOS/Windows)，Linux 额外测试关闭 MCP 的情况
5. **MSRV** - 最低 Rust 版本兼容性
6. **Security** - 安全审计
7. **Docs** - 检查双语文档配对和本地链接，再构建 API 文档

PR 还会检查标题并生成供参考的代码健康度对比报告。

### Release 流程 (release.yml)

1. **Verify Release Source** - 确认标签指向的提交在 `rust` 分支历史中，校验标签与版本号，并运行格式、编译、Clippy、测试、
   文档、安全审计和 Rust 1.88 检查
2. **Create Release** - 创建 GitHub Draft Release
3. **Build** - 构建多平台二进制并上传到 Draft Release
   - `x86_64-unknown-linux-gnu`
   - `x86_64-unknown-linux-musl`
   - `aarch64-unknown-linux-gnu`
   - `x86_64-apple-darwin`
   - `aarch64-apple-darwin`
   - `x86_64-pc-windows-msvc`
4. **Publish crates** - 六个平台构建完成后，先发布 `codelens-core`，再发布 `codelens`
5. **Publish Release** - Build 和 crates.io 发布全部完成后，将 Draft Release 转正
6. **Homebrew** - 更新 Homebrew formula（依赖已转正的 Release：Draft 状态的资产
   无法通过公开链接下载，转正后才能下载资产并计算校验和）

> 兜底：若 publish-release job 失败，Release 会停留在 Draft 状态，Homebrew formula
> 也不会更新。此时在 GitHub Releases 页面手动将 Draft 发布（Publish release），
> 然后在 Actions 页面 re-run homebrew job；仍失败则参考[常见问题](#常见问题)手动
> 更新 formula。

---

## 发布渠道

### 1. GitHub Releases

自动生成，包含：
- 各平台预编译二进制
- 自动生成的 Release Notes
- 源码压缩包

### 2. crates.io

```bash
# 手动发布（如果自动发布失败）
cargo publish -p codelens-core
sleep 30  # 等待 crates.io 索引更新
cargo publish -p codelens
```

安装方式：
```bash
cargo install codelens
```

### 3. Homebrew (macOS/Linux)

需要维护 [homebrew-tap](https://github.com/DropFan/homebrew-tap) 仓库。

Formula 模板 (`codelens.rb`):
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

安装方式：
```bash
brew tap DropFan/tap
brew install codelens
```

### 4. 其他渠道（可选扩展）

- **Scoop** (Windows): 创建 scoop bucket
- **AUR** (Arch Linux): 创建 PKGBUILD
- **Nix**: 添加到 nixpkgs
- **Docker**: 发布 Docker 镜像

---

## 回滚流程

### 撤销 crates.io 发布

crates.io 不支持删除已发布版本，但可以 yank：

```bash
# Yank 有问题的版本（阻止新项目依赖）
cargo yank --version 0.1.0 codelens
cargo yank --version 0.1.0 codelens-core

# 取消 yank
cargo yank --undo --version 0.1.0 codelens
```

### 撤销 GitHub Release

以下是删除标签和 Release 的例外处理步骤。执行前先确认影响范围并取得维护者批准。不要复用已发布的版本号。

```bash
# 删除 tag
git tag -d v0.1.0-rust
git push origin :refs/tags/v0.1.0-rust

# 在 GitHub 网页上删除 Release
```

### 发布修复版本

先将修复通过 PR 合入 `rust`。再从已合并的版本按[发布步骤](#发布步骤)准备新的 patch 版本。

---

## 发布检查清单

发布前确认：

- [ ] 所有测试通过
- [ ] CHANGELOG.md 已更新
- [ ] 版本号已更新
- [ ] README.md 与 `.pre-commit-hooks.yaml` 中的 `rev:` 已指向新版本
      （cargo release 自动处理，手动发版必须检查）
- [ ] 文档已更新
- [ ] 无安全漏洞 (`cargo audit`)
- [ ] CI 全部通过

发布后确认：

- [ ] GitHub Release 已发布（Draft 由 publish-release job 自动转正）
- [ ] 各平台二进制可下载
- [ ] crates.io 发布成功
- [ ] `cargo install codelens` 可正常安装
- [ ] Homebrew formula 更新（如适用）

---

## 常见问题

### Q: crates.io 发布失败？

1. 检查 `CARGO_REGISTRY_TOKEN` 是否有效
2. 确认 crate 名称未被占用
3. 检查 Cargo.toml 元数据完整性

### Q: 跨平台构建失败？

1. 检查 `cross` 是否正确安装
2. 确认 Docker 正常运行（cross 依赖 Docker）
3. 查看具体错误日志

### Q: Homebrew 更新失败？

1. 检查 `HOMEBREW_TAP_TOKEN` 权限
2. 确认 tap 仓库存在
3. 手动更新 formula 并创建 PR
