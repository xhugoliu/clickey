import Clutter from "gi://Clutter";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Meta from "gi://Meta";
import Shell from "gi://Shell";
import St from "gi://St";

import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";
import * as Main from "resource:///org/gnome/shell/ui/main.js";

import { Overlay } from "./overlay.js";
import { Panel } from "./panel.js";
import { Pointer } from "./pointer.js";

const BUS_NAME = "io.github.xhugoliu.Clickey.Shell";
const OBJECT_PATH = "/io/github/xhugoliu/Clickey/Shell";

const MODIFIER_CONTROL = 1 << 0;
const MODIFIER_ALT = 1 << 1;
const MODIFIER_SHIFT = 1 << 2;
const MODIFIER_SUPER = 1 << 3;

const UNSHIFTED_KEYVALS = new Map([
  [Clutter.KEY_ISO_Left_Tab, Clutter.KEY_Tab],
  [Clutter.KEY_exclam, Clutter.KEY_1],
  [Clutter.KEY_at, Clutter.KEY_2],
  [Clutter.KEY_numbersign, Clutter.KEY_3],
  [Clutter.KEY_dollar, Clutter.KEY_4],
  [Clutter.KEY_percent, Clutter.KEY_5],
  [Clutter.KEY_asciicircum, Clutter.KEY_6],
  [Clutter.KEY_ampersand, Clutter.KEY_7],
  [Clutter.KEY_asterisk, Clutter.KEY_8],
  [Clutter.KEY_parenleft, Clutter.KEY_9],
  [Clutter.KEY_parenright, Clutter.KEY_0],
  [Clutter.KEY_asciitilde, Clutter.KEY_grave],
  [Clutter.KEY_underscore, Clutter.KEY_minus],
  [Clutter.KEY_plus, Clutter.KEY_equal],
  [Clutter.KEY_braceleft, Clutter.KEY_bracketleft],
  [Clutter.KEY_braceright, Clutter.KEY_bracketright],
  [Clutter.KEY_bar, Clutter.KEY_backslash],
  [Clutter.KEY_colon, Clutter.KEY_semicolon],
  [Clutter.KEY_quotedbl, Clutter.KEY_apostrophe],
  [Clutter.KEY_less, Clutter.KEY_comma],
  [Clutter.KEY_greater, Clutter.KEY_period],
  [Clutter.KEY_question, Clutter.KEY_slash],
]);

function normalizeModifiers(state) {
  let modifiers = 0;
  if (state & Clutter.ModifierType.CONTROL_MASK) modifiers |= MODIFIER_CONTROL;
  if (state & Clutter.ModifierType.MOD1_MASK) modifiers |= MODIFIER_ALT;
  if (state & Clutter.ModifierType.SHIFT_MASK) modifiers |= MODIFIER_SHIFT;
  if (
    state &
    (Clutter.ModifierType.SUPER_MASK |
      Clutter.ModifierType.MOD4_MASK |
      Clutter.ModifierType.META_MASK)
  ) {
    modifiers |= MODIFIER_SUPER;
  }
  return modifiers;
}

function resolveKeyval(keyName) {
  const raw =
    Clutter[`KEY_${keyName}`] ??
    (keyName.startsWith("XF86")
      ? Clutter[`KEY_${keyName.slice(4)}`]
      : undefined);
  if (typeof raw !== "number") return null;
  return Clutter.keyval_to_lower(raw);
}

function parseAccelerator(accelerator) {
  let rest = accelerator.trim();
  let modifiers = 0;
  while (rest.startsWith("<")) {
    const end = rest.indexOf(">");
    if (end <= 1) return null;
    const token = rest.slice(1, end).toLowerCase();
    rest = rest.slice(end + 1);
    switch (token) {
      case "control":
      case "ctrl":
        modifiers |= MODIFIER_CONTROL;
        break;
      case "alt":
        modifiers |= MODIFIER_ALT;
        break;
      case "shift":
        modifiers |= MODIFIER_SHIFT;
        break;
      case "super":
      case "meta":
        modifiers |= MODIFIER_SUPER;
        break;
      default:
        return null;
    }
  }
  if (!rest) return null;
  const keyval = resolveKeyval(rest);
  if (keyval === null) return null;
  return { keyval, modifiers };
}

