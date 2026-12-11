// Carries out the orders of UDSpace that place, focus, hide, show and close windows and move the
// pointer.
//
// UDSpace sends the orders of one step together, in an `orders` message, and they are carried
// out as one batch: see `sequence` in `orders.js` for the order of the calls. While a batch is
// carried out the reporter holds back focus reports, so that focus the shell moved because of a
// hide is never reported as if the user had moved it.
//
// The frame a window really takes is reported by `reporter.js`, which is told about every frame
// asked for and every window shown again. Nothing here waits: every call of the shell returns at
// once.

import Clutter from 'gi://Clutter';
import Meta from 'gi://Meta';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {
    ORDERS,
    askedFocus,
    contains,
    focusAfterBatch,
    placementCalls,
    readOrder,
    readOrders,
    sequence,
    unfocusBeforeHides,
} from './orders.js';

/** @typedef {import('./orders.js').Frame} Frame */
/** @typedef {import('./orders.js').Order} Order */
/** @typedef {import('./hidden.js').Hidden} Hidden */

/**
 * What the orders tell the reporter.
 *
 * @typedef {object} Placed
 * @property {(window: Meta.Window, frame: Frame) => void} placed - a window was asked for a frame
 * @property {(window: Meta.Window) => void} shown - a window the extension hid was shown again
 * @property {() => void} hold - hold back focus reports: a batch starts
 * @property {(report: boolean) => void} release - a batch ended: report the focus now when
 *   `report`, else take it as known to UDSpace
 */

/**
 * The orders that act on windows and the pointer. The only state they keep is which windows
 * they hid, in {@link Hidden}, which the reporter reads too.
 */
export class Actions {
    /** @type {Placed} */
    #reporter;
    /** @type {Hidden} */
    #hidden;

    /**
     * @param {Placed} reporter - told about every frame asked for and every window shown again
     * @param {Hidden} hidden - the windows the extension hid
     */
    constructor(reporter, hidden) {
        this.#reporter = reporter;
        this.#hidden = hidden;
    }

    /**
     * Shows every window the extension hid: the connection to UDSpace ended, or the extension
     * is disabled. UDSpace hides them again when it is connected again.
     */
    showAll() {
        for (const id of this.#hidden.takeAll()) {
            const window = findWindow(id);
            if (window !== null && window.minimized)
                unminimize(window);
        }
    }

    /**
     * Carries out a message of UDSpace when it is a batch of orders or one order. Returns false
     * for any other message, so its owner can pass it on. An order for a window that is gone is
     * left out.
     *
     * @param {string} name
     * @param {unknown} body
     * @returns {boolean}
     */
    handle(name, body) {
        if (name === 'orders') {
            const read = readOrders(body);
            if (read === null) {
                console.log('UDSpace: the orders are not as the protocol says; they are left out');
                return true;
            }
            for (const invalid of read.invalid)
                console.log(`UDSpace: the order "${invalid}" is not as the protocol says; it is left out`);
            this.#batch(read.orders);
            return true;
        }
        if (!(/** @type {readonly string[]} */ (ORDERS)).includes(name))
            return false;
        const order = readOrder(name, body);
        if (order === null)
            console.log(`UDSpace: the order "${name}" is not as the protocol says; it is left out`);
        else
            this.#batch([order]);
        return true;
    }

