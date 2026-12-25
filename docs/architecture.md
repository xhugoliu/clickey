# Architecture & Runtime Contract

本文档记录 Clickey 的分层边界、统一术语、坐标体系、Core Engine 规则、配置模型与前后端 IPC 契约。修改 Core、Overlay、Settings、配置结构或 Tauri 命令前先阅读本文档。

---

## 1. 分层与边界（不可打破）

1. **Core Engine（TypeScript，`src/lib/core/`）**
   - 纯函数状态机：根据配置、当前 `RuntimeState` 与归一化按键输出下一状态、下一 `Region` 和可选 `clickPoint`。
   - 无副作用、不读取 OS、可序列化、可单测（目标 100% 覆盖）。
2. **Overlay Renderer（Svelte，`src/routes/overlay/+page.svelte`）**
   - 只按运行时状态在 Canvas 上绘制网格、标签、对角线、动作提示与拖动连线预览。
   - **不抢焦点、不直接读键盘、不自行持有业务快捷键状态机**；所有按键由 Native 层投递 `native:key` 驱动。
   - Linux GNOME Wayland 下，Canvas 渲染结果通过 `present_overlay_frame` 提交给 Shell 扩展显示。
3. **Settings UI（Svelte，`src/routes/+page.svelte` 与 `src/lib/features/settings/`）**
   - 普通可聚焦 WebView 窗口，按需创建并在关闭时销毁（不常驻后台），负责配置编辑、override JSON 导入/导出、热键录制、更新检查与本地 Playground。
   - 不持有 Overlay 运行时状态机；改动在校验通过后自动调用 `apply_config` 生效并持久化。
   - Playground 复用 Core Engine 与“最近一次成功应用的配置”，不调用任何 Native 鼠标或全局热键能力。
   - 局部拖拽排序（鼠标动作循环）使用 `svelte-dnd-action`，不手写原生 HTML5 drag。
4. **Native Layer（Rust，`src-tauri/src/`）**
   - 只做系统能力：全局热键注册/转发、显示器/光标/DPI 读取、鼠标移动/点击/拖动、系统托盘与登录自启、macOS 权限与安全输入检测、Linux GNOME D-Bus 桥接。
   - **不在 Rust 中实现网格裁剪或层状态机业务逻辑**。
5. **Desktop Shell（Tauri v2）**
   - 管理 `settings` 与 `overlay` 两套完全不同的窗口策略（Overlay 必须 click-through 且不抢焦点；Settings 可聚焦可交互）。
   - 负责托盘/顶栏菜单同步、配置持久化与 IPC 通信。

---

## 2. 统一术语

| 术语        | 含义                                                                                                                              |
| ----------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `Region`    | 当前可选区域，屏幕像素坐标 `{ x, y, width, height }`                                                                              |
| `Grid`      | 将 `Region` 切分为 `rows x cols` 网格                                                                                             |
| `AppConfig` | 单一运行时配置对象（唯一事实源：`src/lib/shared/default-config.json` + `src/lib/core/types.ts` + `src-tauri/src/config.rs`）      |
| `Layer`     | 一层定位交互，对应 `config.layers[]` 中的一项                                                                                     |
| `Step`      | 单次按键裁剪                                                                                                                      |
| `Mode`      | `single`（单步 `rows x cols` 网格）或 `combo`（两段轴向裁剪）                                                                     |
| `Stage`     | 仅 `combo` 使用：内部 `stage0` / `stage1`，Settings 显示为“阶段 1（列）/ 阶段 2（行）”，几何固定为 `stage0 = 1xN`、`stage1 = Nx1` |

---

## 3. 坐标系与核心交互

- **初始 Region**：取鼠标当前所在显示器的像素区域（由 Native 判定），多屏按 `hotkeys.controls.nextMonitor`（默认 `Tab`）轮换；`nextMonitor` 由 Native 直接切换显示器并重新激活 Overlay，不进入 Core Engine 状态机。
- **计算与渲染解耦**：Core Engine 全程在屏幕像素坐标中计算 `Region` 裁剪与中心点击点；渲染层负责 DPI 与窗口视口换算；Native 层在点击前按目标显示器 `scale_factor` 换算为对应鼠标后端（Enigo / CGEvent / Wayland 逻辑坐标）所需坐标系。
- **单步裁剪**：`keyIndex` 为 1-based，`row = ceil(keyIndex / cols)`，`col = ((keyIndex - 1) % cols) + 1`，点击点为 `round(x + width / 2)`、`round(y + height / 2)`。
- **核心控制键行为**：
  - 激活键（`hotkeys.activation.trigger`）：macOS 默认 `Cmd+;`，其他平台默认 `Ctrl+;`。初始动作为 `mouse.actionCycle` 中第一个未被 `mouse.disabledActions` 禁用的动作。Overlay 已激活或正在启动时再次按下会取消会话、不执行动作。
  - 切换动作（默认 `Enter`）：按 `mouse.actionCycle` 顺序在未禁用动作间循环。
  - 取消（`Esc`）：直接退出，不点击。
  - 回退（`Backspace`）：仅成功裁剪写入 `history`；`history` 为空时结束会话；`drag` 阶段 2 尚未裁剪时按 `Backspace` 会通过 `drag_session_back` 退回起点选择。
  - 直达（`Space`）：直接对当前 `Region` 中心点执行动作。
  - 区域微调（默认 Arrow 四键）：步长取 `nudge.stepPx`（非法值回退 `5`），对所有层和阶段生效，不做 `baseRegion` 边界夹紧。
