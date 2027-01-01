<a id="zh"></a>

<p align="center">
  <img src="./src-tauri/icons/icon-source.svg" width="88" height="88" alt="Clickey" />
</p>

<h1 align="center">Clickey</h1>

<p align="center">
  用<strong>分层网格与肌肉记忆</strong>，让键盘直接接管光标定位与点击<br />
  <sub>多级网格收缩 · 左/右/中键与两段式拖动 · 多显示器切换 · 内置 Playground 与 Settings 窗口</sub>
</p>

<p align="center">
  <strong>简体中文</strong> · <a href="#en">English</a>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <code>macOS</code> · <code>Windows</code> · <code>Linux</code> · <code>Tauri 2</code> · <code>MIT</code>
</p>

---

<div align="center">

![Clickey 交互演示](./screenshots/clickey-demo.webp)

[在线体验 ↗](https://xhugoliu.github.io/clickey/)

</div>

## 功能概览

- 键盘驱动的分层网格定位，支持多步收缩到小目标区域。
- 支持左键、右键、中键、仅移动、两段式拖动；左键双击与修饰键点击可按需启用。
- 支持撤销、取消、直达执行、区域微调、多显示器切换。
- 提供完整 Settings 窗口，可编辑 layers、热键、鼠标行为、遮罩样式、语言与启动项。
- 配置以“默认值 + override JSON”方式持久化，支持导入、导出、打开配置目录与恢复默认。
- 内置 Playground 练习区，可在不调用系统鼠标能力的前提下熟悉当前配置。

## 默认使用流程

1. 按激活热键在鼠标当前所在显示器打开 Overlay；再次按相同热键取消当前会话。
2. 按当前层键位逐步缩小区域。
3. 可用 `Enter` 切换动作、Arrow 键微调区域、`Backspace` 撤销上一步、`Tab` 切换显示器。
4. 到达满意精度后继续完成剩余层级，或按 `Space` 直接对当前区域中心执行动作。
5. `drag` 模式下先选起点再选终点，完成后执行左键拖动。

初始动作为 `mouse.actionCycle` 中第一个未禁用的动作（默认顺序：左键 -> 右键 -> 中键 -> 仅移动 -> 拖动）。默认层级先用两段式 combo 选择 15 列与 15 行，再用 3×5 单键网格精细裁剪。

## Settings 与配置

托盘左键切换设置页显隐，右键菜单提供 `设置 / 暂停(或启动) / 退出`。<br>
<img src="./screenshots/settings-general.webp" alt="设置页 - 通用"><br>
通用页管理语言、主题、启动项，以及 `导入 / 导出 / 打开目录 / 恢复默认`。<br>
<img src="./screenshots/settings-hotkeys.webp" alt="设置页 - 热键"><br>
热键页支持录制激活键与控制键，内置冲突检测。<br>
<img src="./screenshots/settings-layers-editor.webp" alt="设置页 - 层编辑"><br>
Layers 支持增删、排序、`single/combo` 切换、表格化键位编辑与按层字号设置。<br>
<img src="./screenshots/settings-overlay.webp" alt="设置页 - 遮罩"><br>
Overlay 页调整透明度、颜色、线宽、字体以及网格线与对角线显示。<br>
<img src="./screenshots/settings-mouse.webp" alt="设置页 - 鼠标"><br>
Mouse 页配置动作循环顺序与启用状态，以及平滑移动、随机落点、曲线、抖动和步进策略。

`settings.override.json` 仅保存与默认配置不同的字段。

## 更新

Settings 通用页显示当前版本并提供“检查更新”入口（基于 GitHub Releases 上的 `latest.json`）：

- macOS 与 Windows：支持应用内下载安装并重启，遵循系统代理设置，检查失败时自动重试一次。
- Linux：提示新版本并打开发布页，安装包需手动下载运行。
- macOS 当前使用 ad-hoc 签名，更新后系统可能要求重新勾选“辅助功能”（热键失效时再检查“输入监控”）；Windows 更新使用 MSI，可能弹出 UAC 提权确认。

## 安装与构建

### macOS（Apple Silicon）

```bash
brew tap xhugoliu/tap
brew trust xhugoliu/tap
brew install --cask --no-quarantine xhugoliu/tap/clickey
```

也可从 [GitHub Releases](https://github.com/xhugoliu/clickey/releases) 下载 `Clickey_<版本>_aarch64.dmg` 手动安装。

### Windows（x64）

从 [GitHub Releases](https://github.com/xhugoliu/clickey/releases) 下载 `Clickey_<版本>_x64.msi` 安装。

### Fedora 45 · GNOME 51 Wayland

从 [GitHub Releases](https://github.com/xhugoliu/clickey/releases) 下载 `Clickey_<版本>_linux_x64.tar.gz`，解压后运行 `bash install-gnome.sh` 安装到当前用户（若缺少 WebKitGTK 4.1，先执行 `sudo dnf install webkit2gtk4.1`）。

或从源码构建并安装：

```bash
sudo dnf install gcc glibc-devel webkit2gtk4.1-devel libayatana-appindicator-gtk3-devel librsvg2-devel
npm ci
npm run tauri:build -- --no-bundle
bash scripts/install-gnome.sh
```

首次安装后需注销并重新登录以加载 GNOME Shell 扩展；默认激活热键为 `Ctrl+;`，顶栏图标提供设置、暂停与退出菜单。

### 从源码运行与打包

1. 安装 Node.js、Rust 及 Tauri v2 系统依赖，执行 `npm install`。
2. 开发调试：`npm run tauri:dev`；桌面打包：`npm run tauri:build`；在线体验页：`npm run pages:dev` / `npm run pages:build`；重绘演示动画：`npm run demo:render`（需本机 Chrome 与 `img2webp`）。

## macOS 注意事项

- 激活时若提示“macOS 安全键盘输入已开启”，将焦点移到普通文本框或浏览器地址栏后重试即可。
- `tauri dev` 与安装后的 `Clickey.app` 在 macOS TCC 中是两个独立身份；安装版若无法移动或点击鼠标，请放到 `/Applications` 并在“系统设置 > 隐私与安全性 > 辅助功能”重新授权（热键无效再查“输入监控”）。
- `npm run tauri:build` 按 `Developer ID Application` -> `Apple Distribution` -> `Apple Development` 自动探测签名证书，未命中时回退到 ad-hoc `"-"`。
- macOS 全局热键仅支持 `F1`–`F20`（`F21`–`F24` 不可用）。

## 许可证

[MIT](./LICENSE)

---

<a id="en"></a>

<p align="center">
  <img src="./src-tauri/icons/icon-source.svg" width="88" height="88" alt="Clickey" />
</p>

<h1 align="center">Clickey</h1>

<p align="center">
  Use <strong>layered grids and muscle memory</strong> to drive cursor targeting from the keyboard<br />
  <sub>Multi-Step Grid Narrowing · Click &amp; Two-Phase Drag · Multi-Monitor Switching · Built-in Playground &amp; Settings</sub>
</p>

<p align="center">
  <a href="#zh">简体中文</a> · <strong>English</strong>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <code>macOS</code> · <code>Windows</code> · <code>Linux</code> · <code>Tauri 2</code> · <code>MIT</code>
</p>

---

<div align="center">

![Clickey Demo](./screenshots/clickey-demo.webp)

[Try Online ↗](https://xhugoliu.github.io/clickey/)

</div>

## Highlights

- Keyboard-driven layered grid targeting that narrows the cursor region in multiple steps.
- Supports left, right, middle, move-only, and two-phase drag actions; double-click and modifier-assisted clicks can be enabled when needed.
- Supports undo, cancel, direct execution, region nudging, and monitor switching.
- Includes a full Settings window for layers, hotkeys, mouse behavior, overlay appearance, language, and launch options.
- Persists configuration as "defaults + override JSON", with import, export, open-directory, and reset actions.
- Includes a local Playground for practicing without triggering native mouse input.

## Default Flow

1. Press the activation hotkey to open the overlay on the display under the cursor; press it again to cancel.
2. Press the keys for the current layer to keep shrinking the region.
3. Use `Enter` to switch actions, Arrow keys to nudge, `Backspace` to undo, and `Tab` to switch monitors.
4. Continue through remaining layers, or press `Space` to execute at the center of the current region.
5. In `drag` mode, pick the start point and then the end point to perform a left-button drag.

The initial action is the first enabled entry in `mouse.actionCycle` (default: left -> right -> middle -> move-only -> drag). The default layout uses a two-stage 15-column × 15-row combo layer followed by a 3×5 single-key grid for fine targeting.

## Settings and Config

Left-clicking the tray icon toggles the Settings window; the right-click menu provides `Settings / Pause (or Start) / Quit`.<br>
<img src="./screenshots/settings-general-en.webp" alt="Settings - General"><br>
General covers language, theme, launch options, and `Import / Export / Open Directory / Restore Defaults`.<br>
<img src="./screenshots/settings-hotkeys-en.webp" alt="Settings - Hotkeys"><br>
Hotkeys records activation and control keys with built-in conflict detection.<br>
<img src="./screenshots/settings-layers-editor-en.webp" alt="Settings - Layers"><br>
Layers supports adding, removing, reordering, switching `single/combo`, editing key tables, and setting per-layer font sizes.<br>
<img src="./screenshots/settings-overlay-en.webp" alt="Settings - Overlay"><br>
Overlay controls opacity, colors, line width, fonts, grid lines, and diagonals.<br>
<img src="./screenshots/settings-mouse-en.webp" alt="Settings - Mouse"><br>
Mouse configures action order/toggles, smooth movement, randomized landing, curve, jitter, and step strategy.

`settings.override.json` only stores fields that differ from the defaults.

## Updates

The General tab shows the current version and provides "Check for updates" via `latest.json` on GitHub Releases:

- macOS and Windows: download and install in place with automatic single retry and system proxy support.
- Linux: notifies of the new version and opens the release page for manual installation.
- macOS builds are ad-hoc signed, so Accessibility (and Input Monitoring if hotkeys stop firing) may need to be re-enabled after updating; Windows updates use an MSI installer and may prompt for UAC.

## Install and Build

### macOS (Apple Silicon)

```bash
brew tap xhugoliu/tap
brew trust xhugoliu/tap
brew install --cask --no-quarantine xhugoliu/tap/clickey
```

Or download `Clickey_<version>_aarch64.dmg` from [GitHub Releases](https://github.com/xhugoliu/clickey/releases).

### Windows (x64)

Download `Clickey_<version>_x64.msi` from [GitHub Releases](https://github.com/xhugoliu/clickey/releases).

### Fedora 45 · GNOME 51 Wayland

Download `Clickey_<version>_linux_x64.tar.gz` from [GitHub Releases](https://github.com/xhugoliu/clickey/releases), extract it, and run `bash install-gnome.sh` (install `webkit2gtk4.1` first if missing).

Or build and install from source:

```bash
sudo dnf install gcc glibc-devel webkit2gtk4.1-devel libayatana-appindicator-gtk3-devel librsvg2-devel
npm ci
npm run tauri:build -- --no-bundle
bash scripts/install-gnome.sh
```

Log out and back in once after the first install so GNOME Shell loads the extension. Default activation hotkey is `Ctrl+;`, and the top-bar icon opens Settings, Pause, and Quit.

### Run and Build from Source

1. Install Node.js, Rust, and Tauri v2 system dependencies, then run `npm install`.
2. Dev: `npm run tauri:dev`; desktop build: `npm run tauri:build`; online experience: `npm run pages:dev` / `npm run pages:build`; re-render demo animation: `npm run demo:render` (requires local Chrome and `img2webp`).

## macOS Notes

- If activation shows a "macOS Secure Keyboard Input is active" notice, move focus to a regular text field or browser address bar and press the hotkey again.
- `tauri dev` and installed `Clickey.app` have separate TCC identities. If the installed app cannot move or click the cursor, place `Clickey.app` in `/Applications` and re-authorize it in `System Settings > Privacy & Security > Accessibility` (and `Input Monitoring` if hotkeys fail).
- `npm run tauri:build` probes signing certificates in order: `Developer ID Application` -> `Apple Distribution` -> `Apple Development`, falling back to ad-hoc `"-"`.
- On macOS, global hotkeys only support `F1`–`F20` (`F21`–`F24` are unavailable).

## License

[MIT](./LICENSE)
