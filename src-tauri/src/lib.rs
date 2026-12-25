mod config;
mod pointer;

#[cfg(target_os = "linux")]
mod gnome_shell;
#[cfg(target_os = "linux")]
mod linux_shortcut;

use config::{default_config, AppConfig, ClickAction, ControlHotkeys, Layer, MouseConfig};
use pointer::{Button, Modifier, Pointer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{
    image::Image,
    menu::Menu,
    menu::MenuItem,
    tray::{
        MouseButton as TrayMouseButton, MouseButtonState as TrayMouseButtonState, TrayIconBuilder,
        TrayIconEvent,
    },
    Wry,
};
use tauri::{AppHandle, Emitter, EventTarget, Manager, State, WebviewUrl, WebviewWindowBuilder};

#[cfg(not(target_os = "linux"))]
use tauri::{Position, Size};

#[cfg(target_os = "macos")]
use tauri::{LogicalPosition, LogicalSize};

#[cfg(target_os = "linux")]
use linux_shortcut::{Code, Shortcut};
use std::sync::atomic::AtomicBool;
#[cfg(not(target_os = "linux"))]
use std::sync::Arc;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
use tauri::{PhysicalPosition, PhysicalSize};
use tauri_plugin_autostart::ManagerExt as AutoLaunchExt;
#[cfg(not(target_os = "linux"))]
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
use tauri::ActivationPolicy;

#[cfg(target_os = "macos")]
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

#[cfg(target_os = "macos")]
#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Region {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Point {
    x: f64,
    y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OverlayDragPayload {
    start_point: Point,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayActivatePayload {
    region: Region,
    config: AppConfig,
    click_action: ClickAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    drag: Option<OverlayDragPayload>,
    #[cfg(target_os = "linux")]
    viewport: OverlayViewport,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayViewport {
    frame_id: u64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct OverlayPresentation {
    frame_id: u64,
    viewport: Option<OverlayViewport>,
    renderer_ready: bool,
    pending_activation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeClickPayload {
    x: f64,
    y: f64,
    button: ClickAction,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NativeClickResult {
    continue_overlay: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NativeKeyPayload {
    key: String,
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackendErrorPayload {
    code: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayActionPayload {
    click_action: ClickAction,
}

#[cfg(not(target_os = "linux"))]
#[derive(Debug, Clone)]
struct NudgeRepeat {
    key: String,
    stop: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
struct DragSession {
    start_point: Point,
    #[cfg(target_os = "linux")]
    start_monitor_index: usize,
}

#[derive(Debug, Default, Clone)]
struct ActivationHotkeyIds {
    trigger: Option<u32>,
}

impl ActivationHotkeyIds {
    fn from_config(config: &AppConfig) -> Self {
        Self {
            trigger: parse_hotkey_id(&config.hotkeys.activation.trigger),
        }
    }

    fn is_trigger_id(&self, id: u32) -> bool {
        self.trigger == Some(id)
    }
}

struct AppState {
    config: Mutex<AppConfig>,
    activation_ids: Mutex<ActivationHotkeyIds>,
    #[cfg(not(target_os = "linux"))]
    activation_shortcuts: Mutex<Vec<Shortcut>>,
    #[cfg(not(target_os = "linux"))]
    activation_pressed: AtomicBool,
    #[cfg(not(target_os = "linux"))]
    overlay_shortcuts: Mutex<Vec<Shortcut>>,
    overlay_key_map: Mutex<HashMap<u32, String>>,
    overlay_active: Mutex<bool>,
    overlay_generation: AtomicU64,
    #[cfg(target_os = "linux")]
    overlay_presentation: Mutex<OverlayPresentation>,
    /// 遮罩正在启动（后台线程注册热键中）。防止快速连按时重复进入启动流程，
    /// 避免“主线程热键回调等锁 / 后台线程等主线程注册”的互等死锁。
    overlay_starting: AtomicBool,
    #[cfg(target_os = "macos")]
    secure_input_hint_id: AtomicU64,
    overlay_lifecycle: Mutex<()>,
    overlay_click_action: Mutex<Option<ClickAction>>,
    drag_session: Mutex<Option<DragSession>>,
    monitor_index: Mutex<usize>,
    #[cfg(not(target_os = "linux"))]
    nudge_repeat: Mutex<Option<NudgeRepeat>>,
    #[cfg(target_os = "macos")]
    last_accessibility_hint_at: Mutex<Option<SystemTime>>,
    pending_backend_error: Mutex<Option<String>>,
    paused: Mutex<bool>,
    tray_menu_items: Mutex<Option<TrayMenuItems>>,
}

type AppMenuItem = MenuItem<Wry>;

#[derive(Clone)]
struct TrayMenuItems {
    settings: AppMenuItem,
    toggle_runtime: AppMenuItem,
    quit: AppMenuItem,
}

#[derive(Clone, Copy)]
enum LocaleCode {
    ZhCn,
    EnUs,
}

#[derive(Clone, Copy)]
enum LocalePreference {
    System,
    ZhCn,
    EnUs,
}

struct TrayTexts {
    settings: &'static str,
    pause: &'static str,
    start: &'static str,
    quit: &'static str,
}

const OVERRIDE_FILE_NAME: &str = "settings.override.json";
#[cfg(not(target_os = "linux"))]
const NUDGE_REPEAT_DELAY_MS: u64 = 250;
#[cfg(not(target_os = "linux"))]
const NUDGE_REPEAT_INTERVAL_MS: u64 = 40;
#[cfg(target_os = "macos")]
const ACCESSIBILITY_HINT_THROTTLE_SECS: u64 = 2;
#[cfg(target_os = "macos")]
const SECURE_INPUT_HINT_DURATION: Duration = Duration::from_secs(4);
const DOUBLE_CLICK_GAP_MS: u64 = 72;
#[cfg(target_os = "linux")]
const WAYLAND_POINTER_SETTLE_MS: u64 = 32;
const TRAY_ICON_ID: &str = "main";
const TRAY_MENU_SETTINGS_ID: &str = "tray-settings";
const TRAY_MENU_TOGGLE_ID: &str = "tray-toggle-runtime";
const TRAY_MENU_QUIT_ID: &str = "tray-quit";
const TRAY_ICON_ACTIVE_PNG: &[u8] = include_bytes!("../icons/tray-active.png");
const TRAY_ICON_PAUSED_PNG: &[u8] = include_bytes!("../icons/tray-paused.png");
const AUTOSTART_ARG: &str = "--autostart";
const SETTINGS_WINDOW_TITLE: &str = "Clickey";
const SETTINGS_WINDOW_WIDTH: f64 = 960.0;
const SETTINGS_WINDOW_HEIGHT: f64 = 720.0;
const OVERLAY_IDLE_WINDOW_SIZE: f64 = 16.0;

const ERR_CONFIG_DIR_UNAVAILABLE: &str = "ERR_CONFIG_DIR_UNAVAILABLE";
#[cfg(target_os = "linux")]
const ERR_UPDATE_CHECK_FAILED: &str = "ERR_UPDATE_CHECK_FAILED";
#[cfg(not(target_os = "linux"))]
const ERR_UPDATE_UNSUPPORTED: &str = "ERR_UPDATE_UNSUPPORTED";
const ERR_CONFIG_SERIALIZE_FAILED: &str = "ERR_CONFIG_SERIALIZE_FAILED";
const ERR_CONFIG_PERSIST_FAILED: &str = "ERR_CONFIG_PERSIST_FAILED";
const ERR_BACKEND_STATE_UNAVAILABLE: &str = "ERR_BACKEND_STATE_UNAVAILABLE";
const ERR_HOTKEY_REGISTER_FAILED: &str = "ERR_HOTKEY_REGISTER_FAILED";
const ERR_HOTKEY_MACOS_FUNCTION_KEY_UNSUPPORTED: &str = "ERR_HOTKEY_MACOS_FUNCTION_KEY_UNSUPPORTED";
const ERR_HOTKEY_INVALID_TRIGGER: &str = "ERR_HOTKEY_INVALID_TRIGGER";
const ERR_HOTKEY_INVALID_CANCEL: &str = "ERR_HOTKEY_INVALID_CANCEL";
const ERR_HOTKEY_INVALID_UNDO: &str = "ERR_HOTKEY_INVALID_UNDO";
const ERR_HOTKEY_INVALID_DIRECT_CLICK: &str = "ERR_HOTKEY_INVALID_DIRECT_CLICK";
const ERR_HOTKEY_INVALID_SWITCH_ACTION: &str = "ERR_HOTKEY_INVALID_SWITCH_ACTION";
const ERR_HOTKEY_INVALID_NEXT_MONITOR: &str = "ERR_HOTKEY_INVALID_NEXT_MONITOR";
const ERR_HOTKEY_INVALID_NUDGE_LEFT: &str = "ERR_HOTKEY_INVALID_NUDGE_LEFT";
const ERR_HOTKEY_INVALID_NUDGE_RIGHT: &str = "ERR_HOTKEY_INVALID_NUDGE_RIGHT";
const ERR_HOTKEY_INVALID_NUDGE_UP: &str = "ERR_HOTKEY_INVALID_NUDGE_UP";
const ERR_HOTKEY_INVALID_NUDGE_DOWN: &str = "ERR_HOTKEY_INVALID_NUDGE_DOWN";
const ERR_LAYERS_EMPTY: &str = "ERR_LAYERS_EMPTY";
const ERR_NUDGE_STEP_INVALID: &str = "ERR_NUDGE_STEP_INVALID";
const ERR_MOUSE_ACTION_CYCLE_EMPTY: &str = "ERR_MOUSE_ACTION_CYCLE_EMPTY";
const ERR_MOUSE_ACTION_CYCLE_DUPLICATE: &str = "ERR_MOUSE_ACTION_CYCLE_DUPLICATE";
const ERR_MOUSE_ACTION_UNSUPPORTED: &str = "ERR_MOUSE_ACTION_UNSUPPORTED";
const ERR_MOUSE_DISABLED_ACTION_DUPLICATE: &str = "ERR_MOUSE_DISABLED_ACTION_DUPLICATE";
const ERR_MOUSE_DISABLED_ACTION_UNSUPPORTED: &str = "ERR_MOUSE_DISABLED_ACTION_UNSUPPORTED";
const ERR_MOUSE_ACTION_ALL_DISABLED: &str = "ERR_MOUSE_ACTION_ALL_DISABLED";
const ERR_MOUSE_MOVE_DURATION_INVALID: &str = "ERR_MOUSE_MOVE_DURATION_INVALID";
const ERR_MOUSE_MOVE_STEP_INVALID: &str = "ERR_MOUSE_MOVE_STEP_INVALID";
const ERR_MOUSE_DURATION_RANDOMNESS_INVALID: &str = "ERR_MOUSE_DURATION_RANDOMNESS_INVALID";
const ERR_MOUSE_STEP_RANDOMNESS_INVALID: &str = "ERR_MOUSE_STEP_RANDOMNESS_INVALID";
const ERR_MOUSE_DISTANCE_BOOST_INVALID: &str = "ERR_MOUSE_DISTANCE_BOOST_INVALID";
const ERR_MOUSE_DURATION_DISTANCE_BOOST_INVALID: &str = "ERR_MOUSE_DURATION_DISTANCE_BOOST_INVALID";
const ERR_MOUSE_STEP_DISTANCE_BOOST_INVALID: &str = "ERR_MOUSE_STEP_DISTANCE_BOOST_INVALID";
const ERR_MOUSE_CURVE_ALONG_RATIO_INVALID: &str = "ERR_MOUSE_CURVE_ALONG_RATIO_INVALID";
const ERR_MOUSE_CURVE_SPREAD_RATIO_INVALID: &str = "ERR_MOUSE_CURVE_SPREAD_RATIO_INVALID";
const ERR_MOUSE_JITTER_RATIO_INVALID: &str = "ERR_MOUSE_JITTER_RATIO_INVALID";
const ERR_MOUSE_ADAPTIVE_STRIDE_BASE_INVALID: &str = "ERR_MOUSE_ADAPTIVE_STRIDE_BASE_INVALID";
const ERR_MOUSE_ADAPTIVE_STRIDE_DISTANCE_RATIO_INVALID: &str =
    "ERR_MOUSE_ADAPTIVE_STRIDE_DISTANCE_RATIO_INVALID";
const ERR_MOUSE_ADAPTIVE_STRIDE_MAX_INVALID: &str = "ERR_MOUSE_ADAPTIVE_STRIDE_MAX_INVALID";
const ERR_MOUSE_MAX_STEPS_INVALID: &str = "ERR_MOUSE_MAX_STEPS_INVALID";
const ERR_MOUSE_MAX_STEP_SLEEP_INVALID: &str = "ERR_MOUSE_MAX_STEP_SLEEP_INVALID";
const ERR_OVERLAY_LINE_WIDTH_INVALID: &str = "ERR_OVERLAY_LINE_WIDTH_INVALID";
const ERR_OVERLAY_FONT_SIZE_INVALID: &str = "ERR_OVERLAY_FONT_SIZE_INVALID";
const ERR_OVERLAY_LAYER_FONT_SIZE_INVALID: &str = "ERR_OVERLAY_LAYER_FONT_SIZE_INVALID";
const ERR_LAYER_GRID_INVALID: &str = "ERR_LAYER_GRID_INVALID";
const ERR_LAYER_STAGE0_GRID_INVALID: &str = "ERR_LAYER_STAGE0_GRID_INVALID";
const ERR_LAYER_STAGE1_GRID_INVALID: &str = "ERR_LAYER_STAGE1_GRID_INVALID";
const ERR_LAYER_KEYS_EXPECTED: &str = "ERR_LAYER_KEYS_EXPECTED";
const ERR_LAYER_STAGE0_KEYS_EXPECTED: &str = "ERR_LAYER_STAGE0_KEYS_EXPECTED";
const ERR_LAYER_STAGE1_KEYS_EXPECTED: &str = "ERR_LAYER_STAGE1_KEYS_EXPECTED";
const ERR_LAYER_KEYS_EMPTY: &str = "ERR_LAYER_KEYS_EMPTY";
const ERR_LAYER_STAGE0_KEYS_EMPTY: &str = "ERR_LAYER_STAGE0_KEYS_EMPTY";
const ERR_LAYER_STAGE1_KEYS_EMPTY: &str = "ERR_LAYER_STAGE1_KEYS_EMPTY";
const ERR_LAYER_KEYS_DUPLICATE: &str = "ERR_LAYER_KEYS_DUPLICATE";
const ERR_LAYER_STAGE0_KEYS_DUPLICATE: &str = "ERR_LAYER_STAGE0_KEYS_DUPLICATE";
const ERR_LAYER_STAGE1_KEYS_DUPLICATE: &str = "ERR_LAYER_STAGE1_KEYS_DUPLICATE";
const ERR_COMBO_AXIS_CONSTRAINT: &str = "ERR_COMBO_AXIS_CONSTRAINT";
const ERR_OVERRIDE_JSON_PARSE_FAILED: &str = "ERR_OVERRIDE_JSON_PARSE_FAILED";
const ERR_OVERRIDE_JSON_NOT_OBJECT: &str = "ERR_OVERRIDE_JSON_NOT_OBJECT";
const ERR_OVERRIDE_SCHEMA_INVALID: &str = "ERR_OVERRIDE_SCHEMA_INVALID";
const ERR_LAUNCH_ON_LOGIN_SYNC_FAILED: &str = "ERR_LAUNCH_ON_LOGIN_SYNC_FAILED";
const ERR_CLICK_ACTION_UNSUPPORTED: &str = "ERR_CLICK_ACTION_UNSUPPORTED";
const ERR_HOTKEY_CONFLICT: &str = "ERR_HOTKEY_CONFLICT";
const ERR_HOTKEY_LAYER_KEY_CONFLICT: &str = "ERR_HOTKEY_LAYER_KEY_CONFLICT";
#[cfg(target_os = "macos")]
const ERR_MAC_ACCESSIBILITY_REQUIRED: &str = "ERR_MAC_ACCESSIBILITY_REQUIRED";

fn error_code(code: &str) -> String {
    code.to_string()
}

fn error_with_layer(code: &str, layer_index: usize) -> String {
    format!("{code}:{layer_index}")
}

fn error_with_layer_expected(code: &str, layer_index: usize, expected: usize) -> String {
    format!("{code}:{layer_index}:{expected}")
}

fn error_with_layer_keys(code: &str, layer_index: usize, keys: &[String]) -> String {
    format!("{code}:{layer_index}:{}", keys.join(" "))
}

fn error_with_hotkey_fields(code: &str, first: &str, second: &str) -> String {
    format!("{code}:{first}:{second}")
}

fn error_with_hotkey_layer_key(code: &str, field: &str, layer_index: usize, key: &str) -> String {
    format!("{code}:{field}:{layer_index}:{key}")
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join(OVERRIDE_FILE_NAME))
        .map_err(|_| error_code(ERR_CONFIG_DIR_UNAVAILABLE))
}

fn diff_value(default: &Value, current: &Value) -> Option<Value> {
    if default == current {
        return None;
    }

    match (default, current) {
        (Value::Object(default_map), Value::Object(current_map)) => {
            let mut out = Map::new();
            for (key, current_value) in current_map {
                if let Some(default_value) = default_map.get(key) {
                    if let Some(next) = diff_value(default_value, current_value) {
                        out.insert(key.clone(), next);
                    }
                } else {
                    out.insert(key.clone(), current_value.clone());
                }
            }
            if out.is_empty() {
                None
            } else {
                Some(Value::Object(out))
            }
        }
        _ => Some(current.clone()),
    }
}

fn merge_value(default: &Value, overrides: &Value) -> Value {
    match (default, overrides) {
        (Value::Object(default_map), Value::Object(override_map)) => {
            let mut out = default_map.clone();
            for (key, override_value) in override_map {
                let merged = if let Some(default_value) = out.get(key) {
                    merge_value(default_value, override_value)
                } else {
                    override_value.clone()
                };
                out.insert(key.clone(), merged);
            }
            Value::Object(out)
        }
        (_, override_leaf) => override_leaf.clone(),
    }
}

fn build_overrides(config: &AppConfig) -> Result<Value, String> {
    let default_value = serde_json::to_value(default_config())
        .map_err(|_| error_code(ERR_CONFIG_SERIALIZE_FAILED))?;
    let current_value =
        serde_json::to_value(config).map_err(|_| error_code(ERR_CONFIG_SERIALIZE_FAILED))?;
    Ok(diff_value(&default_value, &current_value).unwrap_or_else(|| Value::Object(Map::new())))
}

fn resolve_config_from_overrides(overrides: &Value) -> Result<AppConfig, String> {
    let default_value = serde_json::to_value(default_config())
        .map_err(|_| error_code(ERR_CONFIG_SERIALIZE_FAILED))?;
    let resolved = merge_value(&default_value, overrides);
    let config: AppConfig =
        serde_json::from_value(resolved).map_err(|_| error_code(ERR_OVERRIDE_SCHEMA_INVALID))?;
    validate_config(&config)?;
    Ok(config)
}

fn load_config(app: &AppHandle) -> (AppConfig, bool) {
    let path = match config_path(app) {
        Ok(path) => path,
        Err(err) => {
            println!("[config] failed to resolve path: {}", err);
            return (default_config(), true);
        }
    };

    match fs::read_to_string(&path) {
        Ok(contents) => match serde_json::from_str::<Value>(&contents) {
            Ok(overrides) => {
                if !overrides.is_object() {
                    println!("[config] override file must be a JSON object, using default");
                    return (default_config(), true);
                }
                match resolve_config_from_overrides(&overrides) {
                    Ok(config) => (config, false),
                    Err(err) => {
                        println!("[config] invalid override file, using default: {}", err);
                        (default_config(), true)
                    }
                }
            }
            Err(err) => {
                println!("[config] invalid override file, using default: {}", err);
                (default_config(), true)
            }
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => (default_config(), false),
        Err(err) => {
            println!(
                "[config] failed to read override file, using default: {}",
                err
            );
            (default_config(), true)
        }
    }
}

fn persist_config(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let path = config_path(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| error_code(ERR_CONFIG_PERSIST_FAILED))?;
    }
    let overrides = build_overrides(config)?;
    let payload = serde_json::to_string_pretty(&overrides)
        .map_err(|_| error_code(ERR_CONFIG_SERIALIZE_FAILED))?;
    fs::write(&path, payload).map_err(|_| error_code(ERR_CONFIG_PERSIST_FAILED))
}

fn set_state_config(state: &AppState, config: AppConfig) -> Result<(), String> {
    {
        let mut config_guard = state
            .config
            .lock()
            .map_err(|_| error_code(ERR_BACKEND_STATE_UNAVAILABLE))?;
        *config_guard = config.clone();
    }
    {
        let mut ids_guard = state
            .activation_ids
            .lock()
            .map_err(|_| error_code(ERR_BACKEND_STATE_UNAVAILABLE))?;
        *ids_guard = ActivationHotkeyIds::from_config(&config);
    }
    Ok(())
}

fn is_autostart_launch() -> bool {
    std::env::args().any(|arg| arg == AUTOSTART_ARG)
}

fn sync_launch_on_login(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let autolaunch = app.autolaunch();
    let is_enabled = autolaunch
        .is_enabled()
        .map_err(|_| error_code(ERR_LAUNCH_ON_LOGIN_SYNC_FAILED))?;

    if config.app.launch_on_login.enabled {
        if !is_enabled {
            autolaunch
                .enable()
                .map_err(|_| error_code(ERR_LAUNCH_ON_LOGIN_SYNC_FAILED))?;
        }
    } else if is_enabled {
        autolaunch
            .disable()
            .map_err(|_| error_code(ERR_LAUNCH_ON_LOGIN_SYNC_FAILED))?;
    }

    Ok(())
}

fn get_state_config(state: &AppState) -> Result<AppConfig, String> {
    state
        .config
        .lock()
        .map(|guard| guard.clone())
        .map_err(|_| error_code(ERR_BACKEND_STATE_UNAVAILABLE))
}

fn parse_locale_preference(value: &str) -> Option<LocalePreference> {
    match value {
        "system" => Some(LocalePreference::System),
        "zh-CN" => Some(LocalePreference::ZhCn),
        "en-US" => Some(LocalePreference::EnUs),
        _ => None,
    }
}

fn normalize_locale_preference(value: &str) -> LocalePreference {
    parse_locale_preference(value).unwrap_or(LocalePreference::System)
}

fn locale_preference_value(preference: LocalePreference) -> &'static str {
    match preference {
        LocalePreference::System => "system",
        LocalePreference::ZhCn => "zh-CN",
        LocalePreference::EnUs => "en-US",
    }
}

fn is_chinese_locale_tag(value: &str) -> bool {
    let normalized = value.trim().replace('_', "-").to_ascii_lowercase();
    normalized == "zh" || normalized.starts_with("zh-")
}

fn resolve_system_locale() -> LocaleCode {
    match sys_locale::get_locale() {
        Some(locale) if is_chinese_locale_tag(&locale) => LocaleCode::ZhCn,
        _ => LocaleCode::EnUs,
    }
}

fn tray_texts(locale: LocaleCode) -> TrayTexts {
    match locale {
        LocaleCode::ZhCn => TrayTexts {
            settings: "设置",
            pause: "暂停",
            start: "启动",
            quit: "退出",
        },
        LocaleCode::EnUs => TrayTexts {
            settings: "Settings",
            pause: "Pause",
            start: "Start",
            quit: "Quit",
        },
    }
}

fn is_paused(state: &AppState) -> bool {
    state.paused.lock().map(|guard| *guard).unwrap_or(false)
}

fn locale_from_config(config: &AppConfig) -> LocaleCode {
    match normalize_locale_preference(&config.app.locale) {
        LocalePreference::System => resolve_system_locale(),
        LocalePreference::ZhCn => LocaleCode::ZhCn,
        LocalePreference::EnUs => LocaleCode::EnUs,
    }
}

fn show_settings_from_tray(app: &AppHandle, _state: &AppState) {
    if let Some(window) = app.get_webview_window("settings") {
        let visible = window.is_visible().unwrap_or(false);
        let minimized = window.is_minimized().unwrap_or(false);
        if visible && !minimized {
            close_settings(app);
            return;
        }
    }

    show_settings(app);
}

#[cfg(target_os = "macos")]
fn set_settings_dock_visibility(app: &AppHandle, visible: bool) {
    let activation_policy = if visible {
        ActivationPolicy::Regular
    } else {
        ActivationPolicy::Accessory
    };

    if let Err(err) = app.set_activation_policy(activation_policy) {
        println!("[macos] failed to set activation policy: {}", err);
    }
    if let Err(err) = app.set_dock_visibility(visible) {
        println!("[macos] failed to set dock visibility: {}", err);
    }
}

#[cfg(not(target_os = "macos"))]
fn set_settings_dock_visibility(_app: &AppHandle, _visible: bool) {}

fn finish_settings_closed(app: &AppHandle) {
    set_settings_dock_visibility(app, false);
    #[cfg(target_os = "macos")]
    let _ = app.hide();
}

fn close_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("settings") {
        if window.close().is_err() {
            finish_settings_closed(app);
        }
    } else {
        finish_settings_closed(app);
    }
}

fn tray_icon_image(paused: bool) -> Option<Image<'static>> {
    let bytes = if paused {
        TRAY_ICON_PAUSED_PNG
    } else {
        TRAY_ICON_ACTIVE_PNG
    };

    match Image::from_bytes(bytes) {
        Ok(image) => Some(image.to_owned()),
        Err(err) => {
            println!("[tray] failed to decode tray icon: {}", err);
            None
        }
    }
}

fn refresh_tray(app: &AppHandle, state: &AppState) {
    let config = get_state_config(state).unwrap_or_else(|_| default_config());
    let texts = tray_texts(locale_from_config(&config));
    let paused = is_paused(state);

    #[cfg(target_os = "linux")]
    if gnome_shell::is_gnome_wayland() {
        if let Err(err) = gnome_shell::set_panel(
            app,
            texts.settings,
            if paused { texts.start } else { texts.pause },
            texts.quit,
            paused,
        ) {
            eprintln!("[tray] GNOME panel unavailable: {err}");
        }
        return;
    }

    if let Some(tray) = app.tray_by_id(TRAY_ICON_ID) {
        let _ = tray.set_visible(true);
        if let Some(icon) = tray_icon_image(paused) {
            let _ = tray.set_icon(Some(icon));
            #[cfg(target_os = "macos")]
            let _ = tray.set_icon_as_template(true);
        }
    }

    if let Ok(guard) = state.tray_menu_items.lock() {
        if let Some(items) = guard.as_ref() {
            let _ = items.settings.set_text(texts.settings);
            let _ = items.settings.set_enabled(true);
            let _ = items
                .toggle_runtime
                .set_text(if paused { texts.start } else { texts.pause });
            let _ = items.quit.set_text(texts.quit);
        }
    }
}

fn set_paused(app: &AppHandle, state: &AppState, paused: bool) -> Result<(), String> {
    let current = state
        .paused
        .lock()
        .map(|guard| *guard)
        .map_err(|_| error_code(ERR_BACKEND_STATE_UNAVAILABLE))?;
    if current == paused {
        return Ok(());
    }

    if paused {
        hide_overlay(app, state);
        unregister_activation_hotkeys(app, state)?;
    } else {
        let config = get_state_config(state)?;
        register_activation_hotkeys(app, state, &config)?;
    }

    state
        .paused
        .lock()
        .map(|mut guard| {
            *guard = paused;
        })
        .map_err(|_| error_code(ERR_BACKEND_STATE_UNAVAILABLE))?;

    refresh_tray(app, state);
    Ok(())
}

fn toggle_paused(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let next = !is_paused(state);
    set_paused(app, state, next)
}

#[cfg(target_os = "linux")]
fn handle_gnome_panel_action(app: &AppHandle, action: &str) {
    let state = app.state::<AppState>();
    match action {
        "settings" => show_settings_from_tray(app, state.inner()),
        "toggle" => {
            if let Err(err) = toggle_paused(app, state.inner()) {
                eprintln!("[tray] failed to toggle pause state: {err}");
            }
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

fn validate_keys(
    keys: &[String],
    expected_len: usize,
    layer_index: usize,
    stage: Option<u8>,
) -> Result<(), String> {
    if keys.len() != expected_len {
        return Err(match stage {
            Some(0) => {
                error_with_layer_expected(ERR_LAYER_STAGE0_KEYS_EXPECTED, layer_index, expected_len)
            }
            Some(1) => {
                error_with_layer_expected(ERR_LAYER_STAGE1_KEYS_EXPECTED, layer_index, expected_len)
            }
            _ => error_with_layer_expected(ERR_LAYER_KEYS_EXPECTED, layer_index, expected_len),
        });
    }
    if keys.iter().any(|key| key.trim().is_empty()) {
        return Err(match stage {
            Some(0) => error_with_layer(ERR_LAYER_STAGE0_KEYS_EMPTY, layer_index),
            Some(1) => error_with_layer(ERR_LAYER_STAGE1_KEYS_EMPTY, layer_index),
            _ => error_with_layer(ERR_LAYER_KEYS_EMPTY, layer_index),
        });
    }
    let duplicates = collect_duplicate_keys(keys);
    if !duplicates.is_empty() {
        return Err(match stage {
            Some(0) => {
                error_with_layer_keys(ERR_LAYER_STAGE0_KEYS_DUPLICATE, layer_index, &duplicates)
            }
            Some(1) => {
                error_with_layer_keys(ERR_LAYER_STAGE1_KEYS_DUPLICATE, layer_index, &duplicates)
            }
            _ => error_with_layer_keys(ERR_LAYER_KEYS_DUPLICATE, layer_index, &duplicates),
        });
    }
    Ok(())
}

fn validate_hotkey(value: &str, code: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Ok(());
    }
    let shortcut = parse_shortcut(value).ok_or_else(|| error_code(code))?;
    if cfg!(target_os = "macos")
        && matches!(shortcut.key, Code::F21 | Code::F22 | Code::F23 | Code::F24)
    {
        return Err(error_code(ERR_HOTKEY_MACOS_FUNCTION_KEY_UNSUPPORTED));
    }
    Ok(())
}

fn is_supported_overlay_click_action(action: &ClickAction) -> bool {
    matches!(
        action,
        ClickAction::Left
            | ClickAction::Right
            | ClickAction::Middle
            | ClickAction::MoveOnly
            | ClickAction::Drag
            | ClickAction::DoubleLeft
            | ClickAction::CtrlLeft
            | ClickAction::CmdLeft
            | ClickAction::ShiftLeft
    )
}

fn canonical_mouse_actions() -> Vec<ClickAction> {
    vec![
        ClickAction::Left,
        ClickAction::Right,
        ClickAction::Middle,
        ClickAction::MoveOnly,
        ClickAction::Drag,
        ClickAction::DoubleLeft,
        ClickAction::CtrlLeft,
        ClickAction::CmdLeft,
        ClickAction::ShiftLeft,
    ]
}

fn normalized_action_order(config: &AppConfig) -> Vec<ClickAction> {
    let mut seen = HashSet::new();
    let mut order = Vec::new();

    for action in &config.mouse.action_cycle {
        if !is_supported_overlay_click_action(action) {
            continue;
        }
        if seen.insert(action.clone()) {
            order.push(action.clone());
        }
    }

    for action in canonical_mouse_actions() {
        if seen.insert(action.clone()) {
            order.push(action);
        }
    }

    if order.is_empty() {
        return canonical_mouse_actions();
    }

    order
}

fn normalized_disabled_actions(config: &AppConfig) -> Vec<ClickAction> {
    let order = normalized_action_order(config);
    let order_set: HashSet<ClickAction> = order.iter().cloned().collect();
    let mut seen = HashSet::new();
    let mut disabled = Vec::new();

    for action in &config.mouse.disabled_actions {
        if !is_supported_overlay_click_action(action) || !order_set.contains(action) {
            continue;
        }
        if seen.insert(action.clone()) {
            disabled.push(action.clone());
        }
    }

    let raw_order: HashSet<ClickAction> = config
        .mouse
        .action_cycle
        .iter()
        .filter(|action| is_supported_overlay_click_action(action))
        .cloned()
        .collect();
    for action in &order {
        if !raw_order.contains(action) && !seen.contains(action) {
            seen.insert(action.clone());
            disabled.push(action.clone());
        }
    }

    disabled
}

fn resolved_action_cycle(config: &AppConfig) -> Vec<ClickAction> {
    let order = normalized_action_order(config);
    let disabled: HashSet<ClickAction> = normalized_disabled_actions(config).into_iter().collect();
    let cycle: Vec<ClickAction> = order
        .into_iter()
        .filter(|action| !disabled.contains(action))
        .collect();

    if cycle.is_empty() {
        return vec![ClickAction::Left];
    }

    cycle
}

fn resolved_overlay_click_action(config: &AppConfig, current: Option<ClickAction>) -> ClickAction {
    let cycle = resolved_action_cycle(config);
    if let Some(action) = current {
        if cycle.contains(&action) {
            return action;
        }
    }
    cycle.into_iter().next().unwrap_or(ClickAction::Left)
}

fn next_cycle_action_in_order(current: ClickAction, cycle: &[ClickAction]) -> ClickAction {
    if cycle.is_empty() {
        return ClickAction::Left;
    }

    let current_index = cycle.iter().position(|candidate| *candidate == current);
    match current_index {
        Some(index) => cycle[(index + 1) % cycle.len()].clone(),
        None => cycle[0].clone(),
    }
}

fn normalize_runtime_key(value: &str) -> String {
    let lower = value.trim().to_ascii_lowercase();
    match lower.as_str() {
        "escape" | "esc" => "esc".to_string(),
        "backspace" => "backspace".to_string(),
        "space" | "spacebar" => "space".to_string(),
        "arrowleft" => "left".to_string(),
        "arrowright" => "right".to_string(),
        "arrowup" => "up".to_string(),
        "arrowdown" => "down".to_string(),
        _ => lower,
    }
}

fn display_runtime_key(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    normalize_runtime_key(trimmed)
}

fn key_identity(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(shortcut) = resolve_shortcut(trimmed) {
        return Some(format!("shortcut:{}", shortcut.id()));
    }
    Some(format!("key:{}", normalize_runtime_key(trimmed)))
}

fn collect_duplicate_keys(keys: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut duplicate_ids = HashSet::new();
    let mut duplicates = Vec::new();

    for key in keys {
        let Some(identity) = key_identity(key) else {
            continue;
        };

        if !seen.insert(identity.clone()) && duplicate_ids.insert(identity) {
            duplicates.push(display_runtime_key(key));
        }
    }

    duplicates
}

fn hotkey_entries(config: &AppConfig) -> Vec<(&'static str, &str)> {
    vec![
        ("trigger", config.hotkeys.activation.trigger.as_str()),
        (
            "switchAction",
            config.hotkeys.controls.switch_action.as_str(),
        ),
        ("cancel", config.hotkeys.controls.cancel.as_str()),
        ("undo", config.hotkeys.controls.undo.as_str()),
        ("directClick", config.hotkeys.controls.direct_click.as_str()),
        ("nextMonitor", config.hotkeys.controls.next_monitor.as_str()),
        ("nudgeLeft", config.hotkeys.controls.nudge_left.as_str()),
        ("nudgeRight", config.hotkeys.controls.nudge_right.as_str()),
        ("nudgeUp", config.hotkeys.controls.nudge_up.as_str()),
        ("nudgeDown", config.hotkeys.controls.nudge_down.as_str()),
    ]
}

fn collect_layer_key_entries(config: &AppConfig) -> Vec<(usize, String, String)> {
    let mut entries = Vec::new();

    for (layer_index, layer) in config.layers.iter().enumerate() {
        let iter: Box<dyn Iterator<Item = &String> + '_> = match layer {
            Layer::Single { keys, .. } => Box::new(keys.iter()),
            Layer::Combo { stage0, stage1 } => {
                Box::new(stage0.keys.iter().chain(stage1.keys.iter()))
            }
        };

        for key in iter {
            let Some(identity) = key_identity(key) else {
                continue;
            };
            entries.push((layer_index, display_runtime_key(key), identity));
        }
    }

    entries
}

fn validate_config(config: &AppConfig) -> Result<(), String> {
    if config.layers.is_empty() {
        return Err(error_code(ERR_LAYERS_EMPTY));
    }

    validate_hotkey(
        &config.hotkeys.activation.trigger,
        ERR_HOTKEY_INVALID_TRIGGER,
    )?;
    validate_hotkey(&config.hotkeys.controls.cancel, ERR_HOTKEY_INVALID_CANCEL)?;
    validate_hotkey(&config.hotkeys.controls.undo, ERR_HOTKEY_INVALID_UNDO)?;
    validate_hotkey(
        &config.hotkeys.controls.direct_click,
        ERR_HOTKEY_INVALID_DIRECT_CLICK,
    )?;
    validate_hotkey(
        &config.hotkeys.controls.switch_action,
        ERR_HOTKEY_INVALID_SWITCH_ACTION,
    )?;
    validate_hotkey(
        &config.hotkeys.controls.next_monitor,
        ERR_HOTKEY_INVALID_NEXT_MONITOR,
    )?;
    validate_hotkey(
        &config.hotkeys.controls.nudge_left,
        ERR_HOTKEY_INVALID_NUDGE_LEFT,
    )?;
    validate_hotkey(
        &config.hotkeys.controls.nudge_right,
        ERR_HOTKEY_INVALID_NUDGE_RIGHT,
    )?;
    validate_hotkey(
        &config.hotkeys.controls.nudge_up,
        ERR_HOTKEY_INVALID_NUDGE_UP,
    )?;
    validate_hotkey(
        &config.hotkeys.controls.nudge_down,
        ERR_HOTKEY_INVALID_NUDGE_DOWN,
    )?;

    if config.nudge.step_px == 0 {
        return Err(error_code(ERR_NUDGE_STEP_INVALID));
    }
    if config.mouse.action_cycle.is_empty() {
        return Err(error_code(ERR_MOUSE_ACTION_CYCLE_EMPTY));
    }
    let mut seen_actions = HashSet::new();
    for action in &config.mouse.action_cycle {
        if !is_supported_overlay_click_action(action) {
            return Err(error_code(ERR_MOUSE_ACTION_UNSUPPORTED));
        }
        if !seen_actions.insert(action.clone()) {
            return Err(error_code(ERR_MOUSE_ACTION_CYCLE_DUPLICATE));
        }
    }
    let mut seen_disabled_actions = HashSet::new();
    for action in &config.mouse.disabled_actions {
        if !is_supported_overlay_click_action(action) {
            return Err(error_code(ERR_MOUSE_DISABLED_ACTION_UNSUPPORTED));
        }
        if !seen_disabled_actions.insert(action.clone()) {
            return Err(error_code(ERR_MOUSE_DISABLED_ACTION_DUPLICATE));
        }
    }
    let disabled_actions: HashSet<ClickAction> =
        normalized_disabled_actions(config).into_iter().collect();
    let enabled_count = normalized_action_order(config)
        .into_iter()
        .filter(|action| !disabled_actions.contains(action))
        .count();
    if enabled_count == 0 {
        return Err(error_code(ERR_MOUSE_ACTION_ALL_DISABLED));
    }
    if smooth_move_tuning_enabled(&config.mouse) {
        if config.mouse.move_duration_ms == 0 {
            return Err(error_code(ERR_MOUSE_MOVE_DURATION_INVALID));
        }
        if config.mouse.move_step_ms == 0 {
            return Err(error_code(ERR_MOUSE_MOVE_STEP_INVALID));
        }
        if !config.mouse.duration_randomness.is_finite()
            || config.mouse.duration_randomness < 0.0
            || config.mouse.duration_randomness >= 1.0
        {
            return Err(error_code(ERR_MOUSE_DURATION_RANDOMNESS_INVALID));
        }
        if !config.mouse.step_randomness.is_finite()
            || config.mouse.step_randomness < 0.0
            || config.mouse.step_randomness >= 1.0
        {
            return Err(error_code(ERR_MOUSE_STEP_RANDOMNESS_INVALID));
        }
        if !config.mouse.distance_boost_px.is_finite() || config.mouse.distance_boost_px <= 0.0 {
            return Err(error_code(ERR_MOUSE_DISTANCE_BOOST_INVALID));
        }
        if !config.mouse.duration_distance_boost.is_finite()
            || config.mouse.duration_distance_boost < 0.0
            || config.mouse.duration_distance_boost >= 1.0
        {
            return Err(error_code(ERR_MOUSE_DURATION_DISTANCE_BOOST_INVALID));
        }
        if !config.mouse.step_distance_boost.is_finite()
            || config.mouse.step_distance_boost < 0.0
            || config.mouse.step_distance_boost >= 1.0
        {
            return Err(error_code(ERR_MOUSE_STEP_DISTANCE_BOOST_INVALID));
        }
        if !config.mouse.curve_along_ratio.is_finite()
            || config.mouse.curve_along_ratio < 0.0
            || config.mouse.curve_along_ratio > 1.0
        {
            return Err(error_code(ERR_MOUSE_CURVE_ALONG_RATIO_INVALID));
        }
        if !config.mouse.curve_spread_ratio.is_finite()
            || config.mouse.curve_spread_ratio < 0.0
            || config.mouse.curve_spread_ratio > 1.0
        {
            return Err(error_code(ERR_MOUSE_CURVE_SPREAD_RATIO_INVALID));
        }
        if !config.mouse.jitter_ratio.is_finite()
            || config.mouse.jitter_ratio < 0.0
            || config.mouse.jitter_ratio > 0.2
        {
            return Err(error_code(ERR_MOUSE_JITTER_RATIO_INVALID));
        }
        if !config.mouse.adaptive_stride_base_px.is_finite()
            || config.mouse.adaptive_stride_base_px <= 0.0
        {
            return Err(error_code(ERR_MOUSE_ADAPTIVE_STRIDE_BASE_INVALID));
        }
        if !config.mouse.adaptive_stride_distance_ratio.is_finite()
            || config.mouse.adaptive_stride_distance_ratio < 0.0
        {
            return Err(error_code(ERR_MOUSE_ADAPTIVE_STRIDE_DISTANCE_RATIO_INVALID));
        }
        if !config.mouse.adaptive_stride_max_px.is_finite()
            || config.mouse.adaptive_stride_max_px < config.mouse.adaptive_stride_base_px
        {
            return Err(error_code(ERR_MOUSE_ADAPTIVE_STRIDE_MAX_INVALID));
        }
        if config.mouse.max_steps < 2 {
            return Err(error_code(ERR_MOUSE_MAX_STEPS_INVALID));
        }
        if config.mouse.max_step_sleep_ms == 0 {
            return Err(error_code(ERR_MOUSE_MAX_STEP_SLEEP_INVALID));
        }
    }

    if config.overlay.line_width_px == 0 {
        return Err(error_code(ERR_OVERLAY_LINE_WIDTH_INVALID));
    }
    if config.overlay.font.size_px == 0 {
        return Err(error_code(ERR_OVERLAY_FONT_SIZE_INVALID));
    }
    if config
        .overlay
        .font
        .layer_size_px
        .iter()
        .any(|value| *value == 0)
    {
        return Err(error_code(ERR_OVERLAY_LAYER_FONT_SIZE_INVALID));
    }

    for (layer_index, layer) in config.layers.iter().enumerate() {
        match layer {
            Layer::Single { rows, cols, keys } => {
                if *rows == 0 || *cols == 0 {
                    return Err(error_with_layer(ERR_LAYER_GRID_INVALID, layer_index));
                }
                let expected_len = (*rows as usize) * (*cols as usize);
                validate_keys(keys, expected_len, layer_index, None)?;
            }
            Layer::Combo { stage0, stage1 } => {
                if stage0.rows == 0 || stage0.cols == 0 {
                    return Err(error_with_layer(ERR_LAYER_STAGE0_GRID_INVALID, layer_index));
                }
                if stage1.rows == 0 || stage1.cols == 0 {
                    return Err(error_with_layer(ERR_LAYER_STAGE1_GRID_INVALID, layer_index));
                }
                if stage0.rows != 1 {
                    return Err(error_with_layer(ERR_COMBO_AXIS_CONSTRAINT, layer_index));
                }
                if stage1.cols != 1 {
                    return Err(error_with_layer(ERR_COMBO_AXIS_CONSTRAINT, layer_index));
                }
                let expected0 = (stage0.rows as usize) * (stage0.cols as usize);
                validate_keys(&stage0.keys, expected0, layer_index, Some(0))?;
                let expected1 = (stage1.rows as usize) * (stage1.cols as usize);
                validate_keys(&stage1.keys, expected1, layer_index, Some(1))?;
            }
        }
    }

    let hotkeys = hotkey_entries(config);
    let mut seen_hotkeys: HashMap<String, &'static str> = HashMap::new();
    for (field, value) in &hotkeys {
        let Some(identity) = key_identity(value) else {
            continue;
        };
        if let Some(previous) = seen_hotkeys.insert(identity, field) {
            return Err(error_with_hotkey_fields(
                ERR_HOTKEY_CONFLICT,
                previous,
                field,
            ));
        }
    }

    let layer_key_entries = collect_layer_key_entries(config);
    for (field, value) in hotkeys {
        let Some(identity) = key_identity(value) else {
            continue;
        };
        if let Some((layer_index, key_display, _)) = layer_key_entries
            .iter()
            .find(|(_, _, layer_identity)| *layer_identity == identity)
        {
            return Err(error_with_hotkey_layer_key(
                ERR_HOTKEY_LAYER_KEY_CONFLICT,
                field,
                *layer_index,
                key_display,
            ));
        }
    }

    Ok(())
}

fn apply_runtime_config(
    app: &AppHandle,
    state: &AppState,
    mut config: AppConfig,
) -> Result<AppConfig, String> {
    config.app.locale =
        locale_preference_value(normalize_locale_preference(&config.app.locale)).to_string();
    validate_config(&config)?;
    sync_launch_on_login(app, &config)?;
    set_state_config(state, config.clone())?;
    let paused = is_paused(state);
    if paused {
        unregister_activation_hotkeys(app, state)?;
    } else {
        register_activation_hotkeys(app, state, &config)?;
    }
    let overlay_active = state
        .overlay_active
        .lock()
        .map(|guard| *guard)
        .unwrap_or(false);
    if overlay_active && !paused && overlay_session_is_active(state) {
        // 与 trigger_overlay 保持一致：不在持有 overlay_lifecycle 锁时调用热键注册，
        // 避免注册 API 等待主线程时与主线程回调互等。
        register_overlay_hotkeys(app, state, &config)?;
    } else if overlay_active {
        hide_overlay(app, state);
    }
    persist_config(app, &config)?;
    refresh_tray(app, state);
    Ok(config)
}

#[tauri::command]
fn apply_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<(), String> {
    println!("[config] apply_config called");
    apply_runtime_config(&app, state.inner(), config)?;
    Ok(())
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    get_state_config(state.inner())
}

#[tauri::command]
fn take_pending_backend_error(state: State<'_, AppState>) -> Option<String> {
    state
        .pending_backend_error
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

#[tauri::command]
fn reset_config(app: AppHandle, state: State<'_, AppState>) -> Result<AppConfig, String> {
    apply_runtime_config(&app, state.inner(), default_config())
}

#[tauri::command]
fn set_locale(app: AppHandle, state: State<'_, AppState>, locale: String) -> Result<(), String> {
    let mut config = get_state_config(state.inner())?;
    config.app.locale = locale_preference_value(normalize_locale_preference(&locale)).to_string();
    set_state_config(state.inner(), config.clone())?;
    persist_config(&app, &config)?;
    refresh_tray(&app, state.inner());
    Ok(())
}

#[tauri::command]
fn get_config_dir(app: AppHandle) -> Result<String, String> {
    let path = config_path(&app)?;
    let dir = path
        .parent()
        .ok_or_else(|| error_code(ERR_CONFIG_DIR_UNAVAILABLE))?;
    fs::create_dir_all(dir).map_err(|_| error_code(ERR_CONFIG_PERSIST_FAILED))?;
    Ok(dir.to_string_lossy().into_owned())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseUpdateInfo {
    latest_version: String,
    release_url: String,
}

#[cfg(target_os = "linux")]
fn parse_version_triplet(value: &str) -> Option<(u64, u64, u64)> {
    let headline = value.trim().trim_start_matches('v');
    let core = headline.split(['-', '+']).next().unwrap_or(headline);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[cfg(all(test, target_os = "linux"))]
mod update_version_tests {
    use super::parse_version_triplet;

    #[test]
    fn parses_stable_and_prefixed_versions() {
        assert_eq!(parse_version_triplet("1.0.8"), Some((1, 0, 8)));
        assert_eq!(parse_version_triplet("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version_triplet("1.2.3-beta.1"), Some((1, 2, 3)));
    }

    #[test]
    fn rejects_incomplete_versions() {
        assert_eq!(parse_version_triplet("1.2"), None);
        assert_eq!(parse_version_triplet("1.2.3.4"), None);
        assert_eq!(parse_version_triplet("latest"), None);
    }
}

/// Linux 没有官方 updater 可直接安装的 AppImage/deb 产物，这里只读取
/// GitHub Releases 上的 `latest.json` 判断是否有新版本，安装仍由用户手动完成。
#[tauri::command]
async fn check_release_update(app: AppHandle) -> Result<Option<ReleaseUpdateInfo>, String> {
    #[cfg(target_os = "linux")]
    {
        let latest_json_url =
            "https://github.com/xhugoliu/clickey/releases/latest/download/latest.json";
        let current_version = app.package_info().version.to_string();
        // 与 tauri-plugin-updater 一致：reqwest 只负责 HTTPS 传输，由 ring 提供
        // 加密实现，避免在 Fedora 构建机上额外编译 aws-lc。
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("Clickey-Update-Check")
            .build()
            .map_err(|_| error_code(ERR_UPDATE_CHECK_FAILED))?;
        let response = client
            .get(latest_json_url)
            .send()
            .await
            .map_err(|_| error_code(ERR_UPDATE_CHECK_FAILED))?;
        if !response.status().is_success() {
            return Err(error_code(ERR_UPDATE_CHECK_FAILED));
        }
        let payload: Value = response
            .json()
            .await
            .map_err(|_| error_code(ERR_UPDATE_CHECK_FAILED))?;
        let latest_version = payload
            .get("version")
            .and_then(Value::as_str)
            .map(|value| value.trim().trim_start_matches('v').to_string())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| error_code(ERR_UPDATE_CHECK_FAILED))?;
        let latest_triplet = parse_version_triplet(&latest_version);
        let is_newer = match (latest_triplet, parse_version_triplet(&current_version)) {
            (Some(latest), Some(current)) => latest > current,
            _ => latest_version != current_version.trim_start_matches('v'),
        };
        if !is_newer {
            return Ok(None);
        }
        // 只在版本号可解析时用它拼接 URL，避免把远端字符串原样带进链接。
        let latest_version = latest_triplet
            .map(|(major, minor, patch)| format!("{major}.{minor}.{patch}"))
            .unwrap_or(latest_version);
        Ok(Some(ReleaseUpdateInfo {
            release_url: format!(
                "https://github.com/xhugoliu/clickey/releases/tag/v{latest_version}"
            ),
            latest_version,
        }))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Err(error_code(ERR_UPDATE_UNSUPPORTED))
    }
}

#[tauri::command]
fn export_override_json(state: State<'_, AppState>) -> Result<String, String> {
    let config = get_state_config(state.inner())?;
    let overrides = build_overrides(&config)?;
    serde_json::to_string_pretty(&overrides).map_err(|_| error_code(ERR_CONFIG_SERIALIZE_FAILED))
}

#[tauri::command]
fn import_override_json(
    app: AppHandle,
    state: State<'_, AppState>,
    json: String,
) -> Result<AppConfig, String> {
    let overrides: Value =
        serde_json::from_str(&json).map_err(|_| error_code(ERR_OVERRIDE_JSON_PARSE_FAILED))?;
    if !overrides.is_object() {
        return Err(error_code(ERR_OVERRIDE_JSON_NOT_OBJECT));
    }
    let config = resolve_config_from_overrides(&overrides)?;
    apply_runtime_config(&app, state.inner(), config)
}

#[tauri::command]
fn native_click(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: NativeClickPayload,
) -> Result<NativeClickResult, String> {
    println!(
        "[native] click action={:?} requested_x={} requested_y={}",
        payload.button, payload.x, payload.y
    );
    ensure_mouse_control_ready(&app, state.inner())?;

    if payload.button == ClickAction::Drag {
        return handle_drag_click(&app, state.inner(), &payload);
    }

    #[cfg(target_os = "linux")]
    release_linux_overlay_for_pointer_action(&app, state.inner())?;
    let click_result = perform_click(&app, &payload);
    hide_overlay(&app, state.inner());
    click_result?;

    Ok(NativeClickResult {
        continue_overlay: false,
    })
}

#[tauri::command]
fn drag_session_back(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    restart_drag_session(&app, state.inner())
}

#[tauri::command]
fn close_overlay(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    hide_overlay(&app, state.inner());
    Ok(())
}

#[cfg(target_os = "linux")]
#[tauri::command]
fn overlay_renderer_ready(
    window: tauri::WebviewWindow<Wry>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if window.label() != "overlay" {
        return Err("Overlay renderer is unavailable".into());
    }
    let pending = {
        let mut presentation = state
            .overlay_presentation
            .lock()
            .map_err(|err| err.to_string())?;
        presentation.renderer_ready = true;
        std::mem::take(&mut presentation.pending_activation)
    };
    if pending && !is_paused(state.inner()) {
        trigger_overlay(window.app_handle());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[tauri::command]
fn present_overlay_frame(
    window: tauri::WebviewWindow<Wry>,
    state: State<'_, AppState>,
    frame_id: u64,
    png: String,
) -> Result<(), String> {
    use gio::glib::variant::ToVariant;

    if window.label() != "overlay" {
        return Err("Overlay renderer is unavailable".into());
    }
    if png.len() > 8 * 1024 * 1024 {
        return Err("Overlay image is too large".into());
    }

    let presentation = state
        .overlay_presentation
        .lock()
        .map_err(|err| err.to_string())?;
    let Some(viewport) = presentation
        .viewport
        .filter(|viewport| viewport.frame_id == frame_id)
    else {
        return Ok(());
    };
    if overlay_session_is_active(state.inner()) {
        let params = (png, viewport.x, viewport.y, viewport.width, viewport.height).to_variant();
        gnome_shell::call(window.app_handle(), "PresentOverlay", Some(&params))?;
    }
    Ok(())
}

fn is_activation_shortcut(state: &AppState, shortcut_id: u32) -> bool {
    state
        .activation_ids
        .lock()
        .is_ok_and(|ids| ids.is_trigger_id(shortcut_id))
}

#[cfg(not(target_os = "linux"))]
fn handle_shortcut_event(app: &AppHandle, shortcut_id: u32, shortcut_state: ShortcutState) {
    let state = app.state::<AppState>();
    let is_activation_trigger = is_activation_shortcut(state.inner(), shortcut_id);

    if shortcut_state == ShortcutState::Released {
        if is_activation_trigger {
            state.activation_pressed.store(false, Ordering::SeqCst);
            return;
        }

        let overlay_active = state
            .overlay_active
            .lock()
            .map(|guard| *guard)
            .unwrap_or(false);
        if !overlay_active {
            return;
        }

        let overlay_key = state
            .overlay_key_map
            .lock()
            .ok()
            .and_then(|map| map.get(&shortcut_id).cloned());

        if let Some(key) = overlay_key {
            let controls = current_control_hotkeys(state.inner());
            if is_nudge_key(&key, &controls) {
                stop_nudge_repeat(state.inner());
            }
        }
        return;
    }

    if shortcut_state == ShortcutState::Pressed {
        handle_shortcut_pressed(app, shortcut_id);
    }
}

fn handle_shortcut_pressed(app: &AppHandle, shortcut_id: u32) {
    let state = app.state::<AppState>();
    println!("[shortcut] pressed id={}", shortcut_id);

    if is_activation_shortcut(state.inner(), shortcut_id) {
        #[cfg(not(target_os = "linux"))]
        if state.activation_pressed.swap(true, Ordering::SeqCst) {
            return;
        }
        println!("[shortcut] activation trigger");
        let overlay_active = state
            .overlay_active
            .lock()
            .map(|guard| *guard)
            .unwrap_or(false);
        if overlay_active {
            println!("[shortcut] activation cancels active overlay");
            request_hide_overlay(app, state.inner());
        } else if state.overlay_starting.load(Ordering::SeqCst) {
            println!("[shortcut] activation already starting; ignoring");
        } else {
            trigger_overlay(app);
        }
        return;
    }

    let overlay_active = state
        .overlay_active
        .lock()
        .map(|guard| *guard)
        .unwrap_or(false);
    if !overlay_active {
        println!("[shortcut] overlay inactive; ignoring");
        return;
    }

    let overlay_key = state
        .overlay_key_map
        .lock()
        .ok()
        .and_then(|map| map.get(&shortcut_id).cloned());

    if let Some(key) = overlay_key {
        println!("[shortcut] overlay key={}", key);
        let controls = current_control_hotkeys(state.inner());
        if is_switch_action_key(&key, &controls.switch_action) {
            cycle_overlay_click_action(app, state.inner());
            return;
        }
        if is_next_monitor_key(&key, &controls.next_monitor) {
            switch_monitor(app);
            return;
        }
        #[cfg(not(target_os = "linux"))]
        if is_nudge_key(&key, &controls) && is_nudge_repeat_active(state.inner(), &key) {
            return;
        }
        let _ = app.emit_to(
            EventTarget::webview_window("overlay"),
            "native:key",
            NativeKeyPayload { key: key.clone() },
        );
        #[cfg(not(target_os = "linux"))]
        if is_nudge_key(&key, &controls) {
            start_nudge_repeat(app.clone(), state.inner(), key);
        }
    } else {
        println!("[shortcut] no overlay key mapping for id={}", shortcut_id);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    {
        if !gnome_shell::is_gnome_wayland() {
            eprintln!("Clickey requires a GNOME Wayland session on Linux.");
            std::process::exit(1);
        }
        std::env::set_var("GDK_BACKEND", "wayland");
    }

    let default_cfg = default_config();
    let _ = parse_shortcut_or_panic("trigger", &default_cfg.hotkeys.activation.trigger);
    let _ = parse_shortcut_or_panic("switchAction", &default_cfg.hotkeys.controls.switch_action);
    let _ = parse_shortcut_or_panic("nextMonitor", &default_cfg.hotkeys.controls.next_monitor);
    let _ = parse_shortcut_or_panic("nudgeLeft", &default_cfg.hotkeys.controls.nudge_left);
    let _ = parse_shortcut_or_panic("nudgeRight", &default_cfg.hotkeys.controls.nudge_right);
    let _ = parse_shortcut_or_panic("nudgeUp", &default_cfg.hotkeys.controls.nudge_up);
    let _ = parse_shortcut_or_panic("nudgeDown", &default_cfg.hotkeys.controls.nudge_down);
    let activation_ids = ActivationHotkeyIds::from_config(&default_cfg);

    #[cfg(target_os = "macos")]
    let autostart_plugin = tauri_plugin_autostart::Builder::new()
        .arg(AUTOSTART_ARG)
        .macos_launcher(tauri_plugin_autostart::MacosLauncher::LaunchAgent)
        .build();
    #[cfg(not(target_os = "macos"))]
    let autostart_plugin = tauri_plugin_autostart::Builder::new()
        .arg(AUTOSTART_ARG)
        .build();

    let mut builder = tauri::Builder::default();
    #[cfg(target_os = "linux")]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|arg| arg == AUTOSTART_ARG) {
                show_settings(app);
            }
        }));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let global_shortcut_plugin = tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                handle_shortcut_event(app, shortcut.id(), event.state);
            })
            .build();
        builder = builder.plugin(global_shortcut_plugin);
    }

    builder
        .on_window_event(|window, event| {
            if window.label() != "settings" {
                return;
            }

            if let tauri::WindowEvent::Destroyed = event {
                finish_settings_closed(window.app_handle());
            }
        })
        .manage(AppState {
            config: Mutex::new(default_cfg),
            activation_ids: Mutex::new(activation_ids),
            #[cfg(not(target_os = "linux"))]
            activation_shortcuts: Mutex::new(Vec::new()),
            #[cfg(not(target_os = "linux"))]
            activation_pressed: AtomicBool::new(false),
            #[cfg(not(target_os = "linux"))]
            overlay_shortcuts: Mutex::new(Vec::new()),
            overlay_key_map: Mutex::new(HashMap::new()),
            overlay_active: Mutex::new(false),
            overlay_generation: AtomicU64::new(0),
            #[cfg(target_os = "linux")]
            overlay_presentation: Mutex::new(OverlayPresentation::default()),
            overlay_starting: AtomicBool::new(false),
            #[cfg(target_os = "macos")]
            secure_input_hint_id: AtomicU64::new(0),
            overlay_lifecycle: Mutex::new(()),
            overlay_click_action: Mutex::new(None),
            drag_session: Mutex::new(None),
            monitor_index: Mutex::new(0),
            #[cfg(not(target_os = "linux"))]
            nudge_repeat: Mutex::new(None),
            #[cfg(target_os = "macos")]
            last_accessibility_hint_at: Mutex::new(None),
            pending_backend_error: Mutex::new(None),
            paused: Mutex::new(false),
            tray_menu_items: Mutex::new(None),
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(autostart_plugin)
        .invoke_handler(tauri::generate_handler![
            apply_config,
            get_config,
            take_pending_backend_error,
            reset_config,
            set_locale,
            get_config_dir,
            check_release_update,
            export_override_json,
            import_override_json,
            native_click,
            drag_session_back,
            close_overlay,
            #[cfg(target_os = "linux")]
            overlay_renderer_ready,
            #[cfg(target_os = "linux")]
            present_overlay_frame
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            #[cfg(target_os = "linux")]
            if gnome_shell::is_gnome_wayland() {
                if let Err(err) = gnome_shell::initialize(&handle) {
                    eprintln!("[gnome-shell] {err}");
                }
            }
            let launched_from_autostart = is_autostart_launch();
            create_overlay_window(&handle)?;
            let state = app.state::<AppState>();
            let (mut config, mut should_persist) = load_config(&handle);
            if let Err(err) = set_state_config(state.inner(), config.clone()) {
                println!("[config] failed to set state config: {}", err);
                config = default_config();
                let _ = set_state_config(state.inner(), config.clone());
                should_persist = true;
            }

            if let Err(err) =
                register_activation_hotkeys(&handle, app.state::<AppState>().inner(), &config)
            {
                println!("[hotkeys] activation register failed: {}", err);
                #[cfg(not(target_os = "linux"))]
                {
                    let fallback = default_config();
                    let _ = set_state_config(state.inner(), fallback.clone());
                    register_activation_hotkeys(&handle, state.inner(), &fallback)?;
                    config = fallback;
                    should_persist = true;
                }
            }
            if let Err(err) = sync_launch_on_login(&handle, &config) {
                println!("[startup] launch-on-login sync failed: {}", err);
            }
            if should_persist {
                let _ = persist_config(&handle, &config);
            }
            register_tray(&handle, state.inner())?;
            refresh_tray(&handle, state.inner());
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(ActivationPolicy::Accessory);
                app.set_dock_visibility(false);
                let _ = app.hide();
            }
            if config.app.settings_window.open_on_launch && !launched_from_autostart {
                show_settings(&handle);
            }
            println!("[startup] activation hotkeys registered");
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app_handle, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = _event
            {
                show_settings(_app_handle);
            }
        });
}

fn register_tray(app: &AppHandle, state: &AppState) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    if gnome_shell::is_gnome_wayland() {
        return Ok(());
    }

    let config = get_state_config(state).unwrap_or_else(|_| default_config());
    let locale = locale_from_config(&config);
    let texts = tray_texts(locale);
    let paused = is_paused(state);

    let settings_item = MenuItem::with_id(
        app,
        TRAY_MENU_SETTINGS_ID,
        texts.settings,
        true,
        None::<&str>,
    )?;
    let toggle_item = MenuItem::with_id(
        app,
        TRAY_MENU_TOGGLE_ID,
        if paused { texts.start } else { texts.pause },
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, TRAY_MENU_QUIT_ID, texts.quit, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings_item, &toggle_item, &quit_item])?;

    if let Ok(mut guard) = state.tray_menu_items.lock() {
        *guard = Some(TrayMenuItems {
            settings: settings_item.clone(),
            toggle_runtime: toggle_item.clone(),
            quit: quit_item.clone(),
        });
    }

    let mut builder = TrayIconBuilder::with_id(TRAY_ICON_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            TRAY_MENU_SETTINGS_ID => {
                let state = app.state::<AppState>();
                show_settings_from_tray(app, state.inner());
            }
            TRAY_MENU_TOGGLE_ID => {
                let state = app.state::<AppState>();
                if let Err(err) = toggle_paused(app, state.inner()) {
                    println!("[tray] failed to toggle pause state: {}", err);
                }
            }
            TRAY_MENU_QUIT_ID => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button,
                button_state,
                ..
            } = event
            {
                if button == TrayMouseButton::Left && button_state == TrayMouseButtonState::Up {
                    let app = tray.app_handle();
                    let state = app.state::<AppState>();
                    show_settings_from_tray(app, state.inner());
                }
            }
        });

    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_as_template(true);
    }

    if let Some(icon) = tray_icon_image(paused) {
        builder = builder.icon(icon);
    }

    let tray = builder.build(app)?;
    tray.set_visible(true)?;
    #[cfg(target_os = "macos")]
    let _ = tray.set_icon_as_template(true);
    Ok(())
}

fn show_settings(app: &AppHandle) {
    set_settings_dock_visibility(app, true);
    #[cfg(target_os = "macos")]
    let _ = app.show();

    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }

    if let Ok(window) = WebviewWindowBuilder::new(app, "settings", WebviewUrl::default())
        .title(SETTINGS_WINDOW_TITLE)
        .inner_size(SETTINGS_WINDOW_WIDTH, SETTINGS_WINDOW_HEIGHT)
        .visible(true)
        .build()
    {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    } else {
        finish_settings_closed(app);
    }
}

#[cfg(target_os = "macos")]
fn should_emit_accessibility_hint(state: &AppState) -> bool {
    let now = SystemTime::now();
    let mut guard = match state.last_accessibility_hint_at.lock() {
        Ok(guard) => guard,
        Err(_) => return true,
    };

    if let Some(last) = *guard {
        let elapsed = now.duration_since(last).unwrap_or_default();
        if elapsed < Duration::from_secs(ACCESSIBILITY_HINT_THROTTLE_SECS) {
            return false;
        }
    }

    *guard = Some(now);
    true
}

#[cfg(target_os = "macos")]
fn emit_settings_error(app: &AppHandle, code: &str) {
    let payload = BackendErrorPayload {
        code: error_code(code),
    };
    let _ = app.emit_to(
        EventTarget::webview_window("settings"),
        "backend:error",
        payload,
    );
}

#[cfg(target_os = "macos")]
fn open_macos_accessibility_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

#[cfg(target_os = "macos")]
fn ensure_mouse_control_ready(app: &AppHandle, state: &AppState) -> Result<(), String> {
    if unsafe { AXIsProcessTrusted() != 0 } {
        return Ok(());
    }

    let executable = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "<unknown>".to_string());
    println!(
        "[macos] accessibility permission missing; executable={}",
        executable
    );

    if should_emit_accessibility_hint(state) {
        let already_open = app.get_webview_window("settings").is_some();
        if !already_open {
            if let Ok(mut pending) = state.pending_backend_error.lock() {
                *pending = Some(error_code(ERR_MAC_ACCESSIBILITY_REQUIRED));
            }
        }
        show_settings(app);
        open_macos_accessibility_settings();
        if already_open {
            emit_settings_error(app, ERR_MAC_ACCESSIBILITY_REQUIRED);
        }
    }

    Err(error_code(ERR_MAC_ACCESSIBILITY_REQUIRED))
}

#[cfg(not(target_os = "macos"))]
fn ensure_mouse_control_ready(_app: &AppHandle, _state: &AppState) -> Result<(), String> {
    Ok(())
}

fn create_overlay_window(app: &AppHandle) -> tauri::Result<()> {
    let overlay = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay".into()))
        .inner_size(OVERLAY_IDLE_WINDOW_SIZE, OVERLAY_IDLE_WINDOW_SIZE)
        .transparent(true)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .visible(false);

    // GNOME Shell presents frames from a permanently hidden WebView.
    #[cfg(target_os = "linux")]
    overlay.build()?;
    #[cfg(not(target_os = "linux"))]
    overlay.build()?.set_ignore_cursor_events(true)?;

    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn monitor_contains_point(monitor: &tauri::Monitor, x: i32, y: i32) -> bool {
    let pos = monitor.position();
    let size = monitor.size();
    let max_x = pos.x.saturating_add(size.width as i32);
    let max_y = pos.y.saturating_add(size.height as i32);
    x >= pos.x && x < max_x && y >= pos.y && y < max_y
}

#[cfg(target_os = "macos")]
fn monitor_logical_frame(monitor: &tauri::Monitor) -> (f64, f64, f64, f64) {
    let scale = monitor.scale_factor().max(1.0);
    let pos = monitor.position();
    let size = monitor.size();
    (
        pos.x as f64 / scale,
        pos.y as f64 / scale,
        size.width as f64 / scale,
        size.height as f64 / scale,
    )
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn monitor_matching_region<'a>(
    monitors: &'a [tauri::Monitor],
    region: &Region,
) -> Option<&'a tauri::Monitor> {
    let region_x = region.x.round() as i32;
    let region_y = region.y.round() as i32;
    let region_width = region.width.round().max(1.0) as u32;
    let region_height = region.height.round().max(1.0) as u32;

    monitors.iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        pos.x == region_x
            && pos.y == region_y
            && size.width == region_width
            && size.height == region_height
    })
}

