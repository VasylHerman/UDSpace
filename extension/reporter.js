// Reports windows, applications and monitors to UDSpace.
//
// It reads the shell and describes what it finds in the terms of `reports.js`, which decides
// what is new. It never waits: everything is a signal handler or a timer of the main loop.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import { minimize } from './actions.js';
import { RELEASE_LIMIT_MS, isPointerGrab, releasePause } from './pointer.js';
import { Reports, appIdOf, enumName, monitorNames, windowState } from './reports.js';

/** @typedef {import('./reports.js').Window} Window */
/** @typedef {import('./reports.js').Monitor} Monitor */
/** @typedef {import('./reports.js').Frame} Frame */
/** @typedef {import('./reports.js').MonitorName} MonitorName */
/** @typedef {import('./hidden.js').Hidden} Hidden */
/** @typedef {{ disconnect(id: number): void }} Connected */

/**
 * How long a frame must stay the same before it is reported, in milliseconds. A window takes a
 * frame a moment after it was asked for, and a drag or a resize changes it many times a second.
 */
export const SETTLE_MS = 100;

/**
 * How long a window that was given a frame may take to start changing, in milliseconds. A
 * window that has not changed by then refused the frame, and the frame it has is reported.
 */
export const FIRST_CHANGE_MS = 500;

/**
 * How often the parents of the windows are looked at, in milliseconds. The shell has no signal
 * for a window that gets or loses its parent after it was shown, on Wayland or on X11, and no
 * property to watch: GNOME 46 to 50 were checked.
 */
export const PARENT_CHECK_MS = 1000;

/**
 * How long a window the extension hid and someone else showed may take to get focus, in
 * milliseconds. The window switcher and the overview show a window and focus it at once; an
 * application that shows its own window does not focus it, and the window is hidden again.
 */
export const FOCUS_WAIT_MS = 250;

/** The signals of the window properties that change its description or its state. */
const WINDOW_NOTIFICATIONS = [
    'notify::title',
    'notify::wm-class',
    'notify::gtk-application-id',
    'notify::window-type',
];
const STATE_NOTIFICATIONS = [
    'notify::fullscreen',
    'notify::maximized-horizontally',
    'notify::maximized-vertically',
];

/** What the reporter keeps for one window of the shell. */
class Tracked {
    /** @param {Meta.Window} window */
    constructor(window) {
        this.window = window;
    }

    /** @type {number[]} */
    signals = [];
    /** The timer that reports the window once the shell is done creating it. */
    openTimer = 0;
    /** The timer that reports the frame once it stopped changing. */
    settleTimer = 0;
    /** The timer that hides the window again when it was shown by someone else and got no focus. */
    focusTimer = 0;
    /** The user holds the window with the pointer. */
    held = false;
    /** The timer that reports the window let go once its frame stopped changing. */
    releaseTimer = 0;
    /** Where the pointer was when the window was let go. */
    pointer = { x: 0, y: 0 };
    /** When the window let go is reported at the latest, in milliseconds of the monotonic clock. */
    releaseBy = 0;
}

/**
 * Follows every window and monitor of the shell and sends what changes. {@link Reporter.stop}
 * disconnects every signal and removes every timer.
 */
export class Reporter {
    /** @type {(line: string) => void} */
    #send;
    /** @type {Hidden} */
    #hidden;
    #reports = new Reports();
    /** @type {Map<Meta.Window, Tracked>} */
    #tracked = new Map();
    /** @type {Array<[Connected, number]>} */
    #signals = [];
    #tracker = Shell.WindowTracker.get_default();
    #monitors = new Monitors(() => this.#namesArrived());
    /** A snapshot was asked for while the names of the monitors were not known yet. */
    #snapshotWanted = false;
    /** The timer that looks at the parents of the windows. */
    #parentTimer = 0;
    /** Focus reports are held back: a batch of orders is carried out. */
    #holding = false;

