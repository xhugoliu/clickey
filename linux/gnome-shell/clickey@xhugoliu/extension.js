import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Meta from "gi://Meta";
import Shell from "gi://Shell";

import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";
import * as Main from "resource:///org/gnome/shell/ui/main.js";

import { Overlay } from "./overlay.js";
import { Panel } from "./panel.js";
import { Pointer } from "./pointer.js";

const BUS_NAME = "io.github.xhugoliu.Clickey.Shell";
const OBJECT_PATH = "/io/github/xhugoliu/Clickey/Shell";

const INTERFACE = `
<node>
  <interface name="${BUS_NAME}">
    <method name="SetShortcuts">
      <arg name="group" type="s" direction="in"/>
      <arg name="bindings" type="a(usb)" direction="in"/>
    </method>
    <method name="SetPanel">
      <arg name="labelSettings" type="s" direction="in"/>
      <arg name="labelToggle" type="s" direction="in"/>
      <arg name="labelQuit" type="s" direction="in"/>
      <arg name="paused" type="b" direction="in"/>
    </method>
    <method name="GetPointerPosition">
      <arg name="x" type="d" direction="out"/>
      <arg name="y" type="d" direction="out"/>
    </method>
    <method name="MovePointer">
      <arg name="x" type="d" direction="in"/>
      <arg name="y" type="d" direction="in"/>
    </method>
    <method name="SetPointerButton">
      <arg name="button" type="u" direction="in"/>
      <arg name="pressed" type="b" direction="in"/>
    </method>
    <method name="SetPointerModifier">
      <arg name="modifier" type="u" direction="in"/>
      <arg name="pressed" type="b" direction="in"/>
    </method>
    <method name="PresentOverlay">
      <arg name="pngBase64" type="s" direction="in"/>
      <arg name="x" type="d" direction="in"/>
      <arg name="y" type="d" direction="in"/>
      <arg name="width" type="d" direction="in"/>
      <arg name="height" type="d" direction="in"/>
    </method>
    <method name="HideOverlay"/>
    <signal name="Shortcut">
      <arg name="id" type="u"/>
    </signal>
    <signal name="PanelAction">
      <arg name="action" type="s"/>
    </signal>
  </interface>
</node>`;

export default class ClickeyExtension extends Extension {
  enable() {
    this._client = null;
    this._clientWatch = null;
    this._panel = null;
    this._pointer = null;
    this._renderer = new Overlay();
    this._activation = new Map();
    this._overlay = new Map();
    this._actions = new Map();
    this._activated = global.display.connect(
      "accelerator-activated",
      (_display, action) => this._handleAccelerator(action),
    );

    this._exported = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
    this._exported.export(Gio.DBus.session, OBJECT_PATH);
    this._busOwner = Gio.bus_own_name_on_connection(
      Gio.DBus.session,
      BUS_NAME,
      Gio.BusNameOwnerFlags.NONE,
      null,
      null,
    );
  }

  disable() {
    Gio.bus_unown_name(this._busOwner);
    this._exported.unexport();
    global.display.disconnect(this._activated);
    this._releaseClient();
  }

  _releaseClient() {
    if (this._clientWatch !== null) {
      Gio.bus_unwatch_name(this._clientWatch);
      this._clientWatch = null;
    }
    this._client = null;
    this._clearBindings(this._overlay);
    this._clearBindings(this._activation);
    this._destroyPointer();
    this._renderer.hide();
    this._panel?.destroy();
    this._panel = null;
  }

  _claimClient(invocation) {
    const sender = invocation.get_sender();
    if (this._client === sender) return true;

    if (this._client !== null) {
      this._error(invocation, "Clickey is already connected");
      return false;
    }

    try {
      const pid = Gio.DBus.session
        .call_sync(
          "org.freedesktop.DBus",
          "/org/freedesktop/DBus",
          "org.freedesktop.DBus",
          "GetConnectionUnixProcessID",
          new GLib.Variant("(s)", [sender]),
          null,
          Gio.DBusCallFlags.NONE,
          1000,
          null,
        )
        .deepUnpack()[0];
      const expected = GLib.build_filenamev([
        GLib.get_user_data_dir(),
        "clickey",
        "clickey",
      ]);
      const attributes = "unix::device,unix::inode";
      const installed = Gio.File.new_for_path(expected).query_info(
        attributes,
        Gio.FileQueryInfoFlags.NONE,
        null,
      );
      const caller = Gio.File.new_for_path(`/proc/${pid}/exe`).query_info(
        attributes,
        Gio.FileQueryInfoFlags.NONE,
        null,
      );
      if (
        installed.get_attribute_as_string("unix::device") !==
          caller.get_attribute_as_string("unix::device") ||
        installed.get_attribute_as_string("unix::inode") !==
          caller.get_attribute_as_string("unix::inode")
      ) {
        this._error(invocation, "Only the Clickey application can connect");
        return false;
      }
    } catch (error) {
      this._error(invocation, `Could not identify Clickey: ${error.message}`);
      return false;
    }

    this._client = sender;
    this._clientWatch = Gio.bus_watch_name_on_connection(
      Gio.DBus.session,
      sender,
      Gio.BusNameWatcherFlags.NONE,
      null,
      () => this._releaseClient(),
    );
    return true;
  }

  _error(invocation, message) {
    invocation.return_dbus_error(`${BUS_NAME}.Error`, message);
  }

