# Troubleshooting & Root-Cause Notes

记录已验证根因的疑难复盘与已证伪方案，用于避免后续重构踩回历史深坑（不得包含个人或本机标识信息）。

## 1. macOS 登录自启后平滑移动偏慢（已修复，v1.0.8）

- **现象**：通过 macOS 登录项（LaunchAgent）自启时，光标平滑移动明显偏慢；手动重启后恢复正常。
- **实测对照**（同一配置与路径）：

  | 启动方式 | 进程优先级        | 移动步数 | 移动总耗时 | 平均每步间隔 |
  | -------- | ----------------- | -------- | ---------- | ------------ |
  | 手动启动 | 前台（PRI 约 46） | 46 步    | 约 237 ms  | 约 5.2 ms    |
  | 登录自启 | 后台（PRI 约 20） | 31 步    | 约 867 ms  | 约 28.0 ms   |

  纯 `sleep(8ms) × 200` 验证：前台 ~9.8 ms/次（调高 `nice` 至 19 仍 ~9.7 ms/次），launchd 后台 ~27–29 ms/次。

- **根因**：macOS 对 launchd 启动的登录项进程施加后台定时器合并，短 `thread::sleep` 被向上取整到 28–30 ms，误差按步数放大约 3.7 倍。
- **修复**（`src-tauri/src/lib.rs` → `move_mouse_to_target`）：改用 `Instant` 忙等 pacing，按 `move_duration_ms` 预算缩放每步计划时间点后用 `started.elapsed()` 到点投递、**不调用 `thread::sleep`**；为保持原手感，默认 `moveDurationMs` 由 `120` 调为 `220`。
- **已证伪方案（勿重走）**：
  - 合并为少量较长 sleep（如 `3×40 ms`）仍慢约 2.9 倍。
  - `core-graphics` 未封装 `CGEventSetTimestamp`，无法走时间戳方案。

## 2. macOS 快速连按激活热键导致 Overlay 卡死（已修复，v1.0.8）

- **现象**：极短时间连按两次激活热键，偶发遮罩不显示且应用短暂无响应。
- **根因**：`tauri_plugin_global_shortcut` 的 `register_multiple_internal` **在持有内部 `shortcuts` Mutex 时**调用 `run_main_thread!` 等待主线程，而主线程热键回调也需先获取同一把锁，后台注册与主线程事件互等死锁（仅把业务侧 `overlay_lifecycle` 锁移出无法解决）。
- **关键机制**：Tauri `run_on_main_thread` 在主线程同步执行、在后台线程异步投递不等待。
- **修复**（`src-tauri/src/lib.rs` → `trigger_overlay` / `request_hide_overlay`）：
  1. 禁止从后台线程直接调热键注册/注销，统一由后台线程经 `app.run_on_main_thread` 异步投递，待热键回调释放插件锁后在主线程执行。
  2. 用 `AppState.overlay_starting: AtomicBool` 拦截启动期重入（所有失败/取消路径必清标志），保留 `overlay_session_is_current()` generation 校验丢弃过期事件。

## 3. macOS 缩放分辨率外接显示器点击坐标偏移（已修复）

- **根因**：Tauri monitor 返回物理像素坐标，而 macOS Enigo / CGEvent 接口使用按 `scale_factor` 缩放后的 mouse-space 坐标。
- **约定**：Core 与 Overlay 保持物理像素坐标，Native 在移动/点击前按命中的显示器 `scale_factor` 转换坐标系。

## 4. Linux GNOME Wayland 聚焦输入框时网格按键落入输入框（已修复，v1.0.11）

- **现象**：聚焦输入框且 IBus 中文输入法激活时，唤出遮罩后输入网格字符直接落入输入框；切纯英文布局恢复正常。
- **根因**：旧实现在会话期用 `grab_accelerator()` 抓无修饰单键且维持原输入框 Wayland `text-input` 聚焦；Mutter `meta_display_handle_event()` 先于 `meta_keybindings_process_event()` 调用 `clutter_input_focus_filter_event()`，按键被 IBus 异步消费后不再回流到 keybinding。
- **修复**（`linux/gnome-shell/clickey@xhugoliu/extension.js`、`src-tauri/src/lib.rs`）：
  1. 非激活态保留 `grab_accelerator` 监听激活键；会话期改为隐藏 actor + `Main.pushModal(..., { actionMode: Shell.ActionMode.NONE })` 模态消费按键（忽略 CapsLock / NumLock 修饰位，支持再次按激活键取消与微调键自动重复）。
  2. 因 `Main.pushModal` 会通过 `global.stage.grab()` 接管指针，Rust 执行点击或拖动终点前先调用 `HideOverlay` 触发 `Main.popModal()` 并等待 `WAYLAND_POINTER_SETTLE_MS` 后再发合成指针事件。
