# Troubleshooting & Root-Cause Notes

本文档只沉淀**高价值、已验证根因的疑难问题复盘与无效方案记录**，用于避免后续改动踩回历史深坑。

> 编写约束：只记录现象、对照实测数据、根因与方案，**不得包含任何个人或本机标识信息**。

---

## 1. macOS 登录自启后平滑移动偏慢（已修复，v1.0.8）

- **现象**：通过 macOS 登录项（LaunchAgent）自启时，Overlay 完成定位后光标平滑移动明显偏慢；手动重启（Finder / `open`）后恢复正常，配置完全相同。
- **对照实测**（同一配置与路径）：

  | 启动方式 | 进程优先级        | 移动步数 | 移动总耗时 | 平均每步间隔 |
  | -------- | ----------------- | -------- | ---------- | ------------ |
  | 手动启动 | 前台（PRI 约 46） | 46 步    | 约 237 ms  | 约 5.2 ms    |
  | 登录自启 | 后台（PRI 约 20） | 31 步    | 约 867 ms  | 约 28.0 ms   |

  纯 `sleep(8ms) × 200`（理想 1600 ms）验证：前台约 1964 ms（~9.8 ms/次），launchd 后台约 5400–5800 ms（~27–29 ms/次）；调高前台 `nice` 至 19 仍约 9.7 ms/次，排除 `nice` 影响。

- **根因**：macOS 对 launchd 启动的登录项进程施加后台定时器合并，短 `thread::sleep` 被向上取整到约 28–30 ms；平滑移动按步调用短 sleep，误差被步数放大约 3.7 倍。
- **修复方案**（`src-tauri/src/lib.rs` → `move_mouse_to_target`）：
  - 改用 `Instant` + 忙等 pacing：沿用 `step_randomness` / `step_distance_boost` 计算每步计划时间点，按 `move_duration_ms` 预算缩放后用 `started.elapsed()` 忙等到点再投递，**不调用 `thread::sleep`**。
  - 代价是移动动画期间（默认 220 ms，受配置上限约束）短暂占用单核，后台 launchd 进程实测时间误差归零。
  - 因旧实现手动启动时受 sleep 开销影响实际耗时约 237 ms，修复后为保持原手感，默认 `moveDurationMs` 从 `120` 调整为 `220`。
- **已证伪/无效方案（勿重走）**：
  - 把短 sleep 合并为少量较长 sleep（如 `3×40 ms`）仍慢约 2.9 倍，后台进程 sleep 存在固定额外开销。
  - `core-graphics` 未封装 `CGEventSetTimestamp`，无法走时间戳方案。

---

## 2. macOS 快速连按激活热键导致 Overlay 卡死（已修复，v1.0.8）

- **现象**：极短时间连续两次按下激活热键，偶发遮罩不显示且应用短暂无响应。
- **根因**：`tauri_plugin_global_shortcut` 的 `register_multiple_internal` **在持有插件内部 `shortcuts` Mutex 时**调用 `run_main_thread!` 等待主线程；同时插件热键事件回调入口在主线程也需先获取同一把 `shortcuts` Mutex。后台线程正在注册、主线程又收到下一次热键事件时，双方互等死锁。仅将业务侧 `overlay_lifecycle` 锁移出注册调用无法解决该死锁。
- **关键机制**：Tauri 的 `run_on_main_thread` 在主线程调用时直接同步执行不排队，在后台线程调用时异步投递不等待。
- **修复方案**（`src-tauri/src/lib.rs` → `trigger_overlay` / `request_hide_overlay`）：
  1. 禁止从后台线程直接调用热键注册/注销 API；统一由后台线程通过 `app.run_on_main_thread` 投递闭包，待热键回调释放插件锁后在主线程执行注册/注销与窗口显示。
  2. 新增 `AppState.overlay_starting: AtomicBool` 拦截启动期重入，所有失败与取消路径必须清除该标志。
  3. 保留 `overlay_session_is_current()` 的 generation 校验，丢弃过期会话事件与定时器。

---

## 3. macOS 缩放分辨率外接显示器点击坐标偏移（已修复）

- **根因**：Tauri monitor 返回物理像素坐标，而 Enigo / CGEvent 鼠标接口在 macOS 上使用按 `scale_factor` 缩放后的 mouse-space 坐标；非原生缩放的外接屏直接传物理像素会产生偏移。
- **约定**：保持 Core Engine 与 Overlay 继续使用 Tauri monitor 物理像素坐标，在 Native 层执行点击/移动前，按命中的显示器 `scale_factor` 转换坐标系。
