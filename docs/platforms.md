# Platform Specifics & Native Constraints

Clickey 在三大桌面平台上共享同一套 Core Engine 与 UI，但 Native 层差异明显。修改 Rust 原生代码、托盘/窗口生命周期、热键、鼠标执行或 GNOME 扩展前，请先核对对应平台约束。

> 跨平台编译常见坑：`src-tauri/Cargo.toml` 对 `linux` 与 `not(linux)` 划分了不同依赖（如 `gio` / `keyboard-types` / `tauri-plugin-single-instance` vs `enigo` / `tauri-plugin-global-shortcut`）。改动 `src-tauri/src/lib.rs` 中条件导入或 `#[cfg(target_os = ...)]` 分支时，务必核对两端 import 与未用符号，避免 Linux CI 编不过。

---

## 1. 平台能力实现矩阵

| 能力          | macOS (Apple Silicon)                   | Windows (x64)                       | Linux (Fedora 45 / GNOME 51 Wayland)                          |
| ------------- | --------------------------------------- | ----------------------------------- | ------------------------------------------------------------- |
| 全局热键      | `tauri-plugin-global-shortcut`          | `tauri-plugin-global-shortcut`      | Clickey GNOME Shell 扩展（会话 D-Bus）                        |
| 鼠标与修饰键  | `enigo = "0.1"`                         | `enigo = "0.1"`                     | GNOME Shell 扩展（`pointer.rs` → D-Bus）                      |
| Overlay 显示  | Tauri 透明无焦点窗口                    | Tauri 透明无焦点窗口                | Svelte 生成图像 → `present_overlay_frame` → Shell 扩展绘制    |
| 托盘/状态入口 | Tauri system tray                       | Tauri system tray                   | GNOME Shell 扩展顶栏图标（同组菜单）                          |
| 应用内更新    | `tauri-plugin-updater`（直接下载安装）  | `tauri-plugin-updater`（MSI + UAC） | `check_release_update` 读取 `latest.json`，仅提示并打开发布页 |
| 开机自启动    | `tauri-plugin-autostart`（LaunchAgent） | `tauri-plugin-autostart`            | `tauri-plugin-autostart`                                      |

托盘图标约定：应用图标保留底板；托盘使用独立透明几何图标（`src-tauri/icons/tray-active.png` / `tray-paused.png`），运行中显示中心圆点，暂停时隐藏。托盘左键切换 Settings 显隐；右键菜单为 `设置 / 暂停(或启动) / 退出`，文案随 i18n 实时同步。

---

## 2. macOS

### Agent 模式与 Dock / 托盘生命周期

- `src-tauri/Info.plist` 合并 `LSUIElement = true`，以 agent app 方式启动。
- 手动启动是否打开 Settings 由 `app.settingsWindow.openOnLaunch` 控制；通过登录自启拉起时始终静默常驻托盘。
- Settings 窗口可见时显示 Dock 图标；关闭设置页（如 `Cmd+W`）销毁窗口回托盘并收起 Dock；`Cmd+Q` 或托盘“退出”才真正结束进程。

### TCC 权限与签名

- 移动/点击鼠标依赖系统“辅助功能”权限；激活热键异常时还需检查“输入监控”。
- `tauri dev` 与打包后的 `Clickey.app` 在 TCC 中是两个独立身份；排查“开发态正常、安装态无法点击”时优先核对安装版是否单独授权。
- 当前为 ad-hoc 签名（`-`），每次重打包或应用内更新都会改变 cdhash，导致 TCC 权限需要重新勾选（拿到 Developer ID 证书并公证后方可跨版本保留）。
- 默认构建走 `npm run tauri:build`（[`scripts/tauri-build.mjs`](../scripts/tauri-build.mjs)）：自动按 `Developer ID Application` → `Apple Distribution` → `Apple Development` 探测证书，未命中则显式回退到 `APPLE_SIGNING_IDENTITY="-"`。需要指定证书时优先用环境变量覆盖，不要改业务代码。

### 安全键盘输入（Secure Event Input）

- 激活热键时 Native 检查 `IsSecureEventInputEnabled()`。
- 保护开启时，Overlay 仅显示 4 秒本地化提示（`overlay:secure-input`），**不注册网格热键、不启动选择会话**。
- 保护解除后再次按热键可正常激活；旧提示的 4 秒计时器通过会话 generation 保护，**不得关闭新会话**。

