---
name: floatkey-release
description: 为 FloatKey 准备或发布 Windows x64 版本，整理 CHANGELOG、同步 Rust 工程版本、构建验证单文件 EXE、创建或核验 GitHub Release。适用于更新发布日志、打包、发版或恢复中断的发布。普通功能开发和单纯 Git 提交不触发发版。
---

# FloatKey 项目发布

在仓库根目录操作。按用户要求选择范围，沿用本次任务已明确的授权。

- **只更新日志** 时只整理 `CHANGELOG.md` 的未发布内容。**预演或本地打包** 时不推送、不创建远端草稿或标签。
- **发布到 GitHub** 时完成工程更新、验证、提交、推送和正式发布。若只要求草稿，保留草稿状态。**核验已有版本** 时先只读检查。

## 确定版本和变更范围

1. 检查 `git status -sb`、暂存区、工作区、未跟踪文件、`git remote -v`、远端标签和最新稳定 Release。目标为 `linxkon/FloatKey` 的 `main`。以最近已发布的稳定标签为基线，对照提交、实际代码、布局与测试，识别本次交付的改动。
2. 优先采用用户指定版本，其次沿用工程中尚未发布的目标版本。都没有时按兼容性选择补丁、次版本或主版本并说明依据。工程用 `X.Y.Z`，Git 标签用 `vX.Y.Z`。发现同名标签或 Release 时先核对提交和附件，按下方恢复流程处理。
3. 保留其他开发中的修改和原有暂存状态。需要隔离时，用独立工作树检出目标基线，只带入本次变更及依赖的测试、文档和资源。不要直接打包夹有其他修改的工作区。

## 同步工程与更新日志

- 按需更新 `Cargo.toml` 的 `[package].version`，运行 `cargo check --offline` 同步 `Cargo.lock`，如缺少依赖则使用 `cargo check`。检查锁文件差异，避免顺带升级依赖。设置窗口通过 `CARGO_PKG_VERSION` 读取版本。
- 日常将面向用户的变化写入根目录 `CHANGELOG.md` 的 `## 未发布`。按需用三级标题区分新增、改进、修复和升级注意事项，正文用 `- ` 列表。说明用户能做什么、如何启用、旧配置是否受影响。避免复制提交记录或将未验证结果写成已通过。
- 正式打包前，把本次条目移到唯一的 `## vX.Y.Z - YYYY-MM-DD` 章节，发布日期按项目本地日期填写，倒序排列。保留顶部未发布章节和未纳入本版的内容。版本章节会直接进入 Release，链接用公开绝对地址。
- **常规发版保持 README 不变**。主页使用稳定的 `releases/latest/download/FloatKey.exe`。仅在产品定位、系统要求、下载方式、核心操作或截图有实质变化时修改相关段落。详细操作放 `docs/guide.md`，构建与测试说明放 `docs/development.md`。

## 本地打包和验证

在 Windows x64 MSVC 环境用 PowerShell 7.3+ 运行 [package.ps1](scripts/package.ps1)。按任务选择其中一种模式。

```powershell
# 预演使用当前工程版本和未发布条目
pwsh -NoProfile -File .agents/skills/floatkey-release/scripts/package.ps1 -Preview

# 正式打包前将 $version 设为本次目标版本，不带 v
pwsh -NoProfile -File .agents/skills/floatkey-release/scripts/package.ps1 -Version $version
```

脚本检查版本与对应日志，执行格式、Clippy、单元测试、锁定依赖的发布构建和 EXE 架构检查。预演写入 `target/publish/preview-X.Y.Z/`，正式包写入 `target/publish/vX.Y.Z/`。只使用本次成功输出的 `FloatKey.exe`、`FloatKey.exe.sha256` 和正文 `release.md`。不要拿正在运行的 `dist` 旧文件代替。任一步失败，修复后重新验证。

按 [开发与测试](../../../docs/development.md) 补充回归。桌面可用时执行 `cargo test --release --locked --test desktop -- --ignored desktop_window`。涉及编辑器时将 `FK_BINARY` 指向打包 EXE 后运行 `node tests/editor.cjs`。真实输入测试会向临时控件发键，仅在可独占的交互桌面运行。明确说明跳过项和实机限制。

## 发布与恢复

1. 核对 `git diff --cached --check` 和文件清单。只提交本次工程、测试、日志及必要文档，记录完整提交 SHA。确认构建源与该提交一致，存在并行修改时从目标提交的干净工作树重新打包。按授权推送到 `origin/main`，核对远端 SHA。
2. 用可用的 GitHub 发布工具、`gh` 或 GitHub REST API。没有 `gh` 时可通过现有 Git 凭据助手在内存中认证，不输出令牌、不写入文件。先查询目标标签及草稿，再以完整 SHA 为 `target_commitish` 创建 `vX.Y.Z` 草稿。标题用 `FloatKey vX.Y.Z · 本版重点`，正文取正式包的 `release.md`。
3. 上传 `FloatKey.exe` 和 `FloatKey.exe.sha256`，检查文件名、大小、上传状态和摘要。正文不作为附件。核验后按用户要求发布，新的稳定版设为 Latest。旧版本补发或预发布应保留当前稳定下载入口。
4. 超时或中断后重新查询远端状态。相同提交的草稿只补缺失附件。若同名标签指向其他提交、同名附件内容不同或已经正式发布，先报告差异或核验已有结果。未经明确授权不移动标签、不覆盖已发布附件、不重复发版。
5. 确认远端标签解析到目标提交。从公开的版本下载链接取回两个附件，核对 EXE 的 SHA-256 与本地和校验文件一致。新稳定版还要验证 README 的 latest 直链。向用户给出版本、提交、Release 页、EXE 直链、验证结果及未完成项。
