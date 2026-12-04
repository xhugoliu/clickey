import Gio from "gi://Gio";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import * as PanelMenu from "resource:///org/gnome/shell/ui/panelMenu.js";

export class Panel {
  constructor(onAction) {
    this._button = new PanelMenu.Button(0, "Clickey");
    this._icon = new St.Icon({ style_class: "system-status-icon" });
    this._button.add_child(this._icon);

    const directory = Gio.File.new_for_uri(import.meta.url).get_parent();
    const icon = (name) => Gio.FileIcon.new(directory.get_child(name));
    this._activeIcon = icon("tray-active.png");
    this._pausedIcon = icon("tray-paused.png");

    this._settings = this._button.menu.addAction("", () =>
      onAction("settings"),
    );
    this._toggle = this._button.menu.addAction("", () => onAction("toggle"));
    this._quit = this._button.menu.addAction("", () => onAction("quit"));
    Main.panel.addToStatusArea("clickey", this._button);
    this.hide();
  }

  setState(labelSettings, labelToggle, labelQuit, paused) {
    this._settings.label.set_text(labelSettings);
    this._toggle.label.set_text(labelToggle);
    this._quit.label.set_text(labelQuit);
    this._icon.gicon = paused ? this._pausedIcon : this._activeIcon;
    this._button.show();
  }

  hide() {
    this._button.hide();
  }

  destroy() {
    this._button.destroy();
  }
}
