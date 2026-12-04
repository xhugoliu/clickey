import Cogl from "gi://Cogl";
import GdkPixbuf from "gi://GdkPixbuf";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import St from "gi://St";

import * as Main from "resource:///org/gnome/shell/ui/main.js";

export class Overlay {
  constructor() {
    this._actor = null;
  }

  present(png, x, y, width, height) {
    const data = GLib.Bytes.new(GLib.base64_decode(png));
    const stream = Gio.MemoryInputStream.new_from_bytes(data);
    const image = GdkPixbuf.Pixbuf.new_from_stream(stream, null);
    const context = global.stage.context.get_backend().get_cogl_context();
    const content = St.ImageContent.new_with_preferred_size(width, height);
    const format = image.get_has_alpha()
      ? Cogl.PixelFormat.RGBA_8888
      : Cogl.PixelFormat.RGB_888;
    content.set_bytes(
      context,
      image.read_pixel_bytes(),
      format,
      image.get_width(),
      image.get_height(),
      image.get_rowstride(),
    );

    if (!this._actor) {
      this._actor = new St.Widget({
        name: "clickey-overlay",
        reactive: false,
        can_focus: false,
      });
      Main.uiGroup.add_child(this._actor);
    }
    this._actor.set_position(x, y);
    this._actor.set_size(width, height);
    this._actor.set_content(content);
  }

  hide() {
    this._actor?.destroy();
    this._actor = null;
  }
}
