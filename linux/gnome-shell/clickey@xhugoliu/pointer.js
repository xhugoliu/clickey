import Clutter from "gi://Clutter";
import GLib from "gi://GLib";

const MODIFIER_KEYS = [
  Clutter.KEY_Control_L,
  Clutter.KEY_Super_L,
  Clutter.KEY_Shift_L,
];

export class Pointer {
  getPosition() {
    return global.get_pointer().slice(0, 2);
  }

  move(x, y) {
    if (!Number.isFinite(x) || !Number.isFinite(y))
      throw new Error("Invalid pointer position");
    this._getPointerDevice().notify_absolute_motion(
      GLib.get_monotonic_time(),
      x,
      y,
    );
  }

  setButton(button, pressed) {
    if (button < 1 || button > 3) throw new Error("Unsupported pointer button");
    this._buttons ??= new Set();
    if (pressed === this._buttons.has(button)) return;
    this._getPointerDevice().notify_button(
      GLib.get_monotonic_time(),
      button,
      pressed ? Clutter.ButtonState.PRESSED : Clutter.ButtonState.RELEASED,
    );
    if (pressed) this._buttons.add(button);
    else this._buttons.delete(button);
  }

  setModifier(modifier, pressed) {
    const key = MODIFIER_KEYS[modifier];
    if (key === undefined) throw new Error("Unsupported pointer modifier");
    this._modifiers ??= new Set();
    if (pressed === this._modifiers.has(modifier)) return;
    this._keyboardDevice ??= this._getSeat().create_virtual_device(
      Clutter.InputDeviceType.KEYBOARD_DEVICE,
    );
    this._keyboardDevice.notify_keyval(
      GLib.get_monotonic_time(),
      key,
      pressed ? Clutter.KeyState.PRESSED : Clutter.KeyState.RELEASED,
    );
    if (pressed) this._modifiers.add(modifier);
    else this._modifiers.delete(modifier);
  }

  releaseInputs() {
    for (const button of this._buttons ?? []) this.setButton(button, false);
    for (const modifier of this._modifiers ?? [])
      this.setModifier(modifier, false);
  }

  destroy() {
    this.releaseInputs();
    this._pointerDevice = null;
    this._keyboardDevice = null;
  }

  _getSeat() {
    return global.stage.context.get_backend().get_default_seat();
  }

  _getPointerDevice() {
    this._pointerDevice ??= this._getSeat().create_virtual_device(
      Clutter.InputDeviceType.POINTER_DEVICE,
    );
    return this._pointerDevice;
  }
}