#[cfg(target_os = "macos")]
fn monitor_contains_logical_point(monitor: &tauri::Monitor, x: f64, y: f64) -> bool {
    let (origin_x, origin_y, width, height) = monitor_logical_frame(monitor);
    x >= origin_x && x < origin_x + width && y >= origin_y && y < origin_y + height
}

#[cfg(target_os = "macos")]
fn current_overlay_monitor<'a>(
    app: &AppHandle,
    monitors: &'a [tauri::Monitor],
) -> Option<&'a tauri::Monitor> {
    if monitors.is_empty() {
        return None;
    }

    let state = app.state::<AppState>();
    let index = state
        .monitor_index
        .lock()
        .ok()
        .map(|guard| (*guard).min(monitors.len().saturating_sub(1)))?;
    monitors.get(index)
}

#[cfg(target_os = "macos")]
fn macos_cursor_logical_position(app: &AppHandle) -> Option<(f64, f64)> {
    let cursor = app.cursor_position().ok()?;
    let primary_scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| monitor.scale_factor().max(1.0))
        .unwrap_or(1.0);
    Some((cursor.x / primary_scale, cursor.y / primary_scale))
}

#[cfg(target_os = "macos")]
fn macos_mouse_space_point(app: &AppHandle, x: f64, y: f64) -> (f64, f64) {
    let monitors = available_monitors(app);
    if let Some(monitor) = current_overlay_monitor(app, &monitors) {
        let scale = monitor.scale_factor().max(1.0);
        let pos = monitor.position();
        let local_x = x - pos.x as f64;
        let local_y = y - pos.y as f64;
        let (logical_origin_x, logical_origin_y, _, _) = monitor_logical_frame(monitor);
        let logical_x = logical_origin_x + (local_x / scale);
        let logical_y = logical_origin_y + (local_y / scale);
        return (logical_x, logical_y);
    }

    (x, y)
}

