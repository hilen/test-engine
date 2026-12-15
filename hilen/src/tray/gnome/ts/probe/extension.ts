import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

// Reads the state of a test shell and clicks in it, for the test of the
// hilen tray extension. Never installed outside that test.
const INTERFACE = `<node>
  <interface name="io.github.hilen.TrayProbe">
    <method name="State">
      <arg name="json" type="s" direction="out"/>
    </method>
    <method name="Click">
      <arg name="x" type="d" direction="in"/>
      <arg name="y" type="d" direction="in"/>
    </method>
    <method name="HoldTray"/>
    <method name="ReleaseTray"/>
  </interface>
</node>`;

const TRAY_UUID = 'hilen-tray@hilen.github.io';

// The private steps that turn an extension off and on and keep it in the
// list of turned on ones. Between them the tray extension is where it is at
// a login before the shell gets to it: turned on, inactive, not on D-Bus.
interface ExtensionSteps {
    _callExtensionDisable(uuid: string): Promise<void>;
    _callExtensionEnable(uuid: string): Promise<void>;
}

function steps(): ExtensionSteps {
    return Main.extensionManager as unknown as ExtensionSteps;
}

function answer(step: Promise<void>, invocation: Gio.DBusMethodInvocation) {
    step.then(() => invocation.return_value(null), (error: unknown) =>
        invocation.return_dbus_error('org.freedesktop.DBus.Error.Failed', String(error)));
}

class Probe {
    private pointer = Clutter.get_default_backend().get_default_seat()
        .create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
    // A headless shell has no keyboard, so no app there gets the keyboard
    // focus, and a tray panel closes on its loss.
    private keyboard = Clutter.get_default_backend().get_default_seat()
        .create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
    private dbus = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
    private nameId: number;

    constructor() {
        this.dbus.export(Gio.DBus.session, '/io/github/hilen/TrayProbe');
        this.nameId = Gio.bus_own_name_on_connection(Gio.DBus.session, 'io.github.hilen.TrayProbe',
            Gio.BusNameOwnerFlags.NONE, null, null);
    }

    destroy() {
        Gio.bus_unown_name(this.nameId);
        this.dbus.unexport();
        this.pointer.run_dispose();
        this.keyboard.run_dispose();
    }

    State(): string {
        const windows = global.get_window_actors().flatMap(actor => {
            const window = actor.meta_window;
            if (!window)
                return [];
            const frame = window.get_frame_rect();
            return {
                title: window.get_title(),
                pid: window.get_pid(),
                skipTaskbar: window.is_skip_taskbar(),
                above: window.is_above(),
                focused: window.has_focus(),
                x: frame.x,
                y: frame.y,
                width: frame.width,
                height: frame.height,
            };
        });
        const icons = Object.entries(Main.panel.statusArea)
            .filter(([role]) => role.startsWith('hilen-tray '))
            .map(([role, button]) => {
                const [x, y] = button.get_transformed_position();
                const [width, height] = button.get_transformed_size();
                return {role, visible: button.visible, x, y, width, height};
            })
            // A new icon has no place until the next layout, and JSON writes
            // its NaN as null.
            .filter(icon => [icon.x, icon.y, icon.width, icon.height].every(Number.isFinite));
        return JSON.stringify({windows, icons});
    }

    HoldTrayAsync(_args: [], invocation: Gio.DBusMethodInvocation) {
        answer(steps()._callExtensionDisable(TRAY_UUID), invocation);
    }

    ReleaseTrayAsync(_args: [], invocation: Gio.DBusMethodInvocation) {
        answer(steps()._callExtensionEnable(TRAY_UUID), invocation);
    }

    Click(x: number, y: number) {
        const time = GLib.get_monotonic_time();
        this.pointer.notify_absolute_motion(time, x, y);
        this.pointer.notify_button(time, Clutter.BUTTON_PRIMARY, Clutter.ButtonState.PRESSED);
        this.pointer.notify_button(time + 50_000, Clutter.BUTTON_PRIMARY, Clutter.ButtonState.RELEASED);
    }
}

export default class HilenTrayProbeExtension extends Extension {
    private probe: Probe | null = null;

    enable() {
        this.probe = new Probe();
    }

    disable() {
        this.probe?.destroy();
        this.probe = null;
    }
}
