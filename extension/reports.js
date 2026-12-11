// What the extension reports to UDSpace, and when. It keeps what it reported last, so that each
// report says something new: a window that sends the same title twice is reported once.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell. The shell module `reporter.js` describes windows and
// monitors in the terms below and sends the lines this module returns.

import { encode } from './protocol.js';

/**
 * A rectangle in logical pixels, with the origin at the top-left corner of the desktop.
 *
 * @typedef {{ x: number, y: number, width: number, height: number }} Frame
 */

/**
 * What the user or the system did to a window: `normal`, `minimized`, `maximized` or
 * `fullscreen`.
 *
 * @typedef {'normal' | 'minimized' | 'maximized' | 'fullscreen'} WindowState
 */

/**
 * A window as UDSpace hears of it. Optional fields are left out when the shell has no value.
 *
 * @typedef {object} Window
 * @property {string} id - the number of the shell, written as a string
 * @property {string} [app_id] - the application identifier, without `.desktop`
 * @property {string} [wm_class] - the window class of a window of an X11 application
 * @property {string} app_name - the name of the application shown to the user
 * @property {string} title
 * @property {string} kind - the window type of the shell in lower case, such as `modal_dialog`
 * @property {string} [transient_for] - the number of the window this one belongs to
 * @property {Frame} frame
 * @property {WindowState} state
 */

/**
 * A monitor as UDSpace hears of it.
 *
 * @typedef {object} Monitor
 * @property {string} id - the name of the connector, such as `DP-1`
 * @property {string} name - the name shown to the user
 * @property {Frame} frame - the whole monitor
 * @property {Frame} usable - the part windows may use: the frame without the top bar
 * @property {number} scale - how many pixels of the monitor make one logical pixel
 * @property {boolean} primary
 * @property {boolean} built_in
 */

/** The fields of a window that `window_changed` reports; the frame and the state have their own. */
const DESCRIPTION = /** @type {const} */ (['app_id', 'wm_class', 'app_name', 'title', 'kind', 'transient_for']);

/**
 * The name of a value of a GObject enumeration in lower case, such as `modal_dialog` for
 * `Meta.WindowType.MODAL_DIALOG`, or `unknown` for a value the enumeration does not have.
 *
 * @param {Record<string, unknown>} enumeration
 * @param {number} value
 * @returns {string}
 */
export function enumName(enumeration, value) {
    for (const [name, known] of Object.entries(enumeration)) {
        if (known === value && /^[A-Z][A-Z0-9_]*$/.test(name))
            return name.toLowerCase();
    }
    return 'unknown';
}

/**
 * The state of a window. Minimized wins over full screen, and full screen over maximized: a
 * minimized window is not seen in any of them.
 *
 * @param {{ minimized: boolean, fullscreen: boolean, maximized: boolean }} flags
 * @returns {WindowState}
 */
export function windowState({ minimized, fullscreen, maximized }) {
    if (minimized)
        return 'minimized';
    if (fullscreen)
        return 'fullscreen';
    if (maximized)
        return 'maximized';
    return 'normal';
}

/**
 * The application identifier from the identifier of a `.desktop` file, such as
 * `org.gnome.Nautilus` from `org.gnome.Nautilus.desktop`. Empty for an empty identifier.
 *
 * @param {string} desktopId
 * @returns {string}
 */
export function appIdOf(desktopId) {
    return desktopId.endsWith('.desktop') ? desktopId.slice(0, -'.desktop'.length) : desktopId;
}

/**
 * Two frames are the same rectangle.
 *
 * @param {Frame} a
 * @param {Frame} b
 * @returns {boolean}
 */
export function sameFrame(a, b) {
    return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
}

/**
 * @param {Window} a
 * @param {Window} b
 * @returns {boolean}
 */
function sameDescription(a, b) {
    return DESCRIPTION.every(field => a[field] === b[field]);
}

/**
 * Remembers what was reported and returns the lines that report what changed. Every method
 * returns whole lines, with their line ends, in the order they must be sent.
 */
