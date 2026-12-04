use super::linux_shortcut::{Code, Modifiers, Shortcut};
use gio::{
    glib::{variant::ToVariant, Variant},
    DBusCallFlags, DBusConnection, DBusSignalFlags,
};
use tauri::{AppHandle, Manager};

use super::{
    current_control_hotkeys, get_state_config, handle_gnome_panel_action, handle_shortcut_pressed,
    is_paused, refresh_tray, register_activation_hotkeys, request_hide_overlay, resolve_shortcut,
    AppState, ShortcutGroup,
};

const BUS_NAME: &str = "io.github.xhugoliu.Clickey.Shell";
const OBJECT_PATH: &str = "/io/github/xhugoliu/Clickey/Shell";
const DBUS_NAME: &str = "org.freedesktop.DBus";
const DBUS_PATH: &str = "/org/freedesktop/DBus";
const CALL_TIMEOUT_MS: i32 = 2000;

pub(crate) fn is_gnome_wayland() -> bool {
    let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|value| value == "wayland")
        || std::env::var_os("WAYLAND_DISPLAY").is_some();
    wayland
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
            desktop
                .split(':')
                .any(|name| name.eq_ignore_ascii_case("gnome"))
        })
}

pub(crate) fn initialize(app: &AppHandle) -> Result<(), String> {
    let connection = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|err| err.to_string())?;
    let events_app = app.clone();
    connection.signal_subscribe(
        Some(BUS_NAME),
        Some(BUS_NAME),
        None,
        Some(OBJECT_PATH),
        None,
        DBusSignalFlags::NONE,
        move |_, _, _, _, signal, parameters| match signal {
            "Shortcut" => {
                if let Some((id,)) = parameters.get::<(u32,)>() {
                    handle_shortcut_pressed(&events_app, id);
                }
            }
            "PanelAction" => {
                if let Some((action,)) = parameters.get::<(String,)>() {
                    handle_gnome_panel_action(&events_app, &action);
                }
            }
            _ => {}
        },
    );

    let lifecycle_app = app.clone();
    connection.signal_subscribe(
        Some(DBUS_NAME),
        Some(DBUS_NAME),
        Some("NameOwnerChanged"),
        Some(DBUS_PATH),
        Some(BUS_NAME),
        DBusSignalFlags::NONE,
        move |_, _, _, _, _, parameters| {
            let Some((_, old_owner, new_owner)) = parameters.get::<(String, String, String)>()
            else {
                return;
            };
            let state = lifecycle_app.state::<AppState>();
            if !old_owner.is_empty() {
                request_hide_overlay(&lifecycle_app, state.inner());
            }
            if !new_owner.is_empty() {
                if !is_paused(state.inner()) {
                    let registered = get_state_config(state.inner()).and_then(|config| {
                        register_activation_hotkeys(&lifecycle_app, state.inner(), &config)
                    });
                    if let Err(error) = registered {
                        eprintln!("[gnome-shell] activation hotkey: {error}");
                    }
                }
                refresh_tray(&lifecycle_app, state.inner());
            }
        },
    );
    app.manage(connection);
    Ok(())
}

fn call_connection(
    connection: &DBusConnection,
    method: &str,
    parameters: Option<&Variant>,
) -> Result<Variant, gio::glib::Error> {
    connection.call_sync(
        Some(BUS_NAME),
        OBJECT_PATH,
        BUS_NAME,
        method,
        parameters,
        None,
        DBusCallFlags::NO_AUTO_START,
        CALL_TIMEOUT_MS,
        gio::Cancellable::NONE,
    )
}

pub(crate) fn call(
    app: &AppHandle,
    method: &str,
    parameters: Option<&Variant>,
) -> Result<Variant, String> {
    let connection = app
        .try_state::<DBusConnection>()
        .ok_or("GNOME Shell session bus is unavailable")?;
    call_connection(&connection, method, parameters).map_err(|err| err.to_string())
}

pub(crate) fn set_panel(
    app: &AppHandle,
    label_settings: &str,
    label_toggle: &str,
    label_quit: &str,
    paused: bool,
) -> Result<(), String> {
    call(
        app,
        "SetPanel",
        Some(&(label_settings, label_toggle, label_quit, paused).to_variant()),
    )?;
    Ok(())
}

