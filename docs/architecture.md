# Architecture & Runtime Contract

记录 Clickey 的分层约定、坐标系流转与非显而易见的配置/权限边界。具体字段定义、裁剪公式与 IPC 清单以 [`src/lib/core/`](../src/lib/core/)、[`src/lib/shared/default-config.json`](../src/lib/shared/default-config.json)、[`src/lib/ipc/types.ts`](../src/lib/ipc/types.ts) 和 [`src-tauri/src/lib.rs`](../src-tauri/src/lib.rs) 为唯一事实源。

## 1. 分层边界

1. **Core Engine（`src/lib/core/`）**：纯函数状态机，平台无关、无副作用，只在屏幕物理像素坐标中计算 `Region` 与点击点。
2. **Overlay Renderer（`src/routes/overlay/+page.svelte`）**：click-through、不抢焦点、不直接读键盘，仅消费 Native 投递的事件并绘制 Canvas；Linux GNOME Wayland 下将 Canvas 帧经 `present_overlay_frame` 提交给 Shell 扩展渲染。
3. **Settings UI（`src/routes/+page.svelte`、`src/lib/features/settings/`）**：独立可聚焦窗口，按需创建、关窗销毁（不常驻后台）；校验通过后自动调用 `apply_config`；局部拖拽排序使用 `svelte-dnd-action`；Playground 与 `site/` 在线体验直接复用 Core 纯逻辑，不调用系统鼠标或热键。
4. **Native Layer（`src-tauri/src/`）**：只负责全局热键、显示器/光标/DPI、鼠标动作、托盘、登录自启、权限与平台桥接，不在 Rust 中实现网格裁剪或层状态机。

## 2. 坐标系与状态机边界

- **坐标系解耦**：Core 与 Overlay 全程使用 Tauri monitor 物理像素坐标；渲染层按窗口视口与 DPI 缩放；Native 层在移动/点击前按命中的目标显示器 `scale_factor` 换算为对应平台鼠标后端所需坐标。
- **Native 直管项**：多屏切换（`nextMonitor`）由 Native 直接切换目标显示器并重新激活 Overlay，不进入 Core Engine；激活键在 Overlay 活跃或启动中再次按下时取消会话。
- **历史与拖动回退**：仅成功裁剪写入 `history`（`history` 为空按 `Backspace` 结束会话）；`drag` 阶段 2 在 `history` 为空时按 `Backspace` 经 `drag_session_back` 退回起点选择。
- **微调与组合层约束**：区域微调对所有层与阶段生效且不做 `baseRegion` 边界夹紧；`combo` 固定为轴向两段式（`stage0 = 1xN`、`stage1 = Nx1`）；键位列表仅按空白分隔，`,` 是合法键位字符。

## 3. 配置持久化与权限边界

- **差量持久化**：`settings.override.json` 仅写入与默认配置不同的字段，导入/导出沿用同一结构。
- **平台默认覆写**：`src-tauri/src/config.rs` 在 macOS 上将默认激活键覆写为 `Cmd+;`（其他平台为 `Ctrl+;`）。
- **启动与外观隔离**：登录自启（`tauri-plugin-autostart`）始终静默常驻托盘，不受 `app.settingsWindow.openOnLaunch` 影响；`app.settingsWindow.theme` 仅作用于 Settings，不得影响 Overlay。
- **平滑移动开关**：`mouse.smoothMove = false` 时，平滑移动相关参数整体跳过执行与校验。
- **Capabilities 隔离（`src-tauri/capabilities/`）**：`default.json`（全窗口）仅授予 `core:default`、`opener:default`；`settings.json`（仅 `settings`）额外授予 `updater:default`、`process:allow-restart`。