- **两段式拖动（`drag`）**：第一次选点确定起点并继续会话，第二次选点确定终点并执行左键拖动；阶段 2 保留 `Esc`、`Tab` 与微调。

---

## 4. 配置模型与持久化约束

默认配置以 [`src/lib/shared/default-config.json`](../src/lib/shared/default-config.json) 为唯一事实来源，不再在文档中复制整份 JSON。关键约束如下：

- **Override JSON 持久化**：仅把与默认配置不同的字段写入 `AppConfig/settings.override.json`，导入/导出沿用同一结构。
- **平台默认值覆写**：`src-tauri/src/config.rs` 中 `apply_platform_defaults` 在 macOS 上将 `hotkeys.activation.trigger` 覆写为 `Cmd+;`（其他平台为 `Ctrl+;`）。
- **语言（`app.locale`）**：允许 `system` / `zh-CN` / `en-US`；为 `system` 时由前后端各自解析系统语言，托盘/顶栏菜单文案随运行时语言实时刷新。
- **启动与外观**：
  - `app.launchOnLogin.enabled`（默认 `false`）：通过 `tauri-plugin-autostart` 同步登录项，下次登录生效；开机自启场景始终静默常驻托盘，不自动弹出 Settings。
  - `app.settingsWindow.openOnLaunch`（默认 `true`）：仅控制手动启动时是否自动打开 Settings，下次启动生效。
  - `app.settingsWindow.theme`（`system` / `light` / `dark`）：仅作用于 Settings WebView，不得影响 Overlay。
- **Layer 与键位约束**：
  - `combo` 固定为轴向两段式（`stage0 = 1xN`，`stage1 = Nx1`），不支持双轴 stage。
  - 键位列表仅按空白字符分隔；`,` 是合法键位字符，不可作分隔符。
- **鼠标配置（`mouse.*`）**：
  - 所有轨迹/随机/步进参数必须配置驱动，禁止在 Rust 中硬编码。
  - 当 `mouse.smoothMove = false` 时，从 `moveDurationMs` 起的平滑移动参数整体不参与执行与校验。
  - `mouse.actionCycle` 与 `mouse.disabledActions` 允许值：`left / right / middle / moveOnly / drag / doubleLeft / ctrlLeft / cmdLeft / shiftLeft`，且至少保留一个未禁用动作。

---

## 5. IPC 契约速查

类型定义见 [`src/lib/ipc/types.ts`](../src/lib/ipc/types.ts)，后端实现见 [`src-tauri/src/lib.rs`](../src-tauri/src/lib.rs)。

### Tauri Commands（前端 → 后端）

- 配置管理：`get_config`、`apply_config`、`reset_config`、`set_locale`、`get_config_dir`、`export_override_json`、`import_override_json`、`take_pending_backend_error`
- 更新检查：`check_release_update`（Linux 检查 `latest.json` 版本号；macOS / Windows 在前端经 `tauri-plugin-updater` 处理）
- Overlay 与动作执行：`overlay_renderer_ready`、`present_overlay_frame`、`native_click`、`drag_session_back`、`close_overlay`

### Tauri Events（后端 → 前端）

- 发往 `overlay`：`overlay:activate`、`overlay:action`、`overlay:hide`、`native:key`、`overlay:secure-input`
- 发往 `settings`：`backend:error`

### 窗口权限边界（`src-tauri/capabilities/`）

- `default.json`（`settings` + `overlay`）：仅 `core:default`、`opener:default`。
- `settings.json`（仅 `settings`）：额外授予 `updater:default`、`process:allow-restart`。

---

## 6. 历史原型说明

`demo/` 下保留了已冻结的 AutoHotkey v1 历史原型（止于 `demo/clickey_v3.1.ahk`，说明见 [`demo/clickey.md`](../demo/clickey.md)），仅用于历史回溯与交互参考，不再作为当前实现的基准。
