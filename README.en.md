# Clickey

<p align="center"><sub><a href="./README.md">简体中文</a> · <strong>English</strong></sub></p>

Use layered grids and muscle memory to reduce back-and-forth switching between keyboard and mouse.

![Playground Demo](./screenshots/playground-demo.gif)

## ✨ Highlights

- Keyboard-driven layered grid targeting that narrows the cursor region in multiple steps.
- Supports left, right, middle, move-only, and two-phase drag actions; double-click and modifier-assisted clicks can be enabled when needed.
- Supports undo, cancel, direct execution, region nudging, and monitor switching.
- Includes a full Settings window for layers, hotkeys, mouse behavior, overlay appearance, language, and launch options.
- Persists configuration as "defaults + override JSON", with import, export, open-directory, and reset actions.
- Includes a local Playground so you can practice without triggering native mouse input.

## ⚡ Default Flow

1. Press the activation hotkey to open the overlay on the display currently under the cursor; pressing the same hotkey again cancels the current session without performing any action.
2. Press the keys for the current layer to keep shrinking the region.
3. Use `Enter` to switch actions, Arrow keys to nudge the region, and `Backspace` to undo when needed.
4. Continue through the remaining layers, or press `Space` to execute at the center of the current region.
5. If the current action is `drag`, select the start point first, then the end point, and Clickey performs a left-button drag.

When the overlay opens, the initial action is the first action in `mouse.actionCycle` that is not disabled by `mouse.disabledActions`. The default order is: left -> right -> middle -> move-only -> drag.

The default layer layout follows the v3.1 approach: first use a two-stage combo layer to choose among 15 columns and 15 rows, then use a final 3x5 single-key grid for fine targeting. Nudging works in every layer and stage.

## ⚙️ Settings and Config

Settings already covers the main entry points for daily use. Left-clicking the tray icon toggles the Settings window, and the right-click menu provides `Settings / Pause (or Start) / Quit`.<br>
<img src="./screenshots/settings-general-en.png" alt="Settings - General"><br>
The General page handles language, theme, launch options, and the `Import / Export / Open Directory / Restore Defaults` actions.<br>
<img src="./screenshots/settings-hotkeys-en.png" alt="Settings - Hotkeys"><br>
The Hotkeys page lets you record activation and control keys, with conflict detection built in.<br>
<img src="./screenshots/settings-layers-editor-en.png" alt="Settings - Layers"><br>
Layers can be added, removed, reordered, switched between `single` and `combo`, edited in tables, and configured with per-layer font sizes.<br>
<img src="./screenshots/settings-overlay-en.png" alt="Settings - Overlay"><br>
The Overlay page controls opacity, colors, line width, fonts, and whether grid lines and diagonals are shown.<br>
<img src="./screenshots/settings-mouse-en.png" alt="Settings - Mouse"><br>
The Mouse page manages action order, enabled states, smooth movement, randomized landing, curve, jitter, and step strategy.

Configuration is persisted as override JSON. `settings.override.json` only stores values that differ from the defaults, and `Open Directory` opens the config location directly.

## 🔄 Updates

The General page in Settings shows the current version and provides a "Check for updates" action.

- macOS and Windows: a new version can be downloaded and installed in place, then the app restarts.
- Linux: Clickey only reports the new version and opens the release page; install the archive manually.
- A failed update check is retried once automatically, and macOS / Windows follow the system proxy settings.
- macOS builds are ad-hoc signed, so the system may ask you to re-enable Accessibility after an update. If the activation hotkey still does not work, check Input Monitoring as well.
- Windows uses an MSI installer, so the update may show a UAC elevation prompt.

In-app updates use a `latest.json` file on GitHub Releases and need no extra service. The first release with update support still has to be installed manually; later versions can update in place.

## 🛠️ Run and Build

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
- Build the frontend only: `npm run build`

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

## 🍎 macOS Notes

- If activating Clickey shows a "macOS Secure Keyboard Input is enabled" notice, move focus to a regular text field or browser address bar and press the activation hotkey again. The notice disappears automatically without restarting Clickey.
- `tauri dev` and the packaged `Clickey.app` are separate TCC identities on macOS. Working in development does not mean the installed app is already authorized.
- If the installed app can open the overlay but cannot move or click the mouse, move `Clickey.app` to `/Applications`, then re-authorize it in `System Settings > Privacy & Security > Accessibility`.
- If the activation hotkey also does not work, check `Input Monitoring` as well.
- `npm run tauri:build` automatically looks for signing certificates in this order: `Developer ID Application` -> `Apple Distribution` -> `Apple Development`; if none are found, it falls back to ad-hoc signing with `"-"`.
- On macOS, only `F1` through `F20` can currently be registered as global hotkeys; `F21` through `F24` are unavailable.

## 🧩 Architecture

- Core Engine (TypeScript): a pure state machine for key progression, region cropping, undo, direct execution, and nudging.
- Overlay Renderer (Svelte): renders the overlay only; it does not take focus or read keyboard input.
- Settings UI (Svelte): config editing, override JSON import/export, and the local Playground.
- Native Layer (Rust): global hotkeys, monitor information, mouse movement, and clicks.
- Desktop Shell (Tauri): windows, tray integration, config delivery, and frontend/native communication.

## 📦 Historical Reference

The `demo/` directory keeps earlier prototypes only for reviewing past interaction ideas and behavior comparisons. It does not define the current product. See `demo/clickey.md` when needed.

## 🤝 Development

If you are contributing code, use the repository code and the current default config as the source of truth. If another model or agent will continue the work, read `AGENTS.md` first.