pub(super) fn set_shortcuts(
    app: &AppHandle,
    group: ShortcutGroup,
    shortcuts: &[Shortcut],
) -> Result<(), String> {
    let can_defer = matches!(group, ShortcutGroup::Activation) || shortcuts.is_empty();
    let Some(connection) = app.try_state::<DBusConnection>() else {
        return if can_defer {
            Ok(())
        } else {
            Err("GNOME Shell session bus is unavailable".into())
        };
    };
    let mut repeatable = Vec::new();
    let group_name = match group {
        ShortcutGroup::Activation => "activation",
        ShortcutGroup::Overlay => {
            let controls = current_control_hotkeys(app.state::<AppState>().inner());
            repeatable.extend(
                [
                    controls.nudge_left,
                    controls.nudge_right,
                    controls.nudge_up,
                    controls.nudge_down,
                ]
                .iter()
                .filter_map(|key| resolve_shortcut(key))
                .map(|shortcut| shortcut.id()),
            );
            "overlay"
        }
    };
    let bindings = shortcuts
        .iter()
        .map(|shortcut| {
            let id = shortcut.id();
            (id, accelerator(shortcut), repeatable.contains(&id))
        })
        .collect::<Vec<_>>();
    let params = (group_name, bindings).to_variant();
    match call_connection(&connection, "SetShortcuts", Some(&params)) {
        Ok(_) => Ok(()),
        Err(_) if can_defer && bridge_has_no_owner(&connection) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

fn bridge_has_no_owner(connection: &DBusConnection) -> bool {
    connection
        .call_sync(
            Some(DBUS_NAME),
            DBUS_PATH,
            DBUS_NAME,
            "NameHasOwner",
            Some(&(BUS_NAME,).to_variant()),
            None,
            DBusCallFlags::NO_AUTO_START,
            CALL_TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .is_ok_and(|reply| reply.get::<(bool,)>() == Some((false,)))
}

fn accelerator(shortcut: &Shortcut) -> String {
    let mut accelerator = String::new();
    for (modifier, name) in [
        (Modifiers::CONTROL, "<Control>"),
        (Modifiers::ALT, "<Alt>"),
        (Modifiers::SHIFT, "<Shift>"),
        (Modifiers::SUPER, "<Super>"),
    ] {
        if shortcut.mods.contains(modifier) {
            accelerator.push_str(name);
        }
    }

    let key = match shortcut.key {
        Code::Backquote => "grave",
        Code::Backslash => "backslash",
        Code::BracketLeft => "bracketleft",
        Code::BracketRight => "bracketright",
        Code::Comma => "comma",
        Code::Equal => "equal",
        Code::Minus => "minus",
        Code::Period => "period",
        Code::Quote => "apostrophe",
        Code::Semicolon => "semicolon",
        Code::Slash => "slash",
        Code::Backspace => "BackSpace",
        Code::CapsLock => "Caps_Lock",
        Code::Enter => "Return",
        Code::Space => "space",
        Code::PageDown => "Page_Down",
        Code::PageUp => "Page_Up",
        Code::PrintScreen => "Print",
        Code::ScrollLock => "Scroll_Lock",
        Code::ArrowDown => "Down",
        Code::ArrowLeft => "Left",
        Code::ArrowRight => "Right",
        Code::ArrowUp => "Up",
        Code::NumLock => "Num_Lock",
        Code::NumpadAdd => "KP_Add",
        Code::NumpadDecimal => "KP_Decimal",
        Code::NumpadDivide => "KP_Divide",
        Code::NumpadEnter => "KP_Enter",
        Code::NumpadEqual => "KP_Equal",
        Code::NumpadMultiply => "KP_Multiply",
        Code::NumpadSubtract => "KP_Subtract",
        Code::AudioVolumeDown => "XF86AudioLowerVolume",
        Code::AudioVolumeUp => "XF86AudioRaiseVolume",
        Code::AudioVolumeMute => "XF86AudioMute",
        Code::MediaPlay | Code::MediaPlayPause => "XF86AudioPlay",
        Code::MediaPause => "XF86AudioPause",
        Code::MediaStop => "XF86AudioStop",
        Code::MediaTrackNext => "XF86AudioNext",
        Code::MediaTrackPrevious => "XF86AudioPrev",
        code => {
            let name = code.to_string();
            if let Some(letter) = name.strip_prefix("Key") {
                accelerator.push_str(&letter.to_ascii_lowercase());
            } else if let Some(digit) = name.strip_prefix("Digit") {
                accelerator.push_str(digit);
            } else if let Some(digit) = name.strip_prefix("Numpad") {
                accelerator.push_str("KP_");
                accelerator.push_str(digit);
            } else {
                accelerator.push_str(&name);
            }
            return accelerator;
        }
    };

    accelerator.push_str(key);
    accelerator
}
