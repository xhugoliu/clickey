<a id="zh"></a>

<div align="center">

<img src="./src-tauri/icons/icon-source.svg" width="88" height="88" alt="Clickey">

# Clickey

<p align="center"><a href="#en">English</a></p>

用分层网格和肌肉记忆，减少手腕在鼠标与键盘之间来回切换。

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

1. 按激活热键，Overlay 在鼠标当前所在显示器上打开；再次按相同激活热键会取消当前会话，不执行任何动作。
2. 按当前层对应的键，逐步把 Region 缩小到目标附近。
3. 如有需要，用 `Enter` 切换动作，用 Arrow 微调区域，用 `Backspace` 撤销上一步。
4. 到达满意精度后，继续完成后续层级，或直接按 `Space` 执行当前区域中心点动作。
5. 如果当前动作是 `drag`，会先选择起点，再选择终点，最后执行一次左键拖动。

激活 Overlay 时，初始动作来自 `mouse.actionCycle` 中第一个未被 `mouse.disabledActions` 禁用的动作。默认顺序是：左键 -> 右键 -> 中键 -> 仅移动 -> 拖动。

默认层级方案沿用 v3.1 的思路：先用 combo 两段式选择 15 列和 15 行，再用一层 3x5 单键网格做最后一次精细裁剪。所有层与阶段都支持微调。

## Settings 与配置

Settings 已经覆盖正式使用需要的主要入口，托盘左键可切换设置页显隐，右键菜单提供 `设置 / 暂停(或启动) / 退出`。<br>
<img src="./screenshots/settings-general.webp" alt="设置页 - 通用"><br>
通用页负责语言、主题、启动项，以及 `导入 / 导出 / 打开目录 / 恢复默认` 这些配置操作。<br>
<img src="./screenshots/settings-hotkeys.webp" alt="设置页 - 热键"><br>
热键页支持录制激活键和控制键，也会做冲突检测。<br>
<img src="./screenshots/settings-layers-editor.webp" alt="设置页 - 层编辑"><br>
Layers 支持增删、上下移动、`single/combo` 切换、表格化键位编辑和按层字体大小设置。<br>
<img src="./screenshots/settings-overlay.webp" alt="设置页 - 遮罩"><br>
Overlay 页集中调整透明度、颜色、线宽、字体，以及网格线和对角线显示。<br>
<img src="./screenshots/settings-mouse.webp" alt="设置页 - 鼠标"><br>
Mouse 页负责动作顺序与启用状态，以及平滑移动、随机落点、曲率、抖动和步进策略。

配置以 override JSON 持久化，`settings.override.json` 只记录与默认配置不同的字段。Settings 的“打开目录”会直接打开配置所在目录。

## 更新

Settings 的通用页提供“检查更新”入口，并显示当前版本。

- macOS 与 Windows：检测到新版本后可直接下载并安装，安装完成后按提示重启应用。
- Linux：目前只提示新版本并打开发布页，安装包仍需手动下载运行。
- 检查更新失败时会自动重试一次；macOS / Windows 会遵循系统代理设置。
- macOS 当前使用 ad-hoc 签名，更新后系统可能要求重新勾选“辅助功能”权限；如果激活热键不生效，再检查“输入监控”。
- Windows 使用 MSI 安装包，更新过程可能弹出 UAC 提权确认。

自动更新依赖 GitHub Releases 上的 `latest.json`，无需额外服务。首次带更新能力的版本仍需手动安装，之后才能自动升级。

## 运行与构建

### macOS（Homebrew Cask，Apple Silicon）

```bash
brew tap xhugoliu/tap
brew trust xhugoliu/tap
brew install --cask --no-quarantine xhugoliu/tap/clickey
```

