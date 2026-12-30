# Release, CI & In-App Updater

发布编排脚本位于 [`.github/scripts/release.py`](../.github/scripts/release.py)，工作流定义在 `.github/workflows/{ci,release,pages}.yml`。以下仅记录工作流本身看不出的版本规范、产物约束与签名陷阱。

## 1. 版本号同步与自动递增规则

以下 5 个文件必须保持完全一致的稳定三段式版本（`major.minor.patch`，不支持预发布后缀）：

1. `package.json`（`version`）
2. `package-lock.json`（顶层 `version` 与 `packages[""].version`）
3. `src-tauri/Cargo.toml`（`package.version`）
4. `src-tauri/Cargo.lock`（本地 `clickey` package 的 `version`）
5. `src-tauri/tauri.conf.json`（`version`）

完成桌面端实质性代码改动后，以 `git describe --tags --abbrev=0` 得到的最新 `vX.Y.Z` 为基准自动同步上述 5 文件：

- **PATCH（`x.y.Z` +1）**：Bug 修复、性能优化、样式/文案微调、不影响外部行为的重构、依赖安全修复。
- **MINOR（`x.Y.0` +1，`Z` 归零）**：向下兼容的新功能、新配置项/命令/平台能力。
- **MAJOR（`X.0.0` +1，`Y`/`Z` 归零）**：不向下兼容的配置、IPC 或行为变更（需先说明并获用户确认）。
- **不升级版本**：仅改文档（`README.md`、`AGENTS.md`、`docs/`）、注释、格式化、纯测试、本地开发配置或独立站点（`site/`）。
- **按最新 Tag 去重**：同周期内当前版本已高于最新 Tag 时不重复累加；若后续改动提升了变更级别，则基于最新 Tag 重算（如已升至 `1.1.1` 又加新功能，重算为 `1.2.0`）。
- **校验与边界**：修改后运行 `python3 .github/scripts/release.py check-version` 校验；**禁止自动 `git tag` 或推送标签**；交付回复中汇报 `v旧 -> v新` 与原因。

## 2. CI / Release / Pages 关键约束

- **触发方式**：`ci.yml` 仅在 PR 与 `main` 推送时做校验，不发版；`release.yml` 由匹配 5 文件版本号的 `vX.Y.Z` 标签触发正式发布，或通过 `workflow_dispatch` 演练打包（默认 `publish_release: false`）。
- **失败重试**：发布中途失败可直接 Re-run failed jobs，`release.py publish` 会复用同 commit 的 bot draft 并以 `--clobber` 覆盖上传，全部资产经 GitHub 返回的 SHA-256 逐一校验通过后才转为正式 Release。
- **macOS 更新包约束**：`release.yml` 构建 macOS 时必须包含 `--bundles dmg,app`——缺少 `app` 不会产出 `.app.tar.gz` 更新包。
- **Updater 产物按需开启**：`tauri.conf.json` 默认关闭 `createUpdaterArtifacts`（避免本地构建强制要求私钥），CI 仅在检测到签名密钥时通过 `--config` 临时开启；未配置私钥时自动降级为仅发布三份基础安装包。
- **可选 Homebrew Cask**：配置了变量 `HOMEBREW_TAP_REPO` 与 Secret `HOMEBREW_TAP_TOKEN` 时自动更新 Tap 仓库，未配置则跳过。
- **GitHub Pages（`pages.yml`）**：与桌面端构建及发版完全解耦，仅在 `site/` 及核心依赖变更或手动触发时构建 `dist-pages/` 并通过 `actions/deploy-pages` 发布（仓库 Settings → Pages 需启用 GitHub Actions 来源）。

## 3. 应用内更新与签名密钥

- **端点与平台策略**：固定使用 `https://github.com/xhugoliu/clickey/releases/latest/download/latest.json`，**仅写入 `darwin-aarch64` 与 `windows-x86_64`**；Linux 走 Rust `check_release_update` 做三段式比较后打开发布页；macOS / Windows 检查失败自动重试一次，纯浏览器/SSR 环境不触发原生更新 API。
- **系统代理**：`tauri-plugin-updater` 2.10 未直接暴露代理开关，项目通过在 `src-tauri/Cargo.toml` 为同名 `reqwest` 依赖启用 `system-proxy` 特性统一，让 macOS / Windows 遵循系统代理。
- **签名密钥陷阱**：
  - 生成命令：`tauri signer generate -w ~/.tauri/clickey.key -p "<密码>" --ci`。
  - **必须设置非空密码**（`--ci` 不传密码会生成空密码导致 Tauri CLI 报 `Wrong password`），且**建议使用纯十六进制**（如 `openssl rand -hex 32`），避免 Windows shell 转义特殊字符导致签名失败。
  - 公钥提交在 `src-tauri/tauri.conf.json`（`plugins.updater.pubkey`），私钥与密码存放在 GitHub Secrets（`TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`），务必离线备份以防无法为已安装用户签发更新。
