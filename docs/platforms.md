# Platform Specifics & Native Constraints

`src-tauri/Cargo.toml` 按 `linux` 与 `not(linux)` 划分依赖（`gio` / `keyboard-types` / `tauri-plugin-single-instance` vs `enigo` / `tauri-plugin-global-shortcut`）。改动 `src-tauri/src/lib.rs` 的条件编译分支时，务必核对两端 import 与未用符号，避免跨平台 CI 编译失败。

## 1. 平台实现矩阵

| 能力         | macOS (Apple Silicon)          | Windows (x64)                       | Linux (Fedora 45 / GNOME 51 Wayland)                        |
| ------------ | ------------------------------ | ----------------------------------- | ----------------------------------------------------------- |
| 全局热键     | `tauri-plugin-global-shortcut` | `tauri-plugin-global-shortcut`      | GNOME Shell 扩展（会话 D-Bus）                              |
| 鼠标与修饰键 | `enigo = "0.1"`                | `enigo = "0.1"`                     | GNOME Shell 扩展（`pointer.rs` → D-Bus）                    |
| Overlay 显示 | Tauri 透明无焦点窗口           | Tauri 透明无焦点窗口                | Svelte 渲染帧 → `present_overlay_frame` → Shell 扩展绘制    |
| 托盘/顶栏    | Tauri system tray              | Tauri system tray                   | GNOME Shell 扩展顶栏图标                                    |
| 应用内更新   | `tauri-plugin-updater`         | `tauri-plugin-updater`（MSI + UAC） | `check_release_update` 查 `latest.json`，打开发布页手动安装 |
| 开机自启动   | `tauri-plugin-autostart`       | `tauri-plugin-autostart`            | `tauri-plugin-autostart`                                    |

托盘使用独立透明几何图标（`tray-active.png` / `tray-paused.png`，运行态带中心圆点），左键切换 Settings，右键菜单文案随 i18n 实时同步。

## 2. macOS

- **Agent 模式与生命周期**：`src-tauri/Info.plist` 设置 `LSUIElement = true`；Settings 可见时显示 Dock 图标，关窗（`Cmd+W`）销毁窗口回托盘并收起 Dock，仅 `Cmd+Q` 或托盘“退出”结束进程。
- **TCC 权限与签名**：移动/点击依赖“辅助功能”，热键异常再查“输入监控”。`tauri dev` 与打包 `Clickey.app` 在 TCC 中身份独立；当前 ad-hoc 签名（`-`）每次重打包或更新都会改变 cdhash，需重新勾选权限。[`scripts/tauri-build.mjs`](../scripts/tauri-build.mjs) 按 `Developer ID Application` → `Apple Distribution` → `Apple Development` 自动探测证书并回退 `APPLE_SIGNING_IDENTITY="-"`，需要指定证书时用环境变量覆盖。
- **安全键盘输入**：激活时检查 `IsSecureEventInputEnabled()`；保护开启时仅展示 4 秒 `overlay:secure-input` 提示、不注册网格热键，4 秒定时器受会话 generation 保护不得误关新会话。
- **热键上限**：`global-hotkey` 在 macOS 仅稳定支持到 `F20`（Settings 录制兼容 AppKit `NSF*FunctionKey`，但 `F21`–`F24` 不可注册）。
- **历史深坑**（热键主线程投递防死锁、LaunchAgent 平滑移动忙等、外接缩放屏坐标换算）：改动前务必先看 [`docs/troubleshooting.md`](./troubleshooting.md)。

## 3. Linux（Fedora 45 / GNOME 51 Wayland）

- **扩展与 D-Bus**：扩展位于 [`linux/gnome-shell/clickey@xhugoliu/`](../linux/gnome-shell/clickey@xhugoliu/)，Rust 桥接在 [`src-tauri/src/gnome_shell.rs`](../src-tauri/src/gnome_shell.rs)（Bus `io.github.xhugoliu.Clickey.Shell`，路径 `/io/github/xhugoliu/Clickey/Shell`）。扩展会校验调用方对应当前用户安装的 Clickey 二进制，调试全局热键和鼠标须走 [`scripts/install-gnome.sh`](../scripts/install-gnome.sh) 安装入口。
- **会话期模态抓键**：非激活态仅用 `grab_accelerator` 监听激活键；会话期间通过 `Main.pushModal` 模态接管按键（避免 IBus 拦截，根因见 [`docs/troubleshooting.md`](./troubleshooting.md)），执行点击/拖动前须先调用 `HideOverlay` 退出模态并释放 stage grab。
- **合成与缩放**：Overlay actor 存活期间暂停 Mutter direct scanout，连续更新复用同一 actor；`pointer.rs` 在 mixed-scale 下按选定显示器 `scale` 换算坐标。
- **安装与打包**：首次安装需注销重登以发现本地扩展（扩展未加载时 Settings 仍可独立打开）；[`scripts/package-linux.sh`](../scripts/package-linux.sh) 打包 `Clickey_<版本>_linux_x64.tar.gz`。

## 4. Windows（x64）

- 发布产物为 `Clickey_<版本>_x64.msi`（应用内更新安装 MSI 时可能触发 UAC）。系统代理与更新策略见 [`docs/release-and-ci.md`](./release-and-ci.md)。