#[cfg(not(target_os = "macos"))]
fn macos_mouse_space_point(_app: &AppHandle, x: f64, y: f64) -> (f64, f64) {
    (x, y)
}

#[cfg(target_os = "macos")]
fn apply_overlay_window_bounds(
    window: &tauri::WebviewWindow<Wry>,
    app: &AppHandle,
    region: &Region,
) {
    let scale = monitor_scale_factor_for_region(app, region);
    let target_pos = LogicalPosition::new(region.x / scale, region.y / scale);
    let target_size = LogicalSize::new(
        (region.width / scale).max(1.0),
        (region.height / scale).max(1.0),
    );

    let _ = window.set_position(Position::Logical(target_pos));
    let _ = window.set_size(Size::Logical(target_size));
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn apply_overlay_window_bounds(
    window: &tauri::WebviewWindow<Wry>,
    _app: &AppHandle,
    region: &Region,
) {
    let target_pos = PhysicalPosition::new(region.x as i32, region.y as i32);
    let target_size =
        PhysicalSize::new(region.width.max(1.0) as u32, region.height.max(1.0) as u32);

    let _ = window.set_position(Position::Physical(target_pos));
    let _ = window.set_size(Size::Physical(target_size));
}

#[cfg(target_os = "macos")]
fn correct_overlay_window_bounds_after_show(app: &AppHandle, region: Region) {
    if let Some(window) = app.get_webview_window("overlay") {
        apply_overlay_window_bounds(&window, app, &region);
    }

    let app_handle = app.clone();
    std::thread::spawn(move || {
        // The first show of a hidden Accessory window can be nudged by AppKit.
        // Retry once after the show turn so the overlay lands on the full monitor frame.
        std::thread::sleep(Duration::from_millis(32));
        if let Some(window) = app_handle.get_webview_window("overlay") {
            apply_overlay_window_bounds(&window, &app_handle, &region);
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn show_overlay_window(app: &AppHandle, region: &Region) {
    if let Some(window) = app.get_webview_window("overlay") {
        apply_overlay_window_bounds(&window, app, region);
        let _ = window.set_ignore_cursor_events(true);
        let _ = window.set_focusable(false);
        let _ = window.show();

        #[cfg(target_os = "macos")]
        correct_overlay_window_bounds_after_show(app, region.clone());

        #[cfg(target_os = "windows")]
        {
            let target_pos = PhysicalPosition::new(region.x as i32, region.y as i32);
            let target_size =
                PhysicalSize::new(region.width.max(1.0) as u32, region.height.max(1.0) as u32);

            // Align client area to the target region to avoid DWM offset on Windows.
            if let (Ok(outer_pos), Ok(inner_pos)) =
                (window.outer_position(), window.inner_position())
            {
                let delta_x = inner_pos.x - outer_pos.x;
                let delta_y = inner_pos.y - outer_pos.y;
                if delta_x != 0 || delta_y != 0 {
                    let adjusted =
                        PhysicalPosition::new(target_pos.x - delta_x, target_pos.y - delta_y);
                    let _ = window.set_position(Position::Physical(adjusted));
                    println!("[overlay] adjusted position by ({}, {})", delta_x, delta_y);
                }
            }

            if let (Ok(outer_size), Ok(inner_size)) = (window.outer_size(), window.inner_size()) {
                let border_w = outer_size.width as i32 - inner_size.width as i32;
                let border_h = outer_size.height as i32 - inner_size.height as i32;
                if border_w != 0 || border_h != 0 {
                    let adjusted_size = PhysicalSize::new(
                        (target_size.width as i32 + border_w).max(1) as u32,
                        (target_size.height as i32 + border_h).max(1) as u32,
                    );
                    let _ = window.set_size(Size::Physical(adjusted_size));
                    println!("[overlay] adjusted size by ({}, {})", border_w, border_h);
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn monitor_scale_factor_for_region(app: &AppHandle, region: &Region) -> f64 {
    let monitors = available_monitors(app);
    monitor_matching_region(&monitors, region)
        .map(|monitor| monitor.scale_factor().max(1.0))
        .unwrap_or(1.0)
}

fn available_monitors(app: &AppHandle) -> Vec<tauri::Monitor> {
    app.available_monitors().unwrap_or_default()
}

fn monitor_region(monitor: &tauri::Monitor) -> Region {
    let pos = monitor.position();
    let size = monitor.size();
    Region {
        x: pos.x as f64,
        y: pos.y as f64,
        width: size.width.max(1) as f64,
        height: size.height.max(1) as f64,
    }
}

fn primary_monitor_index(app: &AppHandle, monitors: &[tauri::Monitor]) -> usize {
    if let Ok(Some(primary)) = app.primary_monitor() {
        let primary_pos = primary.position();
        let primary_size = primary.size();
        if let Some((index, _)) = monitors.iter().enumerate().find(|(_, monitor)| {
            let pos = monitor.position();
            let size = monitor.size();
            pos.x == primary_pos.x
                && pos.y == primary_pos.y
                && size.width == primary_size.width
                && size.height == primary_size.height
        }) {
            return index;
        }
    }
    0
}

fn set_start_monitor_index(
    app: &AppHandle,
    state: &AppState,
    monitors: &[tauri::Monitor],
) -> usize {
    if monitors.is_empty() {
        return 0;
    }
    let index =
        cursor_monitor_index(app, monitors).unwrap_or_else(|| primary_monitor_index(app, monitors));
    if let Ok(mut guard) = state.monitor_index.lock() {
        *guard = index;
    }
    index
}

#[cfg(target_os = "macos")]
fn cursor_monitor_index(app: &AppHandle, monitors: &[tauri::Monitor]) -> Option<usize> {
    let (cursor_x, cursor_y) = macos_cursor_logical_position(app)?;
    monitors
        .iter()
        .enumerate()
        .find(|(_, monitor)| monitor_contains_logical_point(monitor, cursor_x, cursor_y))
        .map(|(index, _)| index)
}

#[cfg(target_os = "linux")]
use pointer::cursor_monitor_index;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn cursor_monitor_index(app: &AppHandle, monitors: &[tauri::Monitor]) -> Option<usize> {
    let cursor = app.cursor_position().ok()?;
    let x = cursor.x.round() as i32;
    let y = cursor.y.round() as i32;
    monitors
        .iter()
        .enumerate()
        .find(|(_, monitor)| monitor_contains_point(monitor, x, y))
        .map(|(index, _)| index)
}

fn next_monitor_region(app: &AppHandle, state: &AppState) -> Region {
    let monitors = available_monitors(app);
    if monitors.is_empty() {
        return compute_virtual_region(app);
    }

    let next_index = if let Ok(mut guard) = state.monitor_index.lock() {
        let next = (*guard + 1) % monitors.len();
        *guard = next;
        next
    } else {
        0
    };

    monitor_region(&monitors[next_index])
}

fn current_monitor_region(app: &AppHandle, state: &AppState) -> Region {
    let monitors = available_monitors(app);
    if monitors.is_empty() {
        return compute_virtual_region(app);
    }

    let index = selected_monitor_index(state).min(monitors.len() - 1);
    monitor_region(&monitors[index])
}

fn selected_monitor_index(state: &AppState) -> usize {
    state.monitor_index.lock().map(|guard| *guard).unwrap_or(0)
}

fn current_drag_payload(state: &AppState) -> Option<OverlayDragPayload> {
    state
        .drag_session
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned())
        .map(|session| OverlayDragPayload {
            start_point: session.start_point,
        })
}

fn clear_drag_session(state: &AppState) {
    if let Ok(mut guard) = state.drag_session.lock() {
        *guard = None;
    }
}

fn emit_overlay_activate(
    app: &AppHandle,
    state: &AppState,
    region: Region,
    config: AppConfig,
    action: ClickAction,
) {
    #[cfg(not(target_os = "linux"))]
    show_overlay_window(app, &region);

    let payload = OverlayActivatePayload {
        #[cfg(target_os = "linux")]
        viewport: {
            let monitors = available_monitors(app);
            let scale = monitor_matching_region(&monitors, &region)
                .map(|monitor| monitor.scale_factor().max(1.0))
                .unwrap_or(1.0);
            let mut presentation = state
                .overlay_presentation
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            presentation.frame_id += 1;
            let viewport = OverlayViewport {
                frame_id: presentation.frame_id,
                x: region.x / scale,
                y: region.y / scale,
                width: region.width / scale,
                height: region.height / scale,
                scale,
            };
            presentation.viewport = Some(viewport);
            viewport
        },
        region,
        config,
        click_action: action.clone(),
        drag: current_drag_payload(state),
    };
    let _ = app.emit_to(
        EventTarget::webview_window("overlay"),
        "overlay:activate",
        payload,
    );

    if let Ok(mut stored_action) = state.overlay_click_action.lock() {
        *stored_action = Some(action);
    };
}

fn switch_monitor(app: &AppHandle) {
    let state = app.state::<AppState>();
    let region = next_monitor_region(app, state.inner());
    let config = state
        .config
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| default_config());
    let action = state
        .overlay_click_action
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .map(|stored| resolved_overlay_click_action(&config, Some(stored)))
        .unwrap_or_else(|| resolved_overlay_click_action(&config, None));

    println!(
        "[overlay] switch monitor region=({}, {}, {}, {})",
        region.x, region.y, region.width, region.height
    );

    emit_overlay_activate(app, state.inner(), region, config, action);
}

#[cfg(target_os = "macos")]
fn show_secure_input_hint(app: &AppHandle, state: &AppState, region: &Region, locale: &str) {
    let hint_id = state.secure_input_hint_id.fetch_add(1, Ordering::SeqCst) + 1;
    let generation = state.overlay_generation.load(Ordering::SeqCst);
    let _ = app.emit_to(
        EventTarget::webview_window("overlay"),
        "overlay:secure-input",
        locale,
    );
    show_overlay_window(app, region);

    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SECURE_INPUT_HINT_DURATION);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let state = handle.state::<AppState>();
            // A new hint or grid session takes ownership of the window.
            if state.secure_input_hint_id.load(Ordering::SeqCst) != hint_id
                || state.overlay_generation.load(Ordering::SeqCst) != generation
            {
                return;
            }
            let _ = handle.emit_to(EventTarget::webview_window("overlay"), "overlay:hide", ());
            if let Some(window) = handle.get_webview_window("overlay") {
                let _ = window.hide();
            }
        });
    });
}

fn trigger_overlay(app: &AppHandle) {
    let state = app.state::<AppState>();

    #[cfg(target_os = "linux")]
    {
        let mut presentation = state
            .overlay_presentation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !presentation.renderer_ready {
            // Preserve the activation toggle while the hidden WebView finishes loading.
            presentation.pending_activation = !presentation.pending_activation;
            return;
        }
    }
    let config = state
        .config
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| default_config());
    let monitors = available_monitors(app);
    let index = set_start_monitor_index(app, state.inner(), &monitors);
    let region = if monitors.is_empty() {
        compute_virtual_region(app)
    } else {
        monitor_region(&monitors[index])
    };

    #[cfg(target_os = "macos")]
    if unsafe { IsSecureEventInputEnabled() != 0 } {
        show_secure_input_hint(app, state.inner(), &region, &config.app.locale);
        return;
    }

    if let Err(err) = ensure_mouse_control_ready(app, state.inner()) {
        println!("[overlay] activation blocked: {}", err);
        return;
    }
    clear_drag_session(state.inner());
    let action = resolved_overlay_click_action(&config, None);

    let generation = state.overlay_generation.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut active) = state.overlay_active.lock() {
        *active = true;
    }
    println!(
        "[overlay] show action={:?} region=({}, {}, {}, {})",
        action, region.x, region.y, region.width, region.height
    );

    let app_handle = app.clone();
    let config_for_keys = config.clone();
    let config_for_overlay = config.clone();
    let region_for_overlay = region.clone();
    let action_for_overlay = action.clone();
    state.overlay_starting.store(true, Ordering::SeqCst);
    // 后台线程只负责把工作投递回主线程，不调用 plugin 的热键注册 API：
    // register_multiple 内部持有 plugin 的 shortcuts 锁并等待主线程执行；若从后台线程
    // 调用，而主线程正处于热键回调（回调同样需要这把锁），就会互等死锁。
    // run_on_main_thread 从后台线程投递是异步的，不等待也不持有 plugin 锁。
    let register_app = app_handle.clone();
    let register_app_inner = register_app.clone();
    std::thread::spawn(move || {
        if let Err(err) = register_app.run_on_main_thread(move || {
            let overlay_state = register_app_inner.state::<AppState>();
            if !overlay_session_is_current(overlay_state.inner(), generation) {
                overlay_state
                    .overlay_starting
                    .store(false, Ordering::SeqCst);
                return;
            }
            if let Err(err) = register_overlay_hotkeys(
                &register_app_inner,
                overlay_state.inner(),
                &config_for_keys,
            ) {
                println!("[hotkeys] overlay register failed: {}", err);
                hide_overlay(&register_app_inner, overlay_state.inner());
                overlay_state
                    .overlay_starting
                    .store(false, Ordering::SeqCst);
                return;
            }
            if !overlay_session_is_current(overlay_state.inner(), generation) {
                let _ = unregister_overlay_hotkeys(&register_app_inner, overlay_state.inner());
                overlay_state
                    .overlay_starting
                    .store(false, Ordering::SeqCst);
                return;
            }
            emit_overlay_activate(
                &register_app_inner,
                overlay_state.inner(),
                region_for_overlay,
                config_for_overlay,
                action_for_overlay,
            );
            println!("[overlay] shown generation={}", generation);
            overlay_state
                .overlay_starting
                .store(false, Ordering::SeqCst);
        }) {
            println!("[overlay] failed to schedule activation: {}", err);
        }
    });
}

fn overlay_session_is_current(state: &AppState, generation: u64) -> bool {
    overlay_session_is_active(state)
        && state.overlay_generation.load(Ordering::SeqCst) == generation
}

fn overlay_session_is_active(state: &AppState) -> bool {
    state
        .overlay_active
        .lock()
        .map(|guard| *guard)
        .unwrap_or(false)
}

fn invalidate_overlay_session(state: &AppState) -> u64 {
    let generation = state.overlay_generation.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut active) = state.overlay_active.lock() {
        *active = false;
    }
    generation
}