export class Reports {
    /** The windows reported, as reported last. @type {Map<string, Window>} */
    #windows = new Map();
    /** The monitors as reported last, as JSON. */
    #monitors = '';
    /** The window with keyboard focus in the shell, reported or not. @type {string | null} */
    #focus = null;
    /** The window whose focus was reported last. @type {string | null} */
    #reportedFocus = null;

    /** Whether a window was reported and has not closed. @param {string} id */
    has(id) {
        return this.#windows.has(id);
    }

    /**
     * Everything the shell shows, the answer to `send_snapshot`. What was reported before is
     * forgotten: UDSpace starts again from the snapshot.
     *
     * @param {Monitor[]} monitors
     * @param {Window[]} windows
     * @param {string | null} focused
     * @returns {string[]}
     */
    snapshot(monitors, windows, focused) {
        this.#windows = new Map(windows.map(window => [window.id, { ...window }]));
        this.#monitors = JSON.stringify(monitors);
        this.#focus = focused;
        this.#reportedFocus = focused !== null && this.#windows.has(focused) ? focused : null;
        return [encode('snapshot', { monitors, windows, focused: this.#reportedFocus })];
    }

    /**
     * A window opened. A window reported already is only checked for changes.
     *
     * @param {Window} window
     * @returns {string[]}
     */
    opened(window) {
        if (this.#windows.has(window.id)) {
            return [
                ...this.changed(window),
                ...this.state(window.id, window.state),
                ...this.frame(window.id, window.frame),
            ];
        }
        this.#windows.set(window.id, { ...window });
        const lines = [encode('window_opened', { window })];
        // It got focus before it was reported.
        if (this.#focus === window.id && this.#reportedFocus !== window.id) {
            this.#reportedFocus = window.id;
            lines.push(encode('window_focused', { window: window.id }));
        }
        return lines;
    }

    /**
     * A window closed. Nothing is reported for a window that was never reported.
     *
     * @param {string} id
     * @returns {string[]}
     */
    closed(id) {
        if (this.#focus === id)
            this.#focus = null;
        if (this.#reportedFocus === id)
            this.#reportedFocus = null;
        if (!this.#windows.delete(id))
            return [];
        return [encode('window_closed', { window: id })];
    }

    /**
     * What the shell says about a window may have changed: its title, application or kind.
     * The frame and the state of `window` are not used here; the window is reported with the
     * frame and the state reported last.
     *
     * @param {Window} window
     * @returns {string[]}
     */
    changed(window) {
        const known = this.#windows.get(window.id);
        if (known === undefined || sameDescription(known, window))
            return [];
        const now = { ...window, frame: known.frame, state: known.state };
        this.#windows.set(window.id, now);
        return [encode('window_changed', { window: now })];
    }

    /**
     * Whether a window was reported with another parent than `parent`. False for a window that
     * was not reported.
     *
     * @param {string} id
     * @param {string | undefined} parent - the number of its parent, or undefined for none
     * @returns {boolean}
     */
    parentDiffers(id, parent) {
        const known = this.#windows.get(id);
        return known !== undefined && known.transient_for !== parent;
    }

    /**
     * UDSpace asked for this frame and the window was given it. UDSpace takes it for the frame
     * of the window from then on, so it is remembered as reported: the frame the window really
     * takes is reported when it is another one, also when the window does not change at all.
     *
     * @param {string} id
     * @param {Frame} frame
     */
    asked(id, frame) {
        const known = this.#windows.get(id);
        if (known !== undefined)
            known.frame = { ...frame };
    }

    /**
     * The frame a window took, once it stopped changing.
     *
     * @param {string} id
     * @param {Frame} frame
     * @returns {string[]}
     */
    frame(id, frame) {
        const known = this.#windows.get(id);
        if (known === undefined || sameFrame(known.frame, frame))
            return [];
        known.frame = { ...frame };
        return [encode('window_frame', { window: id, frame })];
    }

    /**
     * The user took a window with the pointer, to move it or to pull one of its edges. Nothing
     * is reported for a window that was not reported.
     *
     * @param {string} id
     * @returns {string[]}
     */
    grabbed(id) {
        if (!this.#windows.has(id))
            return [];
        return [encode('window_grabbed', { window: id })];
    }

    /**
     * The user let go of a window taken with the pointer: where the window and the pointer were
     * left. The frame is reported with it, and is not reported again.
     *
     * @param {string} id
     * @param {Frame} frame
     * @param {number} x
     * @param {number} y
     * @returns {string[]}
     */
    released(id, frame, x, y) {
        const known = this.#windows.get(id);
        if (known === undefined)
            return [];
        known.frame = { ...frame };
        return [encode('window_released', { window: id, frame, x, y })];
    }

    /**
     * The state of a window.
     *
     * @param {string} id
     * @param {WindowState} state
     * @returns {string[]}
     */
    state(id, state) {
        const known = this.#windows.get(id);
        if (known === undefined || known.state === state)
            return [];
        known.state = state;
        return [encode('window_state', { window: id, state })];
    }

    /**
     * The window with keyboard focus, or null when none has it. A window that was not reported
     * yet is reported as focused when it is. A window that gets focus again after no window had
     * it is reported again.
     *
     * @param {string | null} id
     * @param {boolean} [again] - report it also when it is the window reported last: the user
     *   picked a hidden window, and UDSpace must show its workspace
     * @returns {string[]}
     */
    focused(id, again = false) {
        this.#focus = id;
        if (id === null)
            this.#reportedFocus = null;
        if (id === null || (id === this.#reportedFocus && !again) || !this.#windows.has(id))
            return [];
        this.#reportedFocus = id;
        return [encode('window_focused', { window: id })];
    }

    /**
     * The window with keyboard focus, or null, is the one UDSpace knows of: it asked for it.
     * Nothing is reported.
     *
     * @param {string | null} id
     */
    assumeFocus(id) {
        this.#focus = id;
        this.#reportedFocus = id !== null && this.#windows.has(id) ? id : null;
    }

    /**
     * Every monitor now.
     *
     * @param {Monitor[]} monitors
     * @returns {string[]}
     */
    monitors(monitors) {
        const json = JSON.stringify(monitors);
        if (json === this.#monitors)
            return [];
        this.#monitors = json;
        return [encode('monitors_changed', { monitors })];
    }
}

/**
 * What a monitor is called, and where it is: its connector and name, and the top-left corner
 * of the logical monitor that shows it.
 *
 * @typedef {{ x: number, y: number, id: string, name: string, built_in: boolean }} MonitorName
 */

/**
 * The names of the monitors from the answer of `GetCurrentState` of the D-Bus interface
 * `org.gnome.Mutter.DisplayConfig`, unpacked to plain values. One entry per logical monitor,
 * named after the first monitor it shows; an answer of another shape gives none.
 *
 * @param {unknown} state - `[serial, monitors, logical monitors, properties]`
 * @returns {MonitorName[]}
 */
export function monitorNames(state) {
    if (!Array.isArray(state) || !Array.isArray(state[1]) || !Array.isArray(state[2]))
        return [];
    /** @type {Map<string, { name: string, builtIn: boolean }>} */
    const physical = new Map();
    for (const monitor of state[1]) {
        const [spec, , properties] = Array.isArray(monitor) ? monitor : [];
        const connector = Array.isArray(spec) ? spec[0] : undefined;
        if (typeof connector !== 'string')
            continue;
        const name = properties?.['display-name'];
        physical.set(connector, {
            name: typeof name === 'string' ? name : '',
            builtIn: properties?.['is-builtin'] === true,
        });
    }
    /** @type {MonitorName[]} */
    const names = [];
    for (const logical of state[2]) {
        if (!Array.isArray(logical))
            continue;
        const [x, y, , , , shown] = logical;
        const connectors = Array.isArray(shown)
            ? shown.map(spec => (Array.isArray(spec) ? spec[0] : undefined))
                .filter(/** @returns {c is string} */ c => typeof c === 'string')
            : [];
        if (typeof x !== 'number' || typeof y !== 'number' || connectors.length === 0)
            continue;
        names.push({
            x,
            y,
            id: connectors[0],
            name: physical.get(connectors[0])?.name ?? '',
            built_in: connectors.some(connector => physical.get(connector)?.builtIn === true),
        });
    }
    return names;
}
