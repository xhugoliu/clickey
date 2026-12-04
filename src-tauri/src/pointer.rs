#[derive(Clone, Copy)]
pub(super) enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy)]
pub(super) enum Modifier {
    Control,
    Meta,
    Shift,
}

#[cfg(target_os = "linux")]
pub(super) use self::wayland::{cursor_monitor_index, Pointer};

#[cfg(not(target_os = "linux"))]
pub(super) use self::enigo_backend::Pointer;

#[cfg(target_os = "linux")]
mod wayland {
    use gio::glib::variant::ToVariant;
    use std::time::Duration;
    use tauri::{AppHandle, Manager, Monitor};

    use super::super::{available_monitors, gnome_shell, selected_monitor_index, AppState};
    use super::{Button, Modifier};

    pub(crate) struct Pointer {
        app: AppHandle,
        monitors: Vec<Monitor>,
        monitor_index: usize,
    }

    impl Pointer {
        pub(crate) fn new(app: &AppHandle) -> Self {
            Self {
                app: app.clone(),
                monitors: available_monitors(app),
                monitor_index: selected_monitor_index(app.state::<AppState>().inner()),
            }
        }

        pub(crate) fn location(&self) -> Result<(i32, i32), String> {
            let (x, y) = pointer_position(&self.app)?;
            let scale = self.scale();
            Ok(((x * scale).round() as i32, (y * scale).round() as i32))
        }

        pub(crate) fn move_to(&mut self, x: i32, y: i32) -> Result<(), String> {
            let scale = self.scale();
            let point = (f64::from(x) / scale, f64::from(y) / scale);
            gnome_shell::call(&self.app, "MovePointer", Some(&point.to_variant()))?;
            Ok(())
        }

        pub(crate) fn button(&mut self, button: Button, pressed: bool) -> Result<(), String> {
            let button = match button {
                Button::Left => 1u32,
                Button::Middle => 2,
                Button::Right => 3,
            };
            gnome_shell::call(
                &self.app,
                "SetPointerButton",
                Some(&(button, pressed).to_variant()),
            )?;
            Ok(())
        }

        pub(crate) fn click(&mut self, button: Button) -> Result<(), String> {
            self.button(button, true)?;
            // Give Mutter a frame to dispatch the button press before the release.
            std::thread::sleep(Duration::from_millis(24));
            self.button(button, false)
        }

        pub(crate) fn modifier(&mut self, modifier: Modifier, pressed: bool) -> Result<(), String> {
            let modifier = match modifier {
                Modifier::Control => 0u32,
                Modifier::Meta => 1,
                Modifier::Shift => 2,
            };
            gnome_shell::call(
                &self.app,
                "SetPointerModifier",
                Some(&(modifier, pressed).to_variant()),
            )?;
            Ok(())
        }

        pub(crate) fn select_monitor(&mut self, index: usize) {
            self.monitor_index = index;
        }

        fn scale(&self) -> f64 {
            // Tao multiplies each GTK monitor's logical coordinates by its buffer scale.
            // Use the selected monitor's scale even when mixed-scale pixel regions overlap.
            let index = self
                .monitor_index
                .min(self.monitors.len().saturating_sub(1));
            self.monitors.get(index).map_or(1.0, monitor_scale)
        }
    }

    pub(crate) fn cursor_monitor_index(app: &AppHandle, monitors: &[Monitor]) -> Option<usize> {
        let (x, y) = pointer_position(app).ok()?;
        monitors.iter().position(|monitor| {
            let scale = monitor_scale(monitor);
            let left = f64::from(monitor.position().x) / scale;
            let top = f64::from(monitor.position().y) / scale;
            let width = f64::from(monitor.size().width) / scale;
            let height = f64::from(monitor.size().height) / scale;
            x >= left && x < left + width && y >= top && y < top + height
        })
    }

    fn monitor_scale(monitor: &Monitor) -> f64 {
        monitor.scale_factor().max(1.0)
    }

    fn pointer_position(app: &AppHandle) -> Result<(f64, f64), String> {
        gnome_shell::call(app, "GetPointerPosition", None)?
            .get::<(f64, f64)>()
            .ok_or_else(|| "Invalid GNOME pointer position reply".into())
    }
}

#[cfg(not(target_os = "linux"))]
mod enigo_backend {
    use enigo::{Enigo, Key, KeyboardControllable, MouseButton, MouseControllable};
    use tauri::AppHandle;

    use super::{Button, Modifier};

    pub(crate) struct Pointer(Enigo);

    impl Pointer {
        pub(crate) fn new(_app: &AppHandle) -> Self {
            Self(Enigo::new())
        }

        pub(crate) fn location(&self) -> Result<(i32, i32), String> {
            Ok(self.0.mouse_location())
        }

        pub(crate) fn move_to(&mut self, x: i32, y: i32) -> Result<(), String> {
            self.0.mouse_move_to(x, y);
            Ok(())
        }

        pub(crate) fn button(&mut self, button: Button, pressed: bool) -> Result<(), String> {
            let button = mouse_button(button);
            if pressed {
                self.0.mouse_down(button);
            } else {
                self.0.mouse_up(button);
            }
            Ok(())
        }

        pub(crate) fn click(&mut self, button: Button) -> Result<(), String> {
            self.0.mouse_click(mouse_button(button));
            Ok(())
        }

        pub(crate) fn modifier(&mut self, modifier: Modifier, pressed: bool) -> Result<(), String> {
            let key = match modifier {
                Modifier::Control => Key::Control,
                Modifier::Meta => Key::Meta,
                Modifier::Shift => Key::Shift,
            };
            if pressed {
                self.0.key_down(key);
            } else {
                self.0.key_up(key);
            }
            Ok(())
        }
    }

    fn mouse_button(button: Button) -> MouseButton {
        match button {
            Button::Left => MouseButton::Left,
            Button::Middle => MouseButton::Middle,
            Button::Right => MouseButton::Right,
        }
    }
}