    /**
     * @param {(line: string) => void} send - sends one whole line to UDSpace
     * @param {Hidden} hidden - the windows the extension hid, which are reported as not
     *   minimized
     */
    constructor(send, hidden) {
        this.#send = send;
        this.#hidden = hidden;
    }

    /** Starts following the shell. */
    start() {
        const display = global.display;
        this.#connect(display, 'window-created', (_display, window) => this.#track(window, true));
        this.#connect(display, 'notify::focus-window', () => this.#reportFocus());
        this.#connect(display, 'workareas-changed', () => this.#reportMonitors());
        this.#connect(display, 'grab-op-begin', (_display, window, op) => this.#grabbed(window, op));
        this.#connect(display, 'grab-op-end', (_display, window) => this.#letGo(window));
        this.#connect(Main.layoutManager, 'monitors-changed', () => {
            this.#monitors.refresh();
            this.#reportMonitors();
        });
        this.#monitors.refresh();
        this.#connect(this.#tracker, 'tracked-windows-changed', () => this.#describeAll());
        this.#parentTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT_IDLE, PARENT_CHECK_MS, () => {
            this.#checkParents();
            return GLib.SOURCE_CONTINUE;
        });
        for (const window of this.#windows())
            this.#track(window, false);
    }

    /** Stops following the shell. Nothing is reported afterwards. */
    stop() {
        for (const [object, id] of this.#signals)
            object.disconnect(id);
        this.#signals = [];
        if (this.#parentTimer !== 0) {
            GLib.source_remove(this.#parentTimer);
            this.#parentTimer = 0;
        }
        for (const tracked of this.#tracked.values())
            this.#untrack(tracked);
        this.#tracked.clear();
        this.#monitors.stop();
        this.#snapshotWanted = false;
        this.#reports = new Reports();
    }

    /** Sends the snapshot of everything the shell shows: the answer to `send_snapshot`. */
    sendSnapshot() {
        if (!this.#monitors.ready) {
            this.#snapshotWanted = true;
            return;
        }
        this.#snapshotWanted = false;
        const windows = [...this.#tracked.values()].map(tracked => {
            this.#clearTimer(tracked, 'openTimer');
            this.#clearTimer(tracked, 'settleTimer');
            // UDSpace starts again from the snapshot and holds no window: a window held now is
            // taken again only by the next grab.
            this.#clearTimer(tracked, 'releaseTimer');
            tracked.held = false;
            return this.#describe(tracked.window);
        });
        const focus = global.display.focus_window;
        this.#sendAll(this.#reports.snapshot(
            this.#monitors.describe(), windows, focus ? windowId(focus) : null));
    }

    /**
     * UDSpace asked for a frame and the window was given it. The frame the window really takes
     * is reported once it stopped changing, when it is not this one. A minimized window takes
     * its frame only when it is shown, and is reported then.
     *
     * @param {Meta.Window} window
     * @param {Frame} frame
     */
    placed(window, frame) {
        const tracked = this.#tracked.get(window);
        if (tracked === undefined)
            return;
        this.#reports.asked(windowId(window), frame);
        if (!window.minimized)
            this.#settle(tracked, FIRST_CHANGE_MS);
    }

    /** Holds back focus reports while a batch of orders is carried out. */
    hold() {
        this.#holding = true;
    }

    /**
     * A batch of orders was carried out. When `report`, the focus is reported as the user moved
     * it; else the window with focus now is the one UDSpace knows of, and nothing is reported.
     *
     * @param {boolean} report
     */
    release(report) {
        this.#holding = false;
        if (report) {
            this.#reportFocus();
            return;
        }
        const focus = global.display.focus_window;
        this.#reports.assumeFocus(focus ? windowId(focus) : null);
    }

    /**
     * A window the extension hid was shown again. It takes the frame asked for while it was
     * hidden now, and that frame is reported once it stopped changing.
     *
     * @param {Meta.Window} window
     */
    shown(window) {
        const tracked = this.#tracked.get(window);
        if (tracked !== undefined)
            this.#settle(tracked, FIRST_CHANGE_MS);
    }

    /**
     * @param {Connected & { connect(name: string, handler: (...args: any[]) => void): number }} object
     * @param {string} name
     * @param {(...args: any[]) => void} handler
     */
    #connect(object, name, handler) {
        this.#signals.push([object, object.connect(name, handler)]);
    }

    /** Every window of the shell, on every workspace. @returns {Meta.Window[]} */
    #windows() {
        return global.get_window_actors().map(actor => actor.get_meta_window())
            .filter(/** @returns {window is Meta.Window} */ window => window !== null);
    }

    /**
     * Starts following a window.
     *
     * @param {Meta.Window} window
     * @param {boolean} isNew - just created: it is reported once the shell has set it up, when
     *   its application and kind are known
     */
    #track(window, isNew) {
        if (this.#tracked.has(window))
            return;
        const tracked = new Tracked(window);
        this.#tracked.set(window, tracked);
        const on = (/** @type {string} */ name, /** @type {() => void} */ handler) =>
            tracked.signals.push(window.connect(name, handler));
        on('unmanaged', () => this.#closed(tracked));
        on('size-changed', () => this.#settle(tracked));
        on('position-changed', () => this.#settle(tracked));
        for (const name of WINDOW_NOTIFICATIONS)
            on(name, () => this.#sendAll(this.#reports.changed(this.#describe(window))));
        // A window the extension hid and that the user shows through the shell, as by picking it
        // in the window switcher, is not hidden by the extension any more.
        on('notify::minimized', () => {
            if (this.#hidden.minimizedChanged(windowId(window), window.minimized))
                this.#waitForFocus(tracked);
            this.#reportState(window);
        });
        for (const name of STATE_NOTIFICATIONS)
            on(name, () => this.#reportState(window));
        if (!isNew) {
            this.#open(tracked);
            return;
        }
        tracked.openTimer = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            tracked.openTimer = 0;
            this.#open(tracked);
            return GLib.SOURCE_REMOVE;
        });
    }

    /**
     * A window the extension hid was shown by someone else. When it gets focus in a moment, the
     * user picked it; when it does not, its application showed it, and it is hidden again.
     *
     * @param {Tracked} tracked
     */
    #waitForFocus(tracked) {
        this.#clearTimer(tracked, 'focusTimer');
        tracked.focusTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, FOCUS_WAIT_MS, () => {
            tracked.focusTimer = 0;
            if (this.#hidden.waitOver(windowId(tracked.window)) && !tracked.window.minimized)
                minimize(tracked.window);
            return GLib.SOURCE_REMOVE;
        });
    }

    /**
     * The shell started a grab of a window. One the user makes with the pointer is reported; a
     * window let go a moment ago is reported as let go first.
     *
     * @param {Meta.Window | null} window
     * @param {number} op - a `Meta.GrabOp`
     */
    #grabbed(window, op) {
        const tracked = window ? this.#tracked.get(window) : undefined;
        if (tracked === undefined || !isPointerGrab(op))
            return;
        for (const other of this.#tracked.values()) {
            if (other.releaseTimer !== 0) {
                this.#clearTimer(other, 'releaseTimer');
                this.#reportReleased(other);
            }
        }
        const lines = this.#reports.grabbed(windowId(tracked.window));
        tracked.held = lines.length > 0;
        this.#sendAll(lines);
    }

    /**
     * The shell ended a grab of a window. A window the user held is reported as let go once its
     * frame stopped changing: an application takes its last size a moment after the button is
     * up. The place of the pointer is the one at the end of the grab.
     *
     * @param {Meta.Window | null} window
     */
    #letGo(window) {
        const tracked = window ? this.#tracked.get(window) : undefined;
        if (tracked === undefined || !tracked.held)
            return;
        tracked.held = false;
        const [x, y] = global.get_pointer();
        tracked.pointer = { x, y };
        tracked.releaseBy = now() + RELEASE_LIMIT_MS;
        this.#clearTimer(tracked, 'settleTimer');
        this.#waitForRelease(tracked);
    }

    /**
     * Reports the window let go when its frame has not changed for {@link SETTLE_MS}, and at
     * the latest {@link RELEASE_LIMIT_MS} after the button went up, with the frame it has then:
     * until then UDSpace leaves the window where it is.
     *
     * @param {Tracked} tracked
     */
    #waitForRelease(tracked) {
        this.#clearTimer(tracked, 'releaseTimer');
        const pause = releasePause(now(), tracked.releaseBy, SETTLE_MS);
        tracked.releaseTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, pause, () => {
            tracked.releaseTimer = 0;
            this.#reportReleased(tracked);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** @param {Tracked} tracked */
    #reportReleased(tracked) {
        this.#clearTimer(tracked, 'settleTimer');
        const { x, y } = tracked.pointer;
        this.#sendAll(this.#reports.released(windowId(tracked.window), frameOf(tracked.window), x, y));
    }

    /** @param {Meta.Window} window */
    #describe(window) {
        return describe(window, this.#tracker, this.#hidden);
    }

    /** @param {Meta.Window} window */
    #reportState(window) {
        this.#sendAll(this.#reports.state(windowId(window), stateOf(window, this.#hidden)));
    }

    /** @param {Tracked} tracked */
    #open(tracked) {
        this.#sendAll(this.#reports.opened(this.#describe(tracked.window)));
    }

    /** @param {Tracked} tracked */
    #closed(tracked) {
        const id = windowId(tracked.window);
        this.#hidden.closed(id);
        this.#untrack(tracked);
        this.#tracked.delete(tracked.window);
        this.#sendAll(this.#reports.closed(id));
    }

    /**
     * The frame of a window changed, or was asked for: it is reported when it has not changed
     * for `pause`.
     *
     * @param {Tracked} tracked
     * @param {number} [pause] - milliseconds, {@link SETTLE_MS} unless given
     */
    #settle(tracked, pause = SETTLE_MS) {
        this.#clearTimer(tracked, 'settleTimer');
        // The frame of a window let go a moment ago is reported with it, once it stopped
        // changing.
        if (tracked.releaseTimer !== 0) {
            this.#waitForRelease(tracked);
            return;
        }
        tracked.settleTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, pause, () => {
            tracked.settleTimer = 0;
            this.#sendAll(this.#reports.frame(windowId(tracked.window), frameOf(tracked.window)));
            return GLib.SOURCE_REMOVE;
        });
    }

    /** @param {Tracked} tracked */
    #untrack(tracked) {
        for (const id of tracked.signals)
            tracked.window.disconnect(id);
        tracked.signals = [];
        this.#clearTimer(tracked, 'openTimer');
        this.#clearTimer(tracked, 'settleTimer');
        this.#clearTimer(tracked, 'focusTimer');
        this.#clearTimer(tracked, 'releaseTimer');
    }

    /**
     * @param {Tracked} tracked
     * @param {'openTimer' | 'settleTimer' | 'focusTimer' | 'releaseTimer'} timer
     */
    #clearTimer(tracked, timer) {
        if (tracked[timer] !== 0) {
            GLib.source_remove(tracked[timer]);
            tracked[timer] = 0;
        }
    }

    /** Reports every window whose parent is not the one reported. */
    #checkParents() {
        for (const tracked of this.#tracked.values()) {
            const parent = tracked.window.get_transient_for();
            if (this.#reports.parentDiffers(windowId(tracked.window), parent ? windowId(parent) : undefined))
                this.#sendAll(this.#reports.changed(this.#describe(tracked.window)));
        }
    }

    /** The window tracker matched windows to applications again. */
    #describeAll() {
        for (const tracked of this.#tracked.values())
            this.#sendAll(this.#reports.changed(this.#describe(tracked.window)));
    }

    #reportFocus() {
        if (this.#holding)
            return;
        const focus = global.display.focus_window;
        const id = focus ? windowId(focus) : null;
        // A window the extension hid got focus: the user picked it in the window switcher or the
        // overview. It is reported even when UDSpace knows it as focused, so that UDSpace shows
        // its workspace.
        const picked = id !== null && this.#hidden.focused(id);
        if (picked && focus !== null) {
            const tracked = this.#tracked.get(focus);
            if (tracked !== undefined)
                this.#clearTimer(tracked, 'focusTimer');
        }
        this.#sendAll(this.#reports.focused(id, picked));
    }

    #reportMonitors() {
        if (this.#monitors.ready)
            this.#sendAll(this.#reports.monitors(this.#monitors.describe()));
    }

    #namesArrived() {
        if (this.#snapshotWanted)
            this.sendSnapshot();
        else
            this.#reportMonitors();
    }

    /** @param {string[]} lines */
    #sendAll(lines) {
        for (const line of lines)
            this.#send(line);
    }
}