fn request_hide_overlay(app: &AppHandle, state: &AppState) {
    let generation = invalidate_overlay_session(state);
    state.overlay_starting.store(false, Ordering::SeqCst);
    clear_overlay_runtime(app, state);

    // 与激活路径同理：注销也要回到主线程执行，避免后台线程持 plugin 锁等待主线程。
    let cleanup_app = app.clone();
    let cleanup_app_inner = cleanup_app.clone();
    std::thread::spawn(move || {
        let _ = cleanup_app.run_on_main_thread(move || {
            let cleanup_state = cleanup_app_inner.state::<AppState>();
            if cleanup_state.overlay_generation.load(Ordering::SeqCst) != generation
                || overlay_session_is_active(cleanup_state.inner())
            {
                return;
            }
            let _lifecycle_guard = cleanup_state
                .overlay_lifecycle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = unregister_overlay_hotkeys(&cleanup_app_inner, cleanup_state.inner());
            println!("[overlay] hidden generation={}", generation);
        });
    });
}

fn clear_overlay_runtime(app: &AppHandle, state: &AppState) {
    let _ = app.emit_to(EventTarget::webview_window("overlay"), "overlay:hide", ());
    #[cfg(target_os = "linux")]
    {
        let mut presentation = state
            .overlay_presentation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        presentation.pending_activation = false;
        if presentation.viewport.take().is_some() {
            let _ = gnome_shell::call(app, "HideOverlay", None);
        }
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(window) = app.get_webview_window("overlay") {
        let _ = window.hide();
    }
    #[cfg(not(target_os = "linux"))]
    stop_nudge_repeat(state);
    if let Ok(mut action) = state.overlay_click_action.lock() {
        *action = None;
    }
    clear_drag_session(state);
}

fn finish_hide_overlay(app: &AppHandle, state: &AppState) {
    let _lifecycle_guard = state
        .overlay_lifecycle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    clear_overlay_runtime(app, state);
    let _ = unregister_overlay_hotkeys(app, state);
    println!("[overlay] hidden");
}

fn hide_overlay(app: &AppHandle, state: &AppState) {
    let _ = invalidate_overlay_session(state);
    state.overlay_starting.store(false, Ordering::SeqCst);
    finish_hide_overlay(app, state);
}

fn restart_drag_session(app: &AppHandle, state: &AppState) -> Result<(), String> {
    clear_drag_session(state);
    let config = get_state_config(state)?;
    let region = current_monitor_region(app, state);
    println!(
        "[drag] restart selection region=({}, {}, {}, {})",
        region.x, region.y, region.width, region.height
    );
    emit_overlay_activate(app, state, region, config, ClickAction::Drag);
    Ok(())
}

#[cfg(target_os = "linux")]
fn release_linux_overlay_for_pointer_action(
    app: &AppHandle,
    state: &AppState,
) -> Result<(), String> {
    {
        let mut presentation = state
            .overlay_presentation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        presentation.viewport = None;
    }
    gnome_shell::call(app, "HideOverlay", None)?;
    // Give Mutter a frame to restore pointer/keyboard focus after Main.popModal().
    std::thread::sleep(Duration::from_millis(WAYLAND_POINTER_SETTLE_MS));
    Ok(())
}

fn handle_drag_click(
    app: &AppHandle,
    state: &AppState,
    payload: &NativeClickPayload,
) -> Result<NativeClickResult, String> {
    let config = get_state_config(state)?;
    let current_session = state
        .drag_session
        .lock()
        .map_err(|_| error_code(ERR_BACKEND_STATE_UNAVAILABLE))?
        .clone();

    if let Some(session) = current_session {
        let end_point = Point {
            x: payload.x,
            y: payload.y,
        };
        println!(
            "[drag] complete start=({}, {}) end=({}, {})",
            session.start_point.x, session.start_point.y, end_point.x, end_point.y
        );
        #[cfg(target_os = "linux")]
        release_linux_overlay_for_pointer_action(app, state)?;
        let drag_result = perform_drag(app, &session, &end_point);
        hide_overlay(app, state);
        drag_result?;
        return Ok(NativeClickResult {
            continue_overlay: false,
        });
    }

    let start_point = Point {
        x: payload.x,
        y: payload.y,
    };
    {
        let mut guard = state
            .drag_session
            .lock()
            .map_err(|_| error_code(ERR_BACKEND_STATE_UNAVAILABLE))?;
        *guard = Some(DragSession {
            start_point: start_point.clone(),
            #[cfg(target_os = "linux")]
            start_monitor_index: selected_monitor_index(state),
        });
    }
    let region = current_monitor_region(app, state);
    println!(
        "[drag] start point=({}, {}) region=({}, {}, {}, {})",
        start_point.x, start_point.y, region.x, region.y, region.width, region.height
    );
    emit_overlay_activate(app, state, region, config, ClickAction::Drag);

    Ok(NativeClickResult {
        continue_overlay: true,
    })
}

fn perform_click(app: &AppHandle, payload: &NativeClickPayload) -> Result<(), String> {
    let config = get_state_config(app.state::<AppState>().inner())?;
    let mouse_cfg = config.mouse;
    let press_duration_ms = effective_press_duration_ms(&mouse_cfg);

    let mut pointer = Pointer::new(app);
    let (requested_mouse_x, requested_mouse_y) =
        macos_mouse_space_point(&app, payload.x, payload.y);
    let base_x = requested_mouse_x.round() as i32;
    let base_y = requested_mouse_y.round() as i32;
    let (target_x, target_y) = resolve_landing_point(base_x, base_y, &payload.button, &mouse_cfg);
    println!(
        "[native] landing action={:?} x={} y={} offset_x={} offset_y={}",
        payload.button,
        target_x,
        target_y,
        target_x - base_x,
        target_y - base_y
    );
    move_mouse_to_target(&mut pointer, target_x, target_y, &mouse_cfg)?;

    match payload.button {
        ClickAction::Left => click_mouse_button(&mut pointer, Button::Left, press_duration_ms),
        ClickAction::Right => click_mouse_button(&mut pointer, Button::Right, press_duration_ms),
        ClickAction::Middle => click_mouse_button(&mut pointer, Button::Middle, press_duration_ms),
        ClickAction::DoubleLeft => {
            click_mouse_button(&mut pointer, Button::Left, press_duration_ms)?;
            std::thread::sleep(Duration::from_millis(DOUBLE_CLICK_GAP_MS));
            click_mouse_button(&mut pointer, Button::Left, press_duration_ms)
        }
        ClickAction::CtrlLeft => {
            click_left_with_modifier(&mut pointer, Modifier::Control, press_duration_ms)
        }
        ClickAction::CmdLeft => {
            click_left_with_modifier(&mut pointer, Modifier::Meta, press_duration_ms)
        }
        ClickAction::ShiftLeft => {
            click_left_with_modifier(&mut pointer, Modifier::Shift, press_duration_ms)
        }
        ClickAction::MoveOnly => Ok(()),
        ClickAction::Drag => Err(error_code(ERR_CLICK_ACTION_UNSUPPORTED)),
    }
}

fn perform_drag(app: &AppHandle, session: &DragSession, end_point: &Point) -> Result<(), String> {
    let state = app.state::<AppState>();
    let config = get_state_config(state.inner())?;
    let mouse_cfg = config.mouse;
    let press_duration_ms = effective_press_duration_ms(&mouse_cfg);
    let mut pointer = Pointer::new(app);
    let start_point = &session.start_point;
    let (start_mouse_x, start_mouse_y) = macos_mouse_space_point(app, start_point.x, start_point.y);
    let (end_mouse_x, end_mouse_y) = macos_mouse_space_point(app, end_point.x, end_point.y);
    let start_x = start_mouse_x.round() as i32;
    let start_y = start_mouse_y.round() as i32;
    let end_x = end_mouse_x.round() as i32;
    let end_y = end_mouse_y.round() as i32;

    println!(
        "[native] drag start_x={} start_y={} end_x={} end_y={}",
        start_x, start_y, end_x, end_y
    );

    #[cfg(target_os = "linux")]
    pointer.select_monitor(session.start_monitor_index);
    move_mouse_to_target(&mut pointer, start_x, start_y, &mouse_cfg)?;
    pointer.button(Button::Left, true)?;
    if press_duration_ms > 0 {
        std::thread::sleep(Duration::from_millis(press_duration_ms as u64));
    }
    #[cfg(target_os = "linux")]
    pointer.select_monitor(selected_monitor_index(state.inner()));
    let moved = move_mouse_to_target(&mut pointer, end_x, end_y, &mouse_cfg);
    if moved.is_ok() && press_duration_ms > 0 {
        std::thread::sleep(Duration::from_millis(press_duration_ms as u64));
    }
    let released = pointer.button(Button::Left, false);
    moved.and(released)
}

fn smooth_move_tuning_enabled(cfg: &MouseConfig) -> bool {
    cfg.smooth_move
}

fn effective_press_duration_ms(cfg: &MouseConfig) -> u32 {
    if smooth_move_tuning_enabled(cfg) {
        cfg.press_duration_ms
    } else {
        0
    }
}

fn resolve_landing_point(
    base_x: i32,
    base_y: i32,
    button: &ClickAction,
    cfg: &MouseConfig,
) -> (i32, i32) {
    if !smooth_move_tuning_enabled(cfg) {
        return (base_x, base_y);
    }

    if !matches!(
        button,
        ClickAction::Left
            | ClickAction::Right
            | ClickAction::Middle
            | ClickAction::DoubleLeft
            | ClickAction::CtrlLeft
            | ClickAction::CmdLeft
            | ClickAction::ShiftLeft
    ) {
        return (base_x, base_y);
    }

    let radius = (cfg.landing_radius_px.min(i32::MAX as u32)) as i32;
    if radius <= 0 {
        return (base_x, base_y);
    }

    // Randomize to a centered square: offsets in [-radius, radius].
    let mut rng = FastRng::new(seed_for_landing(base_x, base_y));
    let offset_x = rng.range_i32_inclusive(-radius, radius);
    let offset_y = rng.range_i32_inclusive(-radius, radius);
    (
        base_x.saturating_add(offset_x),
        base_y.saturating_add(offset_y),
    )
}

fn move_mouse_to_target(
    pointer: &mut Pointer,
    target_x: i32,
    target_y: i32,
    cfg: &MouseConfig,
) -> Result<(), String> {
    if !cfg.smooth_move {
        #[cfg(target_os = "linux")]
        {
            // A Mutter edge barrier can clip the first jump from a screen corner.
            pointer.move_to(target_x, target_y)?;
            std::thread::sleep(Duration::from_millis(WAYLAND_POINTER_SETTLE_MS));
        }
        pointer.move_to(target_x, target_y)?;
        #[cfg(target_os = "linux")]
        // Let Mutter update pointer focus before the synthetic button event.
        std::thread::sleep(Duration::from_millis(WAYLAND_POINTER_SETTLE_MS));
        return Ok(());
    }

    let (start_x, start_y) = pointer.location()?;
    let dx = target_x - start_x;
    let dy = target_y - start_y;

    if dx == 0 && dy == 0 {
        #[cfg(target_os = "linux")]
        pointer.move_to(target_x, target_y)?;
        return Ok(());
    }

    let distance = ((dx as f64).powi(2) + (dy as f64).powi(2)).sqrt();
    let mut rng = FastRng::new(seed_for_mouse_move(start_x, start_y, target_x, target_y));
    let base_step_ms = cfg.move_step_ms.max(1) as u64;
    // Distance-based pacing: keep short moves precise, speed up longer jumps.
    let distance_boost = (distance / cfg.distance_boost_px.max(1.0)).clamp(0.0, 1.0);
    let duration_randomness = cfg.duration_randomness.clamp(0.0, 0.95);
    let duration_scale_min = (1.0 - duration_randomness).max(0.05);
    let duration_scale_max = 1.0 + duration_randomness;
    let duration_scale = rng.range_f64(duration_scale_min, duration_scale_max)
        * (1.0 - cfg.duration_distance_boost.clamp(0.0, 0.95) * distance_boost);
    let move_duration_ms = ((cfg.move_duration_ms.max(1) as f64) * duration_scale)
        .round()
        .clamp(18.0, 1400.0) as u64;
    let time_steps = (move_duration_ms + base_step_ms - 1) / base_step_ms;
    let adaptive_stride_px = (cfg.adaptive_stride_base_px
        + distance * cfg.adaptive_stride_distance_ratio.max(0.0))
    .clamp(
        cfg.adaptive_stride_base_px.max(0.5),
        cfg.adaptive_stride_max_px
            .max(cfg.adaptive_stride_base_px.max(0.5)),
    );
    let distance_steps = (distance / adaptive_stride_px).ceil() as u64;
    let extra_steps = rng.range_u64_inclusive(0, cfg.extra_steps_max as u64);
    let steps = time_steps
        .max(distance_steps)
        .saturating_add(extra_steps)
        .clamp(2, cfg.max_steps.max(2) as u64);

    let start_xf = start_x as f64;
    let start_yf = start_y as f64;
    let target_xf = target_x as f64;
    let target_yf = target_y as f64;
    let dir_x = dx as f64 / distance;
    let dir_y = dy as f64 / distance;
    let perp_x = -dir_y;
    let perp_y = dir_x;

    let mid_x = (start_xf + target_xf) * 0.5;
    let mid_y = (start_yf + target_yf) * 0.5;
    let along_ratio = cfg.curve_along_ratio.clamp(0.0, 1.0);
    let spread_ratio = cfg.curve_spread_ratio.clamp(0.0, 1.0);
    let along_shift = distance * rng.range_f64(-along_ratio, along_ratio);
    let lateral_span_raw = distance * spread_ratio;
    let lateral_span = if lateral_span_raw <= 0.0 {
        0.0
    } else {
        lateral_span_raw.clamp(1.5, 22.0)
    };
    let ctrl_x = mid_x + (dir_x * along_shift) + (perp_x * lateral_span * rng.range_f64(-1.0, 1.0));
    let ctrl_y = mid_y + (dir_y * along_shift) + (perp_y * lateral_span * rng.range_f64(-1.0, 1.0));
    let jitter_ratio = cfg.jitter_ratio.clamp(0.0, 0.2);
    let jitter_base = if jitter_ratio <= 0.0 {
        0.0
    } else {
        (distance * jitter_ratio).clamp(0.35, 2.6)
    };

    // macOS 对 launchd 登录项的后台进程做定时器合并：短 thread::sleep(8ms) 实测会被
    // 拉长约 20~30ms 且每次 sleep 还有固定额外开销，逐 step sleep 会把误差按步数累积，
    // 导致自启后移动慢数倍（实测约 3.7 倍）。这里保留 step_randomness / step_distance_boost
    // 等参数计算每步的“计划时间点”，按总预算 move_duration_ms 缩放后用 Instant + 忙等投递；
    // 不依赖本进程定时器，后台自启也能按预算时长完成动画。忙等只在动画期间占用一个核心，
    // 时长由配置上限约束（默认约 120ms）。
    let mut planned_total = 0.0f64;
    let mut planned_points: Vec<f64> = Vec::with_capacity(steps as usize);
    planned_points.push(0.0);
    for _ in 1..steps {
        let sleep_center = 1.0 - (cfg.step_distance_boost.clamp(0.0, 0.95) * distance_boost);
        let step_randomness = cfg.step_randomness.clamp(0.0, 0.95);
        let sleep_min = (sleep_center - step_randomness).clamp(0.1, 1.5);
        let sleep_max = (sleep_center + step_randomness).clamp(sleep_min, 2.0);
        let sleep_scale = rng.range_f64(sleep_min, sleep_max);
        let sleep_ms = ((base_step_ms as f64) * sleep_scale)
            .round()
            .clamp(1.0, cfg.max_step_sleep_ms.max(1) as f64);
        planned_total += sleep_ms;
        planned_points.push(planned_total);
    }
    let schedule_scale = if planned_total > 0.0 {
        move_duration_ms as f64 / planned_total
    } else {
        1.0
    };
    let planned_ms: Vec<u64> = planned_points
        .iter()
        .map(|value| (value * schedule_scale).round() as u64)
        .collect();

    let started = std::time::Instant::now();
    for step in 1..=steps {
        let target_ms = if step == steps {
            move_duration_ms
        } else {
            planned_ms[step as usize]
        };
        while started.elapsed() < Duration::from_millis(target_ms) {
            std::hint::spin_loop();
        }

        let raw_t = step as f64 / steps as f64;
        let t = ease_in_out_cubic(raw_t);
        let one_minus_t = 1.0 - t;
        let mut x = one_minus_t.powi(2) * start_xf
            + (2.0 * one_minus_t * t * ctrl_x)
            + (t.powi(2) * target_xf);
        let mut y = one_minus_t.powi(2) * start_yf
            + (2.0 * one_minus_t * t * ctrl_y)
            + (t.powi(2) * target_yf);

        if step < steps && jitter_base > 0.0 {
            // Jitter fades in/out near endpoints, so start/end still land cleanly.
            let envelope = (std::f64::consts::PI * raw_t).sin().max(0.0);
            let jitter = jitter_base * envelope;
            x += rng.range_f64(-jitter, jitter);
            y += rng.range_f64(-jitter, jitter);
        }

        pointer.move_to(x.round() as i32, y.round() as i32)?;
    }

    pointer.move_to(target_x, target_y)
}

fn ease_in_out_cubic(t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    if t < 0.5 {
        4.0 * t.powi(3)
    } else {
        1.0 - ((-2.0 * t + 2.0).powi(3) / 2.0)
    }
}

fn seed_for_mouse_move(start_x: i32, start_y: i32, target_x: i32, target_y: i32) -> u64 {
    let now_nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let pid = std::process::id() as u64;
    let p0 = (start_x as i64 as u64).rotate_left(11) ^ (start_y as i64 as u64).rotate_left(23);
    let p1 = (target_x as i64 as u64).rotate_left(37) ^ (target_y as i64 as u64).rotate_left(47);
    now_nanos ^ pid.rotate_left(17) ^ p0 ^ p1 ^ 0x9e37_79b9_7f4a_7c15
}

fn seed_for_landing(base_x: i32, base_y: i32) -> u64 {
    let now_nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let pid = std::process::id() as u64;
    let p = (base_x as i64 as u64).rotate_left(13) ^ (base_y as i64 as u64).rotate_left(29);
    now_nanos ^ pid.rotate_left(7) ^ p ^ 0x517c_c1b7_2722_0a95
}

#[derive(Debug, Clone)]
struct FastRng {
    state: u64,
}

impl FastRng {
    fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0xa076_1d64_78bd_642f
        } else {
            seed
        };
        Self { state }
    }

    fn next_u64(&mut self) -> u64 {
        // xorshift64* PRNG: fast and sufficient for movement jitter randomness.
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn next_f64(&mut self) -> f64 {
        // [0, 1) range with 53-bit precision
        let value = self.next_u64() >> 11;
        (value as f64) / ((1u64 << 53) as f64)
    }

    fn range_f64(&mut self, min: f64, max: f64) -> f64 {
        if !min.is_finite() || !max.is_finite() || max <= min {
            return min;
        }
        min + (max - min) * self.next_f64()
    }

    fn range_u64_inclusive(&mut self, min: u64, max: u64) -> u64 {
        if max <= min {
            return min;
        }
        let span = max - min + 1;
        min + (self.next_u64() % span)
    }

    fn range_i32_inclusive(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let span = (max as i64 - min as i64 + 1) as u64;
        min + (self.next_u64() % span) as i32
    }
}

