# Clickey — Agent Entry Guide

Clickey 是基于 **Tauri v2 + Rust + Svelte 5 + TypeScript** 的跨平台“键盘驱动分层网格定位”桌面工具：热键唤出全屏透明遮罩 → 按键逐层裁剪区域 → 移动鼠标到区域中心并执行动作。

---

## 1. 文档规范（薄入口 + 白名单按需加载）

本仓库只维护以下常青文档，**禁止**新增 `ROADMAP.md`、`CHECKLIST.md`、看板、临时计划、验收报告或零散笔记：

- **面向人类**：`README.md`（单文件双语，中文在上、英文在下，顶部居中锚点切换；改动对外行为或安装/发布说明时同步更新中英两部分）
- **智能体总入口**：本文件 `AGENTS.md`（**保持 ≤ 180 行 / ≤ 8 KB**，确保自动注入永不截断）
- **白名单技术参考（按需读取）**：
  - `docs/architecture.md` — 分层边界、术语、坐标系、配置模型与 IPC 契约
  - `docs/platforms.md` — macOS / Windows / Linux (Fedora 45 GNOME 51 Wayland) 平台机制、权限与签名约束
  - `docs/release-and-ci.md` — 版本号同步、CI 流水线、Updater 签名密钥与 `latest.json`
  - `docs/troubleshooting.md` — 已验证根因的疑难复盘与已证伪方案（**禁止包含个人或本机标识信息**）
- **历史归档（只读）**：`demo/clickey.md` 与 `demo/*.ahk`（冻结于 v3.1，不作为当前基准）

维护原则：**代码与 `src/lib/shared/default-config.json` 是唯一事实源**。文档只记架构边界、平台约束、变更耦合与踩坑根因；不在文档内复制整份配置 JSON、不维护手工 Kanban（历史进度由 `git log` 与 GitHub Releases 承接）。

---

## 2. 架构硬边界（不可打破）

1. **Core 纯函数化**：`src/lib/core/` 保持平台无关、无副作用，只在屏幕像素坐标中做 `Region` 裁剪与状态推进。
2. **Overlay 只渲染不抢焦点**：`src/routes/overlay/+page.svelte` 必须 click-through、不抢焦点、不直接监听键盘，仅消费 Native 投递的 `native:key` / `overlay:*` 事件。
3. **Native 最小化**：Rust 层只负责全局热键、屏幕/DPI、鼠标动作、托盘、权限与平台桥接，**不实现网格裁剪/层状态机逻辑**。
4. **Settings 不持运行时状态机**：Settings 是独立可聚焦窗口，只编辑配置并调用 `apply_config`；本地 Playground 复用 Core 纯逻辑，不触发系统鼠标/热键。
5. **配置驱动**：所有鼠标轨迹/随机/步进与动作顺序均来自 `AppConfig`，禁止在 Rust 硬编码行为参数。

---

## 3. 按需阅读路由（动手前先读对应文档）

| 任务类型                                                      | 必读文档                  |
| ------------------------------------------------------------- | ------------------------- |
| 修改 Core 状态机、Overlay 渲染、Settings 表单、配置项或 IPC   | `docs/architecture.md`    |
| 修改 Rust 原生能力、热键、鼠标、托盘、窗口或 GNOME Shell 扩展 | `docs/platforms.md`       |
| 排查 macOS 死锁、登录自启变慢、缩放屏坐标偏移等疑难问题       | `docs/troubleshooting.md` |
| 提升版本、改动 CI / 打包脚本 / Updater 签名与更新流程         | `docs/release-and-ci.md`  |

---

## 4. 代码地图

