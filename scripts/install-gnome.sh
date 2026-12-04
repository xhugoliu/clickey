#!/usr/bin/env bash
set -euo pipefail

project_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
binary=${1:-"$project_dir/src-tauri/target/release/clickey"}
uuid=clickey@xhugoliu
data_dir=${XDG_DATA_HOME:-"$HOME/.local/share"}
bin_dir="$HOME/.local/bin"
app_dir="$data_dir/clickey"
extension_dir="$data_dir/gnome-shell/extensions/$uuid"
icon_dir="$data_dir/icons/hicolor/128x128/apps"

if [[ ! -x "$binary" ]]; then
    printf 'Clickey executable not found at %s\n' "$binary" >&2
    exit 1
fi

command -v gjs >/dev/null
gsettings list-keys org.gnome.shell >/dev/null

install -d "$bin_dir" "$app_dir" "$extension_dir" "$icon_dir" "$data_dir/applications"
install -m 755 "$binary" "$app_dir/clickey"
ln -sfn "$app_dir/clickey" "$bin_dir/clickey"

install -m 644 "$project_dir/linux/gnome-shell/$uuid/"*.js "$extension_dir/"
install -m 644 "$project_dir/linux/gnome-shell/$uuid/metadata.json" "$extension_dir/"
install -m 644 "$project_dir/src-tauri/icons/"tray-{active,paused}.png "$extension_dir/"
install -m 644 "$project_dir/src-tauri/icons/128x128.png" "$icon_dir/com.xhugoliu.clickey.png"

cat > "$data_dir/applications/com.xhugoliu.clickey.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Clickey
Comment=Control the pointer with a keyboard-driven grid
Comment[zh_CN]=用键盘分层网格定位和控制鼠标
Exec=clickey
Icon=com.xhugoliu.clickey
Terminal=false
Categories=Utility;Accessibility;
StartupWMClass=clickey
DESKTOP

# GNOME discovers newly installed local extensions at the next login.
gjs -c '
    const settings = new imports.gi.Gio.Settings({ schema_id: "org.gnome.shell" });
    const uuid = ARGV[0];
    const enabled = settings.get_strv("enabled-extensions");
    const disabled = settings.get_strv("disabled-extensions");
    if (!enabled.includes(uuid) && !settings.set_strv("enabled-extensions", [...enabled, uuid]))
        throw new Error("Could not enable Clickey in GNOME Shell");
    if (disabled.includes(uuid) &&
        !settings.set_strv("disabled-extensions", disabled.filter(item => item !== uuid)))
        throw new Error("Could not remove Clickey from GNOME Shell’s disabled extensions");
    imports.gi.Gio.Settings.sync();
' "$uuid"

printf 'Clickey installed at %s\n' "$bin_dir/clickey"
printf 'Log out and back in to load the GNOME Shell extension, then open Clickey.\n'