fn click_mouse_button(
    pointer: &mut Pointer,
    button: Button,
    press_duration_ms: u32,
) -> Result<(), String> {
    if press_duration_ms == 0 {
        return pointer.click(button);
    }

    pointer.button(button, true)?;
    std::thread::sleep(Duration::from_millis(press_duration_ms as u64));
    pointer.button(button, false)
}

fn click_left_with_modifier(
    pointer: &mut Pointer,
    modifier: Modifier,
    press_duration_ms: u32,
) -> Result<(), String> {
    pointer.modifier(modifier, true)?;
    let clicked = click_mouse_button(pointer, Button::Left, press_duration_ms);
    let released = pointer.modifier(modifier, false);
    clicked.and(released)
}

// stub key sequence removed; we only advance on real input

fn compute_virtual_region(app: &AppHandle) -> Region {
    let monitors = app.available_monitors().unwrap_or_default();
    if monitors.is_empty() {
        // 无法获取屏幕信息时的保底区域
        return Region {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
    }

    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;

    for monitor in monitors {
        let pos = monitor.position();
        let size = monitor.size();
        min_x = min_x.min(pos.x);
        min_y = min_y.min(pos.y);
        max_x = max_x.max(pos.x + size.width as i32);
        max_y = max_y.max(pos.y + size.height as i32);
    }

    Region {
        x: min_x as f64,
        y: min_y as f64,
        width: (max_x - min_x).max(1) as f64,
        height: (max_y - min_y).max(1) as f64,
    }
}

fn collect_overlay_keys(config: &AppConfig) -> Vec<String> {
    let mut keys = Vec::new();
    for layer in &config.layers {
        match layer {
            Layer::Single {
                keys: layer_keys, ..
            } => {
                keys.extend(layer_keys.iter().cloned());
            }
            Layer::Combo { stage0, stage1 } => {
                keys.extend(stage0.keys.iter().cloned());
                keys.extend(stage1.keys.iter().cloned());
            }
        }
    }

    keys.push(config.hotkeys.controls.cancel.clone());
    keys.push(config.hotkeys.controls.undo.clone());
    keys.push(config.hotkeys.controls.direct_click.clone());
    keys.push(config.hotkeys.controls.switch_action.clone());
    keys.push(config.hotkeys.controls.next_monitor.clone());
    keys.push(config.hotkeys.controls.nudge_left.clone());
    keys.push(config.hotkeys.controls.nudge_right.clone());
    keys.push(config.hotkeys.controls.nudge_up.clone());
    keys.push(config.hotkeys.controls.nudge_down.clone());

    keys.retain(|key| !key.trim().is_empty());

    let mut seen = HashSet::new();
    keys.retain(|key| seen.insert(key.to_lowercase()));
    keys
}

#[derive(Clone, Copy)]
enum ShortcutGroup {
    Activation,
    Overlay,
}

#[cfg(target_os = "linux")]
fn replace_hotkeys(
    app: &AppHandle,
    _state: &AppState,
    group: ShortcutGroup,
    shortcuts: Vec<Shortcut>,
) -> Result<(), String> {
    gnome_shell::set_shortcuts(app, group, &shortcuts).map_err(|err| {
        eprintln!("[gnome-shell] {err}");
        error_code(ERR_HOTKEY_REGISTER_FAILED)
    })
}

#[cfg(not(target_os = "linux"))]
fn replace_hotkeys(
    app: &AppHandle,
    state: &AppState,
    group: ShortcutGroup,
    shortcuts: Vec<Shortcut>,
) -> Result<(), String> {
    let registered = match group {
        ShortcutGroup::Activation => &state.activation_shortcuts,
        ShortcutGroup::Overlay => &state.overlay_shortcuts,
    };

    let shortcut_manager = app.global_shortcut();
    if let Ok(previous) = registered.lock().map(|guard| guard.clone()) {
        if !previous.is_empty() {
            let _ = shortcut_manager.unregister_multiple(previous);
        }
    }

    if !shortcuts.is_empty() {
        shortcut_manager
            .register_multiple(shortcuts.clone())
            .map_err(|_| error_code(ERR_HOTKEY_REGISTER_FAILED))?;
    }

    if let Ok(mut guard) = registered.lock() {
        *guard = shortcuts;
    }
    Ok(())
}

fn register_activation_hotkeys(
    app: &AppHandle,
    state: &AppState,
    config: &AppConfig,
) -> Result<(), String> {
    #[cfg(not(target_os = "linux"))]
    state.activation_pressed.store(false, Ordering::SeqCst);
    let trigger = config.hotkeys.activation.trigger.trim();
    let shortcuts = if trigger.is_empty() {
        Vec::new()
    } else {
        vec![parse_shortcut(trigger).ok_or_else(|| error_code(ERR_HOTKEY_INVALID_TRIGGER))?]
    };

    replace_hotkeys(app, state, ShortcutGroup::Activation, shortcuts)
}

fn unregister_activation_hotkeys(app: &AppHandle, state: &AppState) -> Result<(), String> {
    #[cfg(not(target_os = "linux"))]
    state.activation_pressed.store(false, Ordering::SeqCst);
    replace_hotkeys(app, state, ShortcutGroup::Activation, Vec::new())
}

fn register_overlay_hotkeys(
    app: &AppHandle,
    state: &AppState,
    config: &AppConfig,
) -> Result<(), String> {
    let mut key_map = HashMap::new();
    let mut shortcuts = Vec::new();
    for key in collect_overlay_keys(config) {
        if let Some(shortcut) = resolve_shortcut(&key) {
            if let std::collections::hash_map::Entry::Vacant(entry) = key_map.entry(shortcut.id()) {
                entry.insert(key);
                shortcuts.push(shortcut);
            }
        } else {
            println!("[hotkeys] invalid overlay key: {}", key);
        }
    }

    replace_hotkeys(app, state, ShortcutGroup::Overlay, shortcuts)?;
    if let Ok(mut guard) = state.overlay_key_map.lock() {
        *guard = key_map;
    }
    Ok(())
}

fn unregister_overlay_hotkeys(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let result = replace_hotkeys(app, state, ShortcutGroup::Overlay, Vec::new());
    if let Ok(mut guard) = state.overlay_key_map.lock() {
        guard.clear();
    }
    result
}

fn is_next_monitor_key(value: &str, configured_key: &str) -> bool {
    value.eq_ignore_ascii_case(configured_key)
}

fn is_switch_action_key(value: &str, configured_key: &str) -> bool {
    value.eq_ignore_ascii_case(configured_key)
}

fn current_control_hotkeys(state: &AppState) -> ControlHotkeys {
    state
        .config
        .lock()
        .map(|guard| guard.hotkeys.controls.clone())
        .unwrap_or_else(|_| default_config().hotkeys.controls)
}

#[cfg(not(target_os = "linux"))]
fn hotkey_matches(value: &str, configured_key: &str) -> bool {
    !configured_key.trim().is_empty() && value.eq_ignore_ascii_case(configured_key)
}

fn cycle_overlay_click_action(app: &AppHandle, state: &AppState) {
    let drag_session_active = state
        .drag_session
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false);
    if drag_session_active {
        println!("[overlay] action switch ignored while drag session is active");
        return;
    }

    let config = state
        .config
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| default_config());
    let cycle = resolved_action_cycle(&config);
    let next_action = {
        let mut guard = match state.overlay_click_action.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let current = resolved_overlay_click_action(&config, guard.clone());
        let next = next_cycle_action_in_order(current, &cycle);
        *guard = Some(next.clone());
        next
    };

    println!("[overlay] action switched to {:?}", next_action);
    let _ = app.emit_to(
        EventTarget::webview_window("overlay"),
        "overlay:action",
        OverlayActionPayload {
            click_action: next_action,
        },
    );
}