### 全局热键上限

- 当前 `tauri-plugin-global-shortcut` / `global-hotkey` 链路在 macOS 上仅稳定支持到 `F20`。
- Settings 录制函数键需兼容 AppKit 私有字符（`NSF*FunctionKey`），但 `F21`–`F24` 不可作为可注册全局热键。

### 关键已知避坑（详见 `docs/troubleshooting.md`）

- **热键注册/注销不得在后台线程直接调用**：必须通过 `app.run_on_main_thread` 投递，配合 `AppState.overlay_starting` 防止快速连按死锁。
- **平滑移动不得依赖每步 `thread::sleep`**：LaunchAgent 后台进程会触发定时器合并导致减速 ~3.7 倍，现已改为 `Instant` 忙等 pacing。
- **外接缩放屏坐标**：Core / Overlay 使用 Tauri monitor physical 坐标，Native 执行点击前按命中的 monitor `scale_factor` 转回 Enigo / CGEvent 坐标系。

---

## 3. Linux（Fedora 45 / GNOME 51 Wayland）

### D-Bus 与 GNOME Shell 扩展架构

- 扩展源码位于 [`linux/gnome-shell/clickey@xhugoliu/`](../linux/gnome-shell/clickey@xhugoliu/)（`extension.js`、`overlay.js`、`panel.js`、`pointer.js`、`metadata.json`）。
- 后端桥接位于 [`src-tauri/src/gnome_shell.rs`](../src-tauri/src/gnome_shell.rs)（Bus 名 `io.github.xhugoliu.Clickey.Shell`，对象路径 `/io/github/xhugoliu/Clickey/Shell`）、[`src-tauri/src/linux_shortcut.rs`](../src-tauri/src/linux_shortcut.rs) 与 [`src-tauri/src/pointer.rs`](../src-tauri/src/pointer.rs)。
- **客户端校验**：扩展验证会话 D-Bus 调用方对应当前用户安装的 Clickey 可执行文件，因此调试全局热键和鼠标动作需走安装入口。
- **仅会话期模态抓键**：非激活态仅由 `grab_accelerator` 监听全局激活键；Overlay 会话期间改由扩展以 `Main.pushModal` 模态接管键盘事件并消费所有按键（避免聚焦输入框时被 Wayland `text-input` / IBus 输入法抢先拦截）。执行点击或拖动前，后端先调用 `HideOverlay` 退出模态并释放 stage grab，确保虚拟指针事件准确落到目标窗口。
- **Mutter 合成约束**：GNOME Overlay actor 存在期间暂停 Mutter 的直接扫描输出（direct scanout），确保全屏窗口或隐藏顶栏场景下遮罩仍参与合成；连续更新网格复用同一 actor，销毁 actor 时释放合成请求。
- **坐标缩放**：Tao 会将 GTK monitor 逻辑坐标乘以 buffer scale；`pointer.rs` 在 mixed-scale 场景下始终按选定显示器的 `scale` 换算指针坐标。

### 安装与打包脚本

- 用户级安装：[`scripts/install-gnome.sh`](../scripts/install-gnome.sh) 安装可执行文件、桌面入口与 Shell 扩展。GNOME 首次发现本地扩展需注销重新登录；扩展未加载时 Settings 窗口仍可独立打开编辑配置。
- 发布归档：[`scripts/package-linux.sh`](../scripts/package-linux.sh) 产出 `Clickey_<版本>_linux_x64.tar.gz`（含二进制、安装脚本、扩展与图标）。

---

## 4. Windows（x64）

- 打包产物为 MSI 安装包（CI 在 `windows-2025` runner 构建 `x64_en-US.msi` 并重命名为 `Clickey_<版本>_x64.msi`）。
- 应用内更新走 `tauri-plugin-updater`，安装 MSI 时可能触发系统 UAC 提权确认。
- 系统代理：`tauri-plugin-updater` 2.10 未直接暴露 `system-proxy` 开关，项目通过在 `src-tauri/Cargo.toml` 对同名 `reqwest` 依赖启用 `system-proxy` 特性统一，使 updater 遵循系统代理（Windows 会引入 `windows-registry`，macOS 引入 `system-configuration`）。