/** Milliseconds of the monotonic clock. */
function now() {
    return Math.floor(GLib.get_monotonic_time() / 1000);
}

/**
 * The number of a window, which stays the same while the window exists.
 *
 * @param {Meta.Window} window
 * @returns {string}
 */
function windowId(window) {
    return String(window.get_id());
}

/**
 * @param {Meta.Window} window
 * @returns {Frame}
 */
function frameOf(window) {
    return rectangle(window.get_frame_rect());
}

/**
 * @param {{ x: number, y: number, width: number, height: number }} rect
 * @returns {Frame}
 */
function rectangle(rect) {
    return { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
}

/**
 * The state of a window as the user sees it: a window the extension hid is not minimized.
 *
 * @param {Meta.Window} window
 * @param {Hidden} hidden
 * @returns {import('./reports.js').WindowState}
 */
function stateOf(window, hidden) {
    return windowState({
        minimized: hidden.minimizedForUser(windowId(window), window.minimized),
        fullscreen: window.fullscreen,
        maximized: window.maximized_horizontally && window.maximized_vertically,
    });
}

/**
 * A window in the terms of the protocol.
 *
 * The application identifier is the `.desktop` identifier the window tracker of the shell found
 * for the window. A window with no `.desktop` file of its own gets the application identifier it
 * gave itself, unless it is a window of an X11 application: those have only their window class.
 *
 * @param {Meta.Window} window
 * @param {Shell.WindowTracker} tracker
 * @param {Hidden} hidden
 * @returns {Window}
 */
function describe(window, tracker, hidden) {
    const app = tracker.get_window_app(window);
    const isX11 = window.get_client_type() === Meta.WindowClientType.X11;
    const wmClass = window.get_wm_class() ?? '';
    let appId = '';
    if (app !== null && !app.is_window_backed())
        appId = appIdOf(app.get_id() ?? '');
    else if (!isX11)
        appId = window.get_gtk_application_id() ?? wmClass;
    const parent = window.get_transient_for();
    /** @type {Window} */
    const described = {
        id: windowId(window),
        app_name: app?.get_name() ?? '',
        title: window.get_title() ?? '',
        kind: enumName(/** @type {Record<string, unknown>} */ (/** @type {unknown} */ (Meta.WindowType)),
            window.get_window_type()),
        frame: frameOf(window),
        state: stateOf(window, hidden),
    };
    if (appId !== '')
        described.app_id = appId;
    if (isX11 && wmClass !== '')
        described.wm_class = wmClass;
    if (parent !== null)
        described.transient_for = windowId(parent);
    return described;
}

/**
 * The monitors of the shell, in its order.
 *
 * The identifier of a monitor is the name of its connector, which stays the same when it is
 * unplugged and plugged in again. Mirrored monitors show one picture and are one monitor here,
 * named after the first of them. GNOME 47 and later give the connectors of a monitor directly;
 * GNOME 46 gives them only over its D-Bus interface `org.gnome.Mutter.DisplayConfig`, which is
 * asked without waiting whenever the monitors change. Until it answers, the monitors are not
 * {@link Monitors.ready}.
 */
class Monitors {
    /** @type {() => void} */
    #arrived;
    /** The names from D-Bus, on GNOME 46. @type {MonitorName[]} */
    #names = [];
    /** A question to D-Bus is open. */
    #asking = false;
    /** @type {Gio.Cancellable | null} */
    #cancellable = null;

    /** @param {() => void} arrived - the names arrived from D-Bus */
    constructor(arrived) {
        this.#arrived = arrived;
    }

    /** Whether the monitors can be described. */
    get ready() {
        return !this.#asking;
    }

    /** The monitors changed: on GNOME 46, their names are asked for again. */
    refresh() {
        if (hasLogicalMonitors())
            return;
        this.#cancellable?.cancel();
        const cancellable = new Gio.Cancellable();
        this.#cancellable = cancellable;
        this.#asking = true;
        Gio.DBus.session.call('org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig',
            'org.gnome.Mutter.DisplayConfig', 'GetCurrentState', null, null,
            Gio.DBusCallFlags.NONE, -1, cancellable, (connection, result) => {
                if (cancellable !== this.#cancellable)
                    return;
                this.#cancellable = null;
                this.#asking = false;
                try {
                    this.#names = monitorNames(connection?.call_finish(result).recursiveUnpack());
                } catch (error) {
                    console.log(`UDSpace: the names of the monitors are not known: ${error}`);
                    this.#names = [];
                }
                this.#arrived();
            });
    }

    /** Stops asking. */
    stop() {
        this.#cancellable?.cancel();
        this.#cancellable = null;
        this.#asking = false;
    }

    /** @returns {Monitor[]} */
    describe() {
        const display = global.display;
        const workspace = global.workspace_manager.get_active_workspace();
        const primary = display.get_primary_monitor();
        /** @type {Monitor[]} */
        const monitors = [];
        for (let index = 0; index < display.get_n_monitors(); index++) {
            const frame = rectangle(display.get_monitor_geometry(index));
            const named = this.#name(index, frame);
            monitors.push({
                id: named?.id ?? `monitor-${index}`,
                name: named?.name ?? '',
                frame,
                usable: rectangle(workspace.get_work_area_for_monitor(index)),
                scale: display.get_monitor_scale(index),
                primary: index === primary,
                built_in: named?.built_in ?? false,
            });
        }
        return monitors;
    }

    /**
     * @param {number} index
     * @param {Frame} frame
     * @returns {{ id: string, name: string, built_in: boolean } | undefined}
     */
    #name(index, frame) {
        if (!hasLogicalMonitors())
            return this.#names.find(name => name.x === frame.x && name.y === frame.y);
        const logical = global.backend.get_monitor_manager().get_logical_monitors() ?? [];
        const physical = logical.find(monitor => monitor.get_number() === index)?.get_monitors() ?? [];
        if (physical.length === 0)
            return undefined;
        return {
            id: physical[0].get_connector(),
            name: physical[0].get_display_name(),
            built_in: physical.some(isBuiltIn),
        };
    }
}

/** Whether the shell gives the connectors of its monitors directly: GNOME 47 and later. */
function hasLogicalMonitors() {
    return typeof global.backend.get_monitor_manager().get_logical_monitors === 'function';
}

/**
 * Whether a monitor is the display built into the computer. Some releases name the call
 * `is_laptop_panel`, later ones `is_builtin`.
 *
 * @param {Meta.Monitor} monitor
 * @returns {boolean}
 */
function isBuiltIn(monitor) {
    const calls = /** @type {{ is_builtin?: () => boolean, is_laptop_panel?: () => boolean }} */ (
        /** @type {unknown} */ (monitor));
    return calls.is_builtin?.() ?? calls.is_laptop_panel?.() ?? false;
}