#[cfg(not(target_os = "linux"))]
fn is_nudge_key(value: &str, controls: &ControlHotkeys) -> bool {
    hotkey_matches(value, &controls.nudge_left)
        || hotkey_matches(value, &controls.nudge_right)
        || hotkey_matches(value, &controls.nudge_up)
        || hotkey_matches(value, &controls.nudge_down)
}

#[cfg(not(target_os = "linux"))]
fn is_nudge_repeat_active(state: &AppState, key: &str) -> bool {
    if let Ok(guard) = state.nudge_repeat.lock() {
        if let Some(active) = guard.as_ref() {
            return active.key.eq_ignore_ascii_case(key);
        }
    }
    false
}

#[cfg(not(target_os = "linux"))]
fn stop_nudge_repeat(state: &AppState) {
    if let Ok(mut guard) = state.nudge_repeat.lock() {
        if let Some(active) = guard.take() {
            active.stop.store(true, Ordering::SeqCst);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn start_nudge_repeat(app: AppHandle, state: &AppState, key: String) {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut guard = match state.nudge_repeat.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };

        if let Some(active) = guard.as_ref() {
            if active.key.eq_ignore_ascii_case(&key) {
                return;
            }
            active.stop.store(true, Ordering::SeqCst);
        }

        *guard = Some(NudgeRepeat {
            key: key.clone(),
            stop: Arc::clone(&stop),
        });
    }

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(NUDGE_REPEAT_DELAY_MS));
        loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }

            let overlay_active = app
                .state::<AppState>()
                .overlay_active
                .lock()
                .map(|guard| *guard)
                .unwrap_or(false);
            if !overlay_active {
                break;
            }

            let _ = app.emit_to(
                EventTarget::webview_window("overlay"),
                "native:key",
                NativeKeyPayload { key: key.clone() },
            );

            std::thread::sleep(Duration::from_millis(NUDGE_REPEAT_INTERVAL_MS));
        }
    });
}