也可以直接从 [GitHub Releases](https://github.com/xhugoliu/clickey/releases) 下载 `Clickey_<版本>_aarch64.dmg` 手动安装。

### 从源码运行

1. 安装 Node.js、Rust，以及 Tauri v2 对应的系统依赖。
2. 安装依赖：`npm install`
3. 启动开发环境：`npm run tauri:dev`

### 打包

- 构建桌面应用：`npm run tauri:build`
- 仅构建桌面前端：`npm run build`
- 构建在线体验页（GitHub Pages）：`npm run pages:build`（本地预览：`npm run pages:dev`）
- 重新合成 README 动画：`npm run demo:render`（需本机 Chrome 与 `img2webp`）

### Fedora 45 · GNOME 51 Wayland

从 [GitHub Releases](https://github.com/xhugoliu/clickey/releases) 下载 `Clickey_<版本>_linux_x64.tar.gz`，解压后在解压目录运行 `bash install-gnome.sh`，即可安装到当前用户。发布包包含 Clickey 和 GNOME Shell 扩展。若系统缺少 WebKitGTK 4.1，先运行 `sudo dnf install webkit2gtk4.1`。

也可以安装构建依赖，从仓库根目录构建并安装到当前用户：

```bash
sudo dnf install gcc glibc-devel webkit2gtk4.1-devel libayatana-appindicator-gtk3-devel librsvg2-devel
npm ci
npm run tauri:build -- --no-bundle
bash scripts/install-gnome.sh
```

首次安装后，注销并重新登录一次，让 GNOME Shell 加载 Clickey 扩展。应用列表里打开 **Clickey**，默认用 `Ctrl+;` 唤出网格。顶栏 Clickey 图标打开设置、暂停或退出菜单。设置窗口在扩展加载前也可以打开。

Linux 桌面版面向 GNOME 51 Wayland，由 Shell 扩展显示遮罩并执行鼠标动作。扩展使用当前用户安装的 Clickey，调试全局热键和鼠标动作时请使用上述安装入口。

### GitHub 自动发布

在 `package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 和 `src-tauri/tauri.conf.json` 中同步提升版本号（例如从 `1.0.11` 升到 `1.0.12`），提交并推送到 `main`，然后推送对应语义化标签触发 **Release** 工作流：

```bash
git tag v1.0.12
git push origin v1.0.12
```

GitHub Actions 会强校验标签与 5 个版本文件一致，测试并构建 Apple Silicon macOS DMG、Windows x64 MSI 和 Fedora 45 / GNOME 51 Wayland Linux x64 安装归档；全部安装包上传并通过 SHA-256 校验后自动发布 GitHub Release 并更新 Homebrew Cask。

普通提交和 PR 仅运行 **CI** 工作流（版本一致性与前端/格式检查）。可在 Actions 的 **Release** 页面通过 `workflow_dispatch` 手动演练三平台打包，或用 **Re-run failed jobs** 重试失败的发布。

### 常用检查命令

- 单测：`npm test`
- 类型检查：`npm run check`
- ESLint：`npm run lint`
- 格式化：`npm run format`

## macOS 注意事项

- 如果激活时提示“macOS 安全键盘输入已开启”，先将焦点移到普通文本框或浏览器地址栏，再按激活热键。提示自动消失，无需重启 Clickey。
- `tauri dev` 与安装后的 `Clickey.app` 在 macOS TCC 里是两个不同身份；开发态能用，不代表安装态已经拿到权限。
- 如果安装后的版本能打开 Overlay、但不能移动或点击鼠标，请先把 `Clickey.app` 放到 `/Applications`，再到“系统设置 > 隐私与安全性 > 辅助功能”里重新授权。
- 如果激活热键也不生效，再额外检查“输入监控”权限。
- `npm run tauri:build` 会优先自动探测本机签名证书：`Developer ID Application` -> `Apple Distribution` -> `Apple Development`；未命中时会显式回退到 ad-hoc `"-"`。
- macOS 当前仅支持把 `F1` 到 `F20` 用作可注册的全局热键；`F21` 到 `F24` 不可用。

## 架构概览

- Core Engine（TypeScript）：纯逻辑状态机，负责按键推进、Region 裁剪、撤销、直达与微调。
- Overlay Renderer（Svelte）：只负责渲染遮罩，不抢焦点、不读键盘。
- Settings UI（Svelte）：配置编辑、override JSON 导入导出、本地 Playground。
- Native Layer（Rust）：全局热键、显示器信息、鼠标移动与点击。
- Desktop Shell（Tauri）：窗口、托盘、配置下发与前后端通信。

## 历史参考

`demo/` 目录里保留了早期原型文件，只用于回看旧交互或做行为对照，不参与当前版本定义。需要时可查看 `demo/clickey.md`。

## 开发协作

如果你是开发者，直接以仓库里的代码和默认配置为准；如果你要让大模型或智能体接力维护，请先阅读 `AGENTS.md`。

## 许可证

[MIT](./LICENSE)

---

<a id="en"></a>

<div align="center">

<img src="./src-tauri/icons/icon-source.svg" width="88" height="88" alt="Clickey">

# Clickey

<p align="center"><a href="#zh">简体中文</a></p>

Use layered grids and muscle memory to reduce back-and-forth switching between keyboard and mouse.

![Clickey Demo](./screenshots/clickey-demo.webp)

[Try Online ↗](https://xhugoliu.github.io/clickey/)

</div>

## Highlights

- Keyboard-driven layered grid targeting that narrows the cursor region in multiple steps.
- Supports left, right, middle, move-only, and two-phase drag actions; double-click and modifier-assisted clicks can be enabled when needed.
- Supports undo, cancel, direct execution, region nudging, and monitor switching.
- Includes a full Settings window for layers, hotkeys, mouse behavior, overlay appearance, language, and launch options.
- Persists configuration as "defaults + override JSON", with import, export, open-directory, and reset actions.
- Includes a local Playground so you can practice without triggering native mouse input.

## Default Flow

1. Press the activation hotkey to open the overlay on the display currently under the cursor; pressing the same hotkey again cancels the current session without performing any action.
2. Press the keys for the current layer to keep shrinking the region.
3. Use `Enter` to switch actions, Arrow keys to nudge the region, and `Backspace` to undo when needed.
4. Continue through the remaining layers, or press `Space` to execute at the center of the current region.
5. If the current action is `drag`, select the start point first, then the end point, and Clickey performs a left-button drag.

When the overlay opens, the initial action is the first action in `mouse.actionCycle` that is not disabled by `mouse.disabledActions`. The default order is: left -> right -> middle -> move-only -> drag.

The default layer layout follows the v3.1 approach: first use a two-stage combo layer to choose among 15 columns and 15 rows, then use a final 3x5 single-key grid for fine targeting. Nudging works in every layer and stage.

## Settings and Config

Settings already covers the main entry points for daily use. Left-clicking the tray icon toggles the Settings window, and the right-click menu provides `Settings / Pause (or Start) / Quit`.<br>
<img src="./screenshots/settings-general-en.webp" alt="Settings - General"><br>
The General page handles language, theme, launch options, and the `Import / Export / Open Directory / Restore Defaults` actions.<br>
<img src="./screenshots/settings-hotkeys-en.webp" alt="Settings - Hotkeys"><br>
The Hotkeys page lets you record activation and control keys, with conflict detection built in.<br>
<img src="./screenshots/settings-layers-editor-en.webp" alt="Settings - Layers"><br>
Layers can be added, removed, reordered, switched between `single` and `combo`, edited in tables, and configured with per-layer font sizes.<br>
<img src="./screenshots/settings-overlay-en.webp" alt="Settings - Overlay"><br>
The Overlay page controls opacity, colors, line width, fonts, and whether grid lines and diagonals are shown.<br>
<img src="./screenshots/settings-mouse-en.webp" alt="Settings - Mouse"><br>
The Mouse page manages action order, enabled states, smooth movement, randomized landing, curve, jitter, and step strategy.

Configuration is persisted as override JSON. `settings.override.json` only stores values that differ from the defaults, and `Open Directory` opens the config location directly.

## Updates

The General page in Settings shows the current version and provides a "Check for updates" action.

- macOS and Windows: a new version can be downloaded and installed in place, then the app restarts.
- Linux: Clickey only reports the new version and opens the release page; install the archive manually.
- A failed update check is retried once automatically, and macOS / Windows follow the system proxy settings.
- macOS builds are ad-hoc signed, so the system may ask you to re-enable Accessibility after an update. If the activation hotkey still does not work, check Input Monitoring as well.
- Windows uses an MSI installer, so the update may show a UAC elevation prompt.

In-app updates use a `latest.json` file on GitHub Releases and need no extra service. The first release with update support still has to be installed manually; later versions can update in place.

## Run and Build

### macOS (Homebrew Cask, Apple Silicon)

```bash
brew tap xhugoliu/tap
brew trust xhugoliu/tap
brew install --cask --no-quarantine xhugoliu/tap/clickey
```

You can also download `Clickey_<version>_aarch64.dmg` directly from [GitHub Releases](https://github.com/xhugoliu/clickey/releases).

### Run from Source

1. Install Node.js, Rust, and the system dependencies required by Tauri v2.
2. Install dependencies: `npm install`
3. Start the development app: `npm run tauri:dev`

### Build

- Build the desktop app: `npm run tauri:build`
- Build the desktop frontend only: `npm run build`
- Build the online experience (GitHub Pages): `npm run pages:build` (local dev: `npm run pages:dev`)
- Re-render the README animation: `npm run demo:render` (requires local Chrome and `img2webp`)

### Fedora 45 · GNOME 51 Wayland

Download `Clickey_<version>_linux_x64.tar.gz` from [GitHub Releases](https://github.com/xhugoliu/clickey/releases), extract it, and run `bash install-gnome.sh` from the extracted directory to install Clickey for the current user. The archive includes both Clickey and the GNOME Shell extension. If WebKitGTK 4.1 is missing, run `sudo dnf install webkit2gtk4.1` first.

You can also install build dependencies, build from the repository root, and install for the current user:

```bash
sudo dnf install gcc glibc-devel webkit2gtk4.1-devel libayatana-appindicator-gtk3-devel librsvg2-devel
npm ci
npm run tauri:build -- --no-bundle
bash scripts/install-gnome.sh
```

After the first installation, log out and log back in once so GNOME Shell discovers the Clickey extension. Launch **Clickey** from the app menu and press `Ctrl+;` by default to open the grid. The top-bar Clickey icon opens the Settings / Pause / Quit menu. The Settings window can also be opened before the extension is loaded.

The Linux build targets GNOME 51 Wayland, where the Shell extension renders the overlay and performs pointer actions. The extension connects to the current user's installed Clickey binary, so use the installation flow above when debugging global hotkeys and mouse actions.

### Automated GitHub Releases

Bump the version consistently across `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json` (for example from `1.0.11` to `1.0.12`), push or merge to `main`, and push the matching semantic version tag to trigger the **Release** workflow:

```bash
git tag v1.0.12
git push origin v1.0.12
```

GitHub Actions verifies that the tag matches all five version files, tests and builds the Apple Silicon macOS DMG, Windows x64 MSI, and Fedora 45 / GNOME 51 Wayland Linux x64 archive, verifies every uploaded asset by SHA-256, publishes the GitHub Release, and updates the Homebrew Cask.

Regular pushes and PRs run the lightweight **CI** workflow (version sync, frontend, and formatting checks). You can trigger **Release** manually via `workflow_dispatch` for a three-platform dry-run build, or use **Re-run failed jobs** to retry a failed release.

### Common Checks

- Tests: `npm test`
- Type checking: `npm run check`
- ESLint: `npm run lint`
- Formatting: `npm run format`

## macOS Notes

- If activating Clickey shows a "macOS Secure Keyboard Input is enabled" notice, move focus to a regular text field or browser address bar and press the activation hotkey again. The notice disappears automatically without restarting Clickey.
- `tauri dev` and the packaged `Clickey.app` are separate TCC identities on macOS. Working in development does not mean the installed app is already authorized.
- If the installed app can open the overlay but cannot move or click the mouse, move `Clickey.app` to `/Applications`, then re-authorize it in `System Settings > Privacy & Security > Accessibility`.
- If the activation hotkey also does not work, check `Input Monitoring` as well.
- `npm run tauri:build` automatically looks for signing certificates in this order: `Developer ID Application` -> `Apple Distribution` -> `Apple Development`; if none are found, it falls back to ad-hoc signing with `"-"`.
- On macOS, only `F1` through `F20` can currently be registered as global hotkeys; `F21` through `F24` are unavailable.

## Architecture

- Core Engine (TypeScript): a pure state machine for key progression, region cropping, undo, direct execution, and nudging.
- Overlay Renderer (Svelte): renders the overlay only; it does not take focus or read keyboard input.
- Settings UI (Svelte): config editing, override JSON import/export, and the local Playground.
- Native Layer (Rust): global hotkeys, monitor information, mouse movement, and clicks.
- Desktop Shell (Tauri): windows, tray integration, config delivery, and frontend/native communication.

## Historical Reference

The `demo/` directory keeps earlier prototypes only for reviewing past interaction ideas and behavior comparisons. It does not define the current product. See `demo/clickey.md` when needed.

## Development

If you are contributing code, use the repository code and the current default config as the source of truth. If another model or agent will continue the work, read `AGENTS.md` first.

## License

[MIT](./LICENSE)