    /**
     * Carries out the orders of one step of UDSpace, with focus reports held back.
     *
     * @param {Order[]} orders
     */
    #batch(orders) {
        const asked = askedFocus(orders);
        const display = global.display;
        let hidFocused = false;
        this.#reporter.hold();
        try {
            for (const order of sequence(orders)) {
                if (order.kind === 'hide' && unfocusBeforeHides({
                    asked, focused: focusedId(), orders: [order],
                }))
                    display.unset_input_focus(global.get_current_time());
                if (order.kind === 'hide' && focusedId() === order.window)
                    hidFocused = true;
                this.#carryOut(order);
            }
        } finally {
            const action = focusAfterBatch({ asked, now: focusedId(), hidFocused });
            if (action === 'unfocus')
                display.unset_input_focus(global.get_current_time());
            this.#reporter.release(action === 'report');
        }
    }

    /** @param {Order} order */
    #carryOut(order) {
        switch (order.kind) {
        case 'set_frame': {
            const window = findWindow(order.window);
            if (window !== null)
                this.#setFrame(window, order.frame);
            break;
        }
        case 'focus':
            findWindow(order.window)?.activate(global.get_current_time());
            break;
        case 'close':
            findWindow(order.window)?.delete(global.get_current_time());
            break;
        case 'hide': {
            const window = findWindow(order.window);
            // Remembered before the call: the shell reports the window minimized during it.
            if (window !== null && this.#hidden.hide(order.window, window.minimized))
                minimize(window);
            break;
        }
        case 'show': {
            const window = findWindow(order.window);
            if (window !== null && this.#hidden.show(order.window) && window.minimized) {
                unminimize(window);
                this.#reporter.shown(window);
            }
            break;
        }
        case 'move_pointer':
            movePointer(order.x, order.y, order.unlessWithin);
            break;
        }
    }

    /**
     * @param {Meta.Window} window
     * @param {Frame} frame
     */
    #setFrame(window, frame) {
        const calls = placementCalls({ maximized: isMaximized(window) });
        for (const call of calls) {
            if (call === 'unmaximize')
                unmaximize(window);
            else if (call === 'move_resize')
                window.move_resize_frame(true, frame.x, frame.y, frame.width, frame.height);
            else
                window.move_frame(true, frame.x, frame.y);
        }
        this.#reporter.placed(window, frame);
    }
}

/**
 * The window with this number of the protocol, or null when it is gone.
 *
 * @param {string} id
 * @returns {Meta.Window | null}
 */
function findWindow(id) {
    for (const window of global.display.list_all_windows()) {
        if (String(window.get_id()) === id)
            return window;
    }
    return null;
}

/**
 * The shell of GNOME 46 has `get_maximized` and an `unmaximize` that takes the directions to
 * leave; in GNOME 50 `get_maximize_flags` and an `unmaximize` without arguments replace them. The
 * extension looks for the old call rather than guess from the version of the shell.
 *
 * @typedef {{ get_maximized?: () => number, unmaximize: (directions?: number) => void }} OldWindow
 */

/**
 * Whether a window is maximized in either direction, which includes a window tiled to half the
 * screen.
 *
 * @param {Meta.Window} window
 * @returns {boolean}
 */
function isMaximized(window) {
    const old = /** @type {OldWindow} */ (/** @type {unknown} */ (window));
    if (typeof old.get_maximized === 'function')
        return old.get_maximized() !== 0;
    return Number(window.get_maximize_flags()) !== 0;
}

/**
 * The number of the window with keyboard focus, or null when none has it.
 *
 * @returns {string | null}
 */
function focusedId() {
    const focus = global.display.focus_window;
    return focus ? String(focus.get_id()) : null;
}

/**
 * Minimizes a window without the animation, which would show it shrinking at every switch of
 * workspace.
 *
 * @param {Meta.Window} window
 */
export function minimize(window) {
    skipEffect(window);
    window.minimize();
}

/**
 * Shows a minimized window again, without the animation.
 *
 * @param {Meta.Window} window
 */
function unminimize(window) {
    skipEffect(window);
    window.unminimize();
}

/**
 * Has the shell skip the animation of the next change of a window.
 *
 * @param {Meta.Window} window
 */
function skipEffect(window) {
    const actor = /** @type {Clutter.Actor | null} */ (
        /** @type {unknown} */ (window.get_compositor_private()));
    if (actor !== null)
        Main.wm.skipNextEffect(actor);
}

/**
 * Leaves the maximized state in both directions.
 *
 * @param {Meta.Window} window
 */
function unmaximize(window) {
    const old = /** @type {OldWindow} */ (/** @type {unknown} */ (window));
    if (typeof old.get_maximized === 'function')
        old.unmaximize(Meta.MaximizeFlags.BOTH);
    else
        window.unmaximize();
}

/**
 * Moves the pointer, unless it is inside `unlessWithin` already.
 *
 * @param {number} x
 * @param {number} y
 * @param {Frame | null} unlessWithin
 */
function movePointer(x, y, unlessWithin) {
    if (unlessWithin !== null) {
        const [pointerX, pointerY] = global.get_pointer();
        if (contains(unlessWithin, pointerX, pointerY))
            return;
    }
    Clutter.get_default_backend().get_default_seat().warp_pointer(x, y);
}