fn resolve_shortcut(value: &str) -> Option<Shortcut> {
    if let Some(shortcut) = parse_shortcut(value) {
        return Some(shortcut);
    }

    let fallbacks = [
        ("Esc", "Escape"),
        ("Escape", "Esc"),
        ("Space", "Spacebar"),
        ("Spacebar", "Space"),
        ("Left", "ArrowLeft"),
        ("ArrowLeft", "Left"),
        ("Right", "ArrowRight"),
        ("ArrowRight", "Right"),
        ("Up", "ArrowUp"),
        ("ArrowUp", "Up"),
        ("Down", "ArrowDown"),
        ("ArrowDown", "Down"),
    ];

    for (from, to) in fallbacks {
        if let Some(candidate) = replace_token(value, from, to) {
            if let Some(shortcut) = parse_shortcut(&candidate) {
                return Some(shortcut);
            }
        }
    }

    None
}

fn replace_token(value: &str, from: &str, to: &str) -> Option<String> {
    let mut replaced = false;
    let parts: Vec<String> = value
        .split('+')
        .map(|part| {
            let trimmed = part.trim();
            if trimmed.eq_ignore_ascii_case(from) {
                replaced = true;
                to.to_string()
            } else {
                trimmed.to_string()
            }
        })
        .collect();

    if replaced {
        Some(parts.join("+"))
    } else {
        None
    }
}

