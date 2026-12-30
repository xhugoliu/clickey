# Clickey — Agent Guide

Clickey 是基于 **Tauri v2 + Rust + Svelte 5 + TypeScript** 的跨平台键盘驱动分层网格鼠标工具。代码与 `src/lib/shared/default-config.json` 是唯一事实源；改动对外行为时同步更新双语 `README.md`，不新增临时过程文档。

## 架构硬边界

1. **Core 纯函数化**：`src/lib/core/` 保持平台无关、无副作用，只在屏幕像素坐标中计算 `Region` 裁剪与状态推进。
2. **Overlay 只渲染不抢焦点**：`src/routes/overlay/+page.svelte` 必须 click-through、不抢焦点、不直接监听键盘，仅消费 Native 投递的事件。
3. **Native 最小化**：Rust 层只做热键、屏幕/DPI、鼠标动作、托盘、权限与平台桥接，**不实现网格裁剪/层状态机**。
4. **Settings 不持运行时状态机**：Settings 独立可聚焦、关窗销毁，只编辑配置并调用 `apply_config`；本地 Playground 复用 Core 纯逻辑。
5. **配置驱动**：所有鼠标轨迹、随机、步进与动作顺序均来自 `AppConfig`，禁止在 Rust 硬编码。

## 目录与参考文档

- `src/` — Svelte 5 前端：`lib/core/`（纯逻辑状态机与单测）、`lib/shared/`（默认配置基线）、`lib/features/settings/`、`routes/`（Settings 与 Overlay）
- `src-tauri/` — Rust 原生能力、Tauri 窗口/托盘/IPC 与 `capabilities/`
- `linux/gnome-shell/clickey@xhugoliu/` — Fedora 45 / GNOME 51 Wayland Shell 扩展
- `site/` — GitHub Pages 在线体验（复用 `$lib/core`）与 README 动画合成场景
- `scripts/` & `.github/` — 构建/打包/渲染脚本与 CI/Release/Pages 工作流

专题文档：

- `docs/architecture.md` — 分层约定、坐标系流转与配置/权限边界
- `docs/platforms.md` — macOS / Windows / Linux 平台机制与权限约束
- `docs/release-and-ci.md` — 版本号同步规则、CI/Release 约束与更新签名密钥
- `docs/troubleshooting.md` — 已验证根因的疑难复盘与已证伪方案（改原生逻辑前先查，避免踩回旧坑）

## 常用检查命令

- 前端：`npm run check`、`npm run lint`、`npm test`、`npm run pages:build`
- Rust：`npm run format:rust:check`、`cargo test --manifest-path src-tauri/Cargo.toml`
- 格式：`npm run format:check` / `npm run format`
- 开发与构建：`npm run tauri:dev`、`npm run tauri:build`、`npm run build`、`npm run demo:render`

## 关键约束

- **Rust 跨平台与热键线程**：`src-tauri/Cargo.toml` 拆分 `linux` 与 `not(linux)` 依赖，改动须核对两端 `#[cfg]` 导入；全局热键注册/注销一律经 `run_on_main_thread` 投递。
- **自动递增版本号**：桌面端实质代码改动后，以最新 Tag（`vX.Y.Z`）为基准同步 5 文件（`package.json`、`package-lock.json` 含 `packages[""]`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json`）——修复升 `PATCH`，兼容新功能升 `MINOR`，破坏性变更先确认再升 `MAJOR`；纯文档/格式/测试/站点不升；同周期不重复累加。改后跑 `release.py check-version`，**禁自动 `git tag`**，交付时汇报 `v旧 -> v新` 与原因（细则见 `docs/release-and-ci.md`）。