  _clearBindings(bindings) {
    for (const binding of bindings.values()) this._releaseBinding(binding);
    bindings.clear();
  }

  _releaseBinding({ action }) {
    Main.wm.allowKeybinding(
      Meta.external_binding_name_for_action(action),
      Shell.ActionMode.NONE,
    );
    global.display.ungrab_accelerator(action);
    this._actions.delete(action);
  }

  _handleAccelerator(action) {
    const id = this._actions.get(action);
    if (id !== undefined) this._emit("Shortcut", new GLib.Variant("(u)", [id]));
  }

  _emit(name, params) {
    if (this._client !== null)
      Gio.DBus.session.emit_signal(
        this._client,
        OBJECT_PATH,
        BUS_NAME,
        name,
        params,
      );
  }

  _grabBinding(id, accelerator, canRepeat) {
    const flags = canRepeat
      ? Meta.KeyBindingFlags.NONE
      : Meta.KeyBindingFlags.IGNORE_AUTOREPEAT;
    const action = global.display.grab_accelerator(accelerator, flags);
    if (action === Meta.KeyBindingAction.NONE) return null;

    const name = Meta.external_binding_name_for_action(action);
    Main.wm.allowKeybinding(name, Shell.ActionMode.NORMAL);
    this._actions.set(action, id);
    return { accelerator, action, canRepeat };
  }

  SetShortcutsAsync([group, entries], invocation) {
    if (!this._claimClient(invocation)) return;

    const current = group === "activation" ? this._activation : this._overlay;
    if (
      (group !== "activation" && group !== "overlay") ||
      (group === "activation" && entries.length > 1) ||
      new Set(entries.map(([id]) => id)).size !== entries.length
    ) {
      this._error(invocation, "Invalid shortcut group");
      return;
    }

    const requested = new Map();
    const added = new Map();
    const replaced = new Map();
    for (const [id, accelerator, canRepeat] of entries) {
      const existing = current.get(id);
      if (existing?.accelerator === accelerator) {
        if (existing.canRepeat === canRepeat) {
          requested.set(id, existing);
          continue;
        }
        this._releaseBinding(existing);
        replaced.set(id, existing);
      }

      const binding = this._grabBinding(id, accelerator, canRepeat);
      if (!binding) {
        this._clearBindings(added);
        for (const [oldId, old] of replaced) {
          const restored = this._grabBinding(
            oldId,
            old.accelerator,
            old.canRepeat,
          );
          if (restored) current.set(oldId, restored);
          else current.delete(oldId);
        }
        this._error(
          invocation,
          `GNOME could not register shortcut ${accelerator}`,
        );
        return;
      }
      added.set(id, binding);
      requested.set(id, binding);
    }

    for (const [id, binding] of current) {
      if (!replaced.has(id) && requested.get(id) !== binding)
        this._releaseBinding(binding);
    }
    current.clear();
    for (const [id, binding] of requested) current.set(id, binding);
    if (group === "overlay" && current.size === 0) {
      this._pointer?.releaseInputs();
      this._renderer.hide();
    }
    invocation.return_value(null);
  }

  _destroyPointer() {
    this._pointer?.destroy();
    this._pointer = null;
  }

  _clientCall(invocation, interactive, operation) {
    if (this._client !== invocation.get_sender()) {
      this._error(invocation, "Clickey is not connected");
      return;
    }
    if (
      interactive &&
      (Main.actionMode !== Shell.ActionMode.NORMAL || this._overlay.size === 0)
    ) {
      this._error(invocation, "The Clickey overlay is not active");
      return;
    }
    try {
      invocation.return_value(operation());
    } catch (error) {
      this._error(invocation, error.message);
    }
  }

  _pointerCall(invocation, interactive, operation) {
    this._clientCall(invocation, interactive, () => {
      this._pointer ??= new Pointer();
      return operation(this._pointer);
    });
  }

  PresentOverlayAsync([pngBase64, x, y, width, height], invocation) {
    this._clientCall(invocation, true, () => {
      this._renderer.present(pngBase64, x, y, width, height);
      return null;
    });
  }

  HideOverlayAsync(_args, invocation) {
    this._clientCall(invocation, false, () => {
      this._renderer.hide();
      return null;
    });
  }

  GetPointerPositionAsync(_args, invocation) {
    this._pointerCall(
      invocation,
      false,
      (pointer) => new GLib.Variant("(dd)", pointer.getPosition()),
    );
  }

  MovePointerAsync([x, y], invocation) {
    this._pointerCall(invocation, true, (pointer) => {
      pointer.move(x, y);
      return null;
    });
  }

  SetPointerButtonAsync([button, pressed], invocation) {
    this._pointerCall(invocation, pressed, (pointer) => {
      pointer.setButton(button, pressed);
      return null;
    });
  }

  SetPointerModifierAsync([modifier, pressed], invocation) {
    this._pointerCall(invocation, pressed, (pointer) => {
      pointer.setModifier(modifier, pressed);
      return null;
    });
  }

  SetPanelAsync([labelSettings, labelToggle, labelQuit, paused], invocation) {
    if (!this._claimClient(invocation)) return;
    if (this._panel === null) {
      this._panel = new Panel((action) =>
        this._emit("PanelAction", new GLib.Variant("(s)", [action])),
      );
    }
    this._panel.setState(labelSettings, labelToggle, labelQuit, paused);
    invocation.return_value(null);
  }
}
