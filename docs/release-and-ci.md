# Release, CI & In-App Updater

本文档记录版本同步规则、GitHub Actions 流水线、签名密钥管理与自动更新机制。修改版本、CI、打包脚本或更新逻辑前先阅读本文档。

---

## 1. 版本号同步与触发发布的条件

发布校验脚本位于 [`.github/scripts/release.py`](../.github/scripts/release.py)。任何提升版本号的提交，**以下 5 个文件必须保持完全一致的稳定三段式版本（`major.minor.patch`，不支持预发布后缀）**：

1. `package.json`（`version`）
2. `package-lock.json`（顶层 `version` 与 `packages[""].version`）
3. `src-tauri/Cargo.toml`（`package.version`）
4. `src-tauri/Cargo.lock`（本地 `clickey` package 的 `version`）
5. `src-tauri/tauri.conf.json`（`version`）

发布判定规则（`release.py plan`）：

- PR 与 `main` 推送（`.github/workflows/ci.yml`）：仅运行 `check` 任务（5 文件版本一致性 + Homebrew Cask 模板校验 + 前端检查 + `cargo fmt --check`），**不会自动发版**。
- 推送语义化标签 `vX.Y.Z`（`.github/workflows/release.yml`）：校验标签必须与 5 个版本文件完全一致，一致后触发三平台构建并发布正式 GitHub Release（`git tag vX.Y.Z && git push origin vX.Y.Z`）。
- 手动 `workflow_dispatch`（`Release` 工作流）：默认仅演练三平台构建打包（`publish_release: false`），勾选 `publish_release: true` 时也可发布。
- 若发布中途失败，可在 GitHub Actions 中直接重跑原工作流（`release.py publish` 会复用同 commit 的 bot draft 并以 `--clobber` 覆盖上传）。

---

## 2. CI / Release 流水线（`.github/workflows/ci.yml` & `release.yml`）

1. **`check`（`ci.yml` 与 `release.yml` 首阶段，`ubuntu-24.04`，Node 22）**
   - `ci.yml` 运行 `python3 .github/scripts/release.py check-version`；`release.yml` 检测 `TAURI_SIGNING_PRIVATE_KEY` Secret 并运行 `python3 .github/scripts/release.py plan` 强校验标签与版本同步。
   - 校验 `render-cask` 生成的 Ruby 语法，并依次执行：`npm run check`、`npm run lint`、`npm test`、`npm run format:rust:check`。
2. **`build`（`release.yml`，macOS Apple Silicon `macos-15` + Windows `windows-2025`）**
   - 运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml`。
   - 构建安装包：
     - macOS 必须同时构建 `--bundles dmg,app`（缺 `app` 不会产出 `.app.tar.gz` 更新包）。
     - Windows 构建 `--bundles msi`。
   - 仅当检测到签名密钥时，通过 `--config '{"bundle":{"createUpdaterArtifacts":true}}'` 临时开启更新产物与 `.sig` 生成（`tauri.conf.json` 默认保持关闭，以免本地开发强制要求私钥）。
3. **`build_linux`（`release.yml`，`quay.io/fedora/fedora:45` 容器）**
   - 安装 Fedora 45 构建依赖后运行 `cargo test --release --locked`。
   - 执行 `npm run tauri:build -- --no-bundle -- --locked` 与 `bash scripts/package-linux.sh "$VERSION"`，产出 `Clickey_<版本>_linux_x64.tar.gz`。
4. **`publish`（`release.yml`）**
   - 校验全部资产存在且非空；若启用 updater，按 `.sig` 生成 `latest.json`。
   - 上传全部资产到 draft release，**逐一比对 GitHub 返回的 SHA-256 摘要**，全部通过后再将 Release 设为正式发布并标记 `--latest`，并输出 `published`、`version` 与 macOS DMG 的 `dmg_sha256`。
5. **`homebrew_cask`（`release.yml`，可选，仅在正式发布后执行）**
   - 当仓库变量 `HOMEBREW_TAP_REPO`（如 `xhugoliu/homebrew-tap`）与 Secret `HOMEBREW_TAP_TOKEN` 均已配置时，通过 `python3 .github/scripts/release.py render-cask` 渲染并推送 `Casks/clickey.rb` 到 Tap 仓库；未配置时优雅跳过，不阻断发布。

---

## 3. 应用内更新（Updater）规范

- **端点**：固定为 `https://github.com/xhugoliu/clickey/releases/latest/download/latest.json`（配置于 [`src-tauri/tauri.conf.json`](../src-tauri/tauri.conf.json)）。
- **平台策略**：
  - `latest.json` **只写入 `darwin-aarch64` 与 `windows-x86_64`**，不写入 Linux 条目。
  - macOS / Windows 通过 `tauri-plugin-updater` 下载校验并重启安装；Settings 检查更新失败时自动重试一次；SSR/纯浏览器环境下不触发原生更新 API。
  - Linux 通过 Rust 命令 `check_release_update` 读取 `latest.json` 中的 `version` 做三段式比较（不处理预发布标识），仅提示并打开 Release 页面。
- **系统代理**：`src-tauri/Cargo.toml` 为同名 `reqwest` 依赖启用 `system-proxy` 特性，让 `tauri-plugin-updater` 2.10 遵循系统代理。

---

## 4. 更新签名密钥约束

- 生成命令：`tauri signer generate -w ~/.tauri/clickey.key -p "<密码>" --ci`。
- **必须设置非空密码**：`--ci` 不传密码会生成空密码密钥，当前 Tauri CLI 签名时会报 `Wrong password`。
- **密码建议使用纯十六进制**（如 `openssl rand -hex 32`），避免 Windows runner shell 对特殊字符转义导致签名失败。
- 公钥提交在 [`src-tauri/tauri.conf.json`](../src-tauri/tauri.conf.json) 的 `plugins.updater.pubkey`；私钥与密码存放在 GitHub Secrets：`TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。
- 未配置私钥时 CI 不会失败，自动降级为只发布三份基础安装包（DMG / MSI / Linux tar.gz）。
- **离线备份**：私钥或密码丢失后，已安装用户无法再验证自动更新，必须安全离线备份。