```text
src/
├── lib/core/                  # Core Engine 纯逻辑状态机、类型定义与 Vitest 单测
├── lib/ipc/types.ts           # 前后端 IPC payload 类型契约
├── lib/shared/                # default-config.json（配置基线）与平台判定
├── lib/i18n/                  # zh-CN / en-US 词条与系统语言解析
├── lib/features/settings/     # Settings 分区组件（sections/）、基础控件（ui/）与 Playground
└── routes/
    ├── +page.svelte           # Settings 主容器（状态管理、自动应用、导入导出、backend:error）
    └── overlay/+page.svelte   # Overlay Canvas 渲染与运行时事件绑定（含 Linux 帧提交）
src-tauri/
├── Cargo.toml                 # 注意 linux 与 not(linux) 分离依赖及 reqwest system-proxy 特性统一
├── tauri.conf.json            # 窗口定义、updater 端点/公钥、macOS 默认 ad-hoc 配置
├── Info.plist                 # macOS LSUIElement=true（agent 模式）
├── capabilities/              # default.json（全窗口）与 settings.json（updater + restart）
└── src/
    ├── config.rs              # AppConfig 结构体、默认值反序列化、macOS 默认触发键覆写
    ├── pointer.rs             # 鼠标后端抽象（Linux Wayland D-Bus vs 非 Linux Enigo）
    ├── gnome_shell.rs         # Linux GNOME Shell D-Bus 通信与扩展生命周期监听
    ├── linux_shortcut.rs      # Linux 快捷键字符串解析
    └── lib.rs                 # 主入口：配置持久化/校验、托盘、14 个 Tauri 命令、Overlay 生命周期、
                               #         热键主线程投递、平滑移动（Instant pacing）、多屏与拖动执行
linux/gnome-shell/clickey@xhugoliu/  # GNOME 51 Wayland 扩展（extension/overlay/panel/pointer）
site/                          # GitHub Pages 在线体验（复用 $lib/core）与 README 动画合成场景
scripts/                       # tauri-build.mjs、render-demo.mjs、install-gnome.sh、package-linux.sh
.github/                       # workflows/{ci,release,pages}.yml 与 scripts/release.py
```

---

## 5. 常用验证命令

提交前按改动范围运行对应检查（与 `.github/workflows/ci.yml` 对齐）：

- 前端必跑：`npm run check`、`npm run lint`、`npm test`
- Rust 改动必跑：`npm run format:rust:check`、`cargo test --manifest-path src-tauri/Cargo.toml`
- 格式检查/修复：`npm run format:check` / `npm run format`
- 本地开发与打包：`npm run tauri:dev`、`npm run tauri:build`、`npm run build`、`npm run pages:build`、`npm run demo:render`

---

## 6. 高频变更耦合清单

- **新增或修改配置字段**：同步检查 `src/lib/shared/default-config.json`、`src/lib/core/types.ts`、`src-tauri/src/config.rs`、`src-tauri/src/lib.rs`（校验与运行时消费）、`src/routes/+page.svelte` + `src/lib/features/settings/`、`src/lib/i18n/locales/{zh-CN,en-US}.ts` 及相关单测。
- **新增或修改 Tauri 命令/事件**：同步更新 `src-tauri/src/lib.rs`（`generate_handler!` 与命令实现）、`src/lib/ipc/types.ts`、对应前端调用方，以及 `docs/architecture.md` 速查表；涉及新插件权限时更新 `src-tauri/capabilities/`。
- **修改 Rust 平台代码**：核对 `#[cfg(target_os = "linux")]` / `#[cfg(not(target_os = "linux"))]` / `macos` 分支的 `use` 导入，避免跨平台 CI 编译失败；热键注册/注销一律经 `run_on_main_thread` 投递。
- **自动递增版本号（无需提醒）**：实质代码改动后，以最新 Tag（`vX.Y.Z`）为基准按 SemVer 递增三段式版本（禁预发布后缀）：修复/优化升 `PATCH`，兼容新功能/配置升 `MINOR`（`PATCH` 归零），破坏性变更先确认再升 `MAJOR`；纯文档/注释/格式/测试不升版本。若当前版本已高于最新 Tag 则不重复累加，仅级别升级时基于最新 Tag 重算。须同步 5 文件（`package.json`、`package-lock.json` 含 `packages[""]`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json`）并跑 `release.py check-version`。**禁自动 `git tag`**，变更须汇报 `v旧 -> v新` 与原因（见 `docs/release-and-ci.md`）。

---

## 7. 交付自检

1. **一致性**：代码、默认配置、`README.md`（中英双语）与 `docs/` 描述无矛盾。
2. **验证通过**：改动对应的前端/Rust 检查与测试已实际跑通。
3. **边界清晰**：未破坏 Core / Overlay / Settings / Native 职责边界，无多余重构。
4. **文档克制**：未新增白名单外的过程文档，未将临时调试文件或本机隐私信息带入仓库。
5. **版本一致**：实质改动已按第 6 节同步版本号并汇报（未擅自打 Tag）。