fn parse_hotkey_id(value: &str) -> Option<u32> {
    parse_shortcut(value).map(|shortcut| shortcut.id())
}

fn parse_shortcut(value: &str) -> Option<Shortcut> {
    normalize_shortcut(value).parse::<Shortcut>().ok()
}

fn normalize_macos_function_key_token(token: &str) -> Option<String> {
    let trimmed = token.trim();
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }

    let code_point = first as u32;
    if (0xF704..=0xF71B).contains(&code_point) {
        return Some(format!("F{}", code_point - 0xF704 + 1));
    }

    None
}

fn normalize_shortcut(value: &str) -> String {
    value
        .split('+')
        .map(|token| {
            let trimmed = token.trim();
            if trimmed.eq_ignore_ascii_case("meta") {
                if cfg!(target_os = "macos") {
                    "Cmd".to_string()
                } else {
                    "Super".to_string()
                }
            } else if let Some(function_key) = normalize_macos_function_key_token(trimmed) {
                function_key
            } else {
                trimmed.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn parse_shortcut_or_panic(label: &str, value: &str) -> Shortcut {
    // 启动期热键校验，失败直接中断
    normalize_shortcut(value)
        .parse::<Shortcut>()
        .unwrap_or_else(|_| {
            panic!("invalid hotkey for {label}: {value}");
        })
}

#[cfg(test)]
mod tests {
    use super::{
        effective_press_duration_ms, is_chinese_locale_tag, locale_preference_value,
        normalize_locale_preference, normalize_shortcut, resolve_landing_point, validate_config,
        LocalePreference,
    };
    use crate::config::{AppConfig, ClickAction, Layer, MouseConfig};

    #[test]
    fn normalize_shortcut_maps_macos_private_function_keys() {
        let shortcut = format!("Cmd+{}", char::from_u32(0xF717).unwrap());

        assert_eq!(normalize_shortcut(&shortcut), "Cmd+F20");
    }

    #[test]
    fn normalize_shortcut_maps_high_macos_private_function_keys() {
        let shortcut = String::from(char::from_u32(0xF71B).unwrap());

        assert_eq!(normalize_shortcut(&shortcut), "F24");
    }

    #[test]
    fn locale_preference_defaults_to_system_for_unknown_values() {
        assert!(matches!(
            normalize_locale_preference("fr-FR"),
            LocalePreference::System
        ));
        assert_eq!(
            locale_preference_value(normalize_locale_preference("fr-FR")),
            "system"
        );
    }

    #[test]
    fn chinese_locale_detection_handles_dash_and_underscore_tags() {
        assert!(is_chinese_locale_tag("zh-CN"));
        assert!(is_chinese_locale_tag("zh_TW"));
        assert!(!is_chinese_locale_tag("en-US"));
    }

    #[test]
    fn smooth_move_disabled_skips_mouse_tuning_validation() {
        let mut config = AppConfig::default();
        config.mouse.smooth_move = false;
        config.mouse.move_duration_ms = 0;
        config.mouse.move_step_ms = 0;
        config.mouse.duration_randomness = f64::NAN;
        config.mouse.step_randomness = f64::NAN;
        config.mouse.distance_boost_px = 0.0;
        config.mouse.duration_distance_boost = 2.0;
        config.mouse.step_distance_boost = 2.0;
        config.mouse.curve_along_ratio = 2.0;
        config.mouse.curve_spread_ratio = 2.0;
        config.mouse.jitter_ratio = 1.0;
        config.mouse.adaptive_stride_base_px = 0.0;
        config.mouse.adaptive_stride_distance_ratio = -1.0;
        config.mouse.adaptive_stride_max_px = 0.0;
        config.mouse.max_steps = 0;
        config.mouse.max_step_sleep_ms = 0;

        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn smooth_move_disabled_skips_random_landing_and_press_duration() {
        let mut mouse = MouseConfig::default();
        mouse.smooth_move = false;
        mouse.landing_radius_px = 99;
        mouse.press_duration_ms = 24;

        assert_eq!(
            resolve_landing_point(320, 240, &ClickAction::Left, &mouse),
            (320, 240)
        );
        assert_eq!(effective_press_duration_ms(&mouse), 0);
    }

    #[test]
    fn validate_config_rejects_duplicate_layer_keys() {
        let mut config = AppConfig::default();
        let Layer::Single { keys, .. } = &mut config.layers[1] else {
            panic!("expected default second layer to be single");
        };
        keys[1] = keys[0].clone();

        let error = validate_config(&config).expect_err("expected duplicate key validation");
        assert!(error.starts_with("ERR_LAYER_KEYS_DUPLICATE:1:"));
    }

    #[test]
    fn validate_config_rejects_duplicate_hotkeys() {
        let mut config = AppConfig::default();
        config.hotkeys.controls.undo = config.hotkeys.controls.cancel.clone();

        assert_eq!(
            validate_config(&config),
            Err("ERR_HOTKEY_CONFLICT:cancel:undo".to_string())
        );
    }

    #[test]
    fn validate_config_rejects_hotkey_layer_conflicts() {
        let mut config = AppConfig::default();
        config.hotkeys.activation.trigger = "Q".to_string();

        assert_eq!(
            validate_config(&config),
            Err("ERR_HOTKEY_LAYER_KEY_CONFLICT:trigger:0:q".to_string())
        );
    }
}