function bindingKey(keyval, modifiers) {
  return `${modifiers}:${keyval}`;
}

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
    this._activationByKey = new Map();
    this._overlay = new Map();
    this._overlayByKey = new Map();
    this._actions = new Map();
    this._modalActor = null;
    this._modalGrab = null;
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
    this._releaseModal();
    this._overlay.clear();
    this._overlayByKey.clear();
    this._clearBindings(this._activation);
    this._activationByKey.clear();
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

  _acquireModal() {
    if (this._modalGrab !== null) return true;
    if (Main.actionMode !== Shell.ActionMode.NORMAL) return false;

    const actor = new St.Widget({
      name: "clickey-modal",
      reactive: true,
      can_focus: true,
      opacity: 0,
      x: 0,
      y: 0,
      width: 1,
      height: 1,
    });
    Main.uiGroup.add_child(actor);
    const grab = Main.pushModal(actor, { actionMode: Shell.ActionMode.NONE });
    if (!grab) {
      actor.destroy();
      return false;
    }

    actor.connect("key-press-event", (_actor, event) =>
      this._handleModalKeyPress(event),
    );
    actor.connect("key-release-event", () => Clutter.EVENT_STOP);
    actor.connect("destroy", () => {
      if (this._modalActor === actor) {
        this._modalActor = null;
        this._modalGrab = null;
      }
    });
    this._modalActor = actor;
    this._modalGrab = grab;
    return true;
  }

  _releaseModal() {
    const grab = this._modalGrab;
    const actor = this._modalActor;
    this._modalGrab = null;
    this._modalActor = null;

    if (grab !== null) {
      try {
        Main.popModal(grab);
      } catch {
        // Actor destruction may have already dismissed the modal grab.
      }
    }
    actor?.destroy();
  }

  _findModalBinding(keyval, modifiers) {
    const key = bindingKey(keyval, modifiers);
    return (
      this._activationByKey.get(key) ?? this._overlayByKey.get(key) ?? null
    );
  }

  _handleModalKeyPress(event) {
    const modifiers = normalizeModifiers(event.get_state());
    const rawKeyval = event.get_key_symbol();
    const keyval = Clutter.keyval_to_lower(rawKeyval);
    let binding = this._findModalBinding(keyval, modifiers);
    if (
      binding === null &&
      (modifiers & MODIFIER_SHIFT) !== 0 &&
      UNSHIFTED_KEYVALS.has(rawKeyval)
    ) {
      const unshifted = Clutter.keyval_to_lower(
        UNSHIFTED_KEYVALS.get(rawKeyval),
      );
      binding = this._findModalBinding(unshifted, modifiers);
    }

    if (binding !== null) {
      const repeated =
        (event.get_flags() & Clutter.EventFlags.FLAG_REPEATED) !== 0;
      if (!repeated || binding.canRepeat) {
        this._emit("Shortcut", new GLib.Variant("(u)", [binding.id]));
      }
    }
    return Clutter.EVENT_STOP;
  }

  _rebuildKeyIndex(bindings, index) {
    index.clear();
    for (const binding of bindings.values()) {
      if (binding.keyval !== null) {
        index.set(bindingKey(binding.keyval, binding.modifiers), binding);
      }
    }
  }

  _grabBinding(id, accelerator, canRepeat) {
    const parsed = parseAccelerator(accelerator);
    const flags = canRepeat
      ? Meta.KeyBindingFlags.NONE
      : Meta.KeyBindingFlags.IGNORE_AUTOREPEAT;
    const action = global.display.grab_accelerator(accelerator, flags);
    if (action === Meta.KeyBindingAction.NONE) return null;

    const name = Meta.external_binding_name_for_action(action);
    Main.wm.allowKeybinding(name, Shell.ActionMode.NORMAL);
    this._actions.set(action, id);
    return {
      id,
      accelerator,
      action,
      canRepeat,
      keyval: parsed?.keyval ?? null,
      modifiers: parsed?.modifiers ?? 0,
    };
  }

  _setOverlayShortcuts(entries, invocation) {
    if (entries.length === 0) {
      this._releaseModal();
      this._overlay.clear();
      this._overlayByKey.clear();
      this._pointer?.releaseInputs();
      this._renderer.hide();
      invocation.return_value(null);
      return;
    }

    const requested = new Map();
    const index = new Map();
    for (const [id, accelerator, canRepeat] of entries) {
      const parsed = parseAccelerator(accelerator);
      if (!parsed) {
        this._error(
          invocation,
          `GNOME could not parse shortcut ${accelerator}`,
        );
        return;
      }
      const binding = {
        id,
        accelerator,
        canRepeat,
        keyval: parsed.keyval,
        modifiers: parsed.modifiers,
      };
      requested.set(id, binding);
      index.set(bindingKey(binding.keyval, binding.modifiers), binding);
    }

    if (!this._acquireModal()) {
      this._error(invocation, "GNOME could not grab keyboard input");
      return;
    }

    this._overlay = requested;
    this._overlayByKey = index;
    invocation.return_value(null);
  }

  SetShortcutsAsync([group, entries], invocation) {
    if (!this._claimClient(invocation)) return;

    if (
      (group !== "activation" && group !== "overlay") ||
      (group === "activation" && entries.length > 1) ||
      new Set(entries.map(([id]) => id)).size !== entries.length
    ) {
      this._error(invocation, "Invalid shortcut group");
      return;
    }

    if (group === "overlay") {
      this._setOverlayShortcuts(entries, invocation);
      return;
    }

    const current = this._activation;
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
        this._rebuildKeyIndex(current, this._activationByKey);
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
    this._rebuildKeyIndex(current, this._activationByKey);
    invocation.return_value(null);
  }

  _destroyPointer() {
    this._pointer?.destroy();
    this._pointer = null;
  }

  _clientCall(invocation, mode, operation) {
    if (this._client !== invocation.get_sender()) {
      this._error(invocation, "Clickey is not connected");
      return;
    }
    if (
      mode === "overlay" &&
      (this._overlay.size === 0 ||
        (this._modalGrab === null &&
          Main.actionMode !== Shell.ActionMode.NORMAL))
    ) {
      this._error(invocation, "The Clickey overlay is not active");
      return;
    }
    if (
      mode === "pointer" &&
      (this._overlay.size === 0 ||
        this._modalGrab !== null ||
        Main.actionMode !== Shell.ActionMode.NORMAL)
    ) {
      this._error(
        invocation,
        "The Clickey overlay is not ready for pointer input",
      );
      return;
    }
    try {
      invocation.return_value(operation());
    } catch (error) {
      this._error(invocation, error.message);
    }
  }

  _pointerCall(invocation, mode, operation) {
    this._clientCall(invocation, mode, () => {
      this._pointer ??= new Pointer();
      return operation(this._pointer);
    });
  }

  PresentOverlayAsync([pngBase64, x, y, width, height], invocation) {
    this._clientCall(invocation, "overlay", () => {
      this._renderer.present(pngBase64, x, y, width, height);
      return null;
    });
  }

  HideOverlayAsync(_args, invocation) {
    this._clientCall(invocation, "none", () => {
      this._releaseModal();
      this._renderer.hide();
      return null;
    });
  }

  GetPointerPositionAsync(_args, invocation) {
    this._pointerCall(
      invocation,
      "none",
      (pointer) => new GLib.Variant("(dd)", pointer.getPosition()),
    );
  }

  MovePointerAsync([x, y], invocation) {
    this._pointerCall(invocation, "pointer", (pointer) => {
      pointer.move(x, y);
      return null;
    });
  }

  SetPointerButtonAsync([button, pressed], invocation) {
    this._pointerCall(invocation, pressed ? "pointer" : "none", (pointer) => {
      pointer.setButton(button, pressed);
      return null;
    });
  }

  SetPointerModifierAsync([modifier, pressed], invocation) {
    this._pointerCall(invocation, pressed ? "pointer" : "none", (pointer) => {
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
