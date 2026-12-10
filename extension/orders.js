// The orders of UDSpace that place, focus, hide, show and close windows and move the pointer:
// what they say and the geometry the extension needs to carry them out.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell.

/**
 * A rectangle in logical pixels, with the origin at the top-left corner of the desktop.
 *
 * @typedef {{ x: number, y: number, width: number, height: number }} Frame
 */

/**
 * An order of UDSpace this module reads.
 *
 * @typedef {{ kind: 'set_frame', window: string, frame: Frame }
 *   | { kind: 'focus', window: string }
 *   | { kind: 'close', window: string }
 *   | { kind: 'hide', window: string }
 *   | { kind: 'show', window: string }
 *   | { kind: 'move_pointer', x: number, y: number, unlessWithin: Frame | null }} Order
 */

/** The order names this module reads. */
export const ORDERS = /** @type {const} */ (['set_frame', 'focus', 'close', 'hide', 'show', 'move_pointer']);

/**
 * Reads an order of UDSpace. Returns null when the message is not one of {@link ORDERS} or its
 * body is not what the protocol says.
 *
 * @param {string} name
 * @param {unknown} body
 * @returns {Order | null}
 */
export function readOrder(name, body) {
    const fields = /** @type {Record<string, unknown> | null} */ (
        typeof body === 'object' && body !== null && !Array.isArray(body) ? body : null);
    if (fields === null)
        return null;
    switch (name) {
    case 'set_frame': {
        const window = readWindow(fields.window);
        const frame = readFrame(fields.frame);
        return window !== null && frame !== null ? { kind: 'set_frame', window, frame } : null;
    }
    case 'focus':
    case 'close':
    case 'hide':
    case 'show': {
        const window = readWindow(fields.window);
        return window !== null ? { kind: name, window } : null;
    }
    case 'move_pointer': {
        const { x, y } = fields;
        if (!isWhole(x) || !isWhole(y))
            return null;
        if (fields.unless_within === undefined || fields.unless_within === null)
            return { kind: 'move_pointer', x, y, unlessWithin: null };
        const unlessWithin = readFrame(fields.unless_within);
        return unlessWithin !== null ? { kind: 'move_pointer', x, y, unlessWithin } : null;
    }
    default:
        return null;
    }
}

/**
 * Reads a frame of the protocol: whole numbers, and a width and a height above zero.
 *
 * @param {unknown} value
 * @returns {Frame | null}
 */
export function readFrame(value) {
    if (typeof value !== 'object' || value === null)
        return null;
    const { x, y, width, height } = /** @type {Record<string, unknown>} */ (value);
    if (!isWhole(x) || !isWhole(y) || !isWhole(width) || !isWhole(height))
        return null;
    if (width <= 0 || height <= 0)
        return null;
    return { x, y, width, height };
}

/**
 * Whether a point is inside a frame. The right and bottom edges are outside, as the left and top
 * edges of the frame next to it.
 *
 * @param {Frame} frame
 * @param {number} x
 * @param {number} y
 * @returns {boolean}
 */
export function contains(frame, x, y) {
    return x >= frame.x && x < frame.x + frame.width && y >= frame.y && y < frame.y + frame.height;
}

/**
 * The calls that give a window a frame, in order.
 *
 * - `unmaximize`: leave the maximized or half-screen state first; the shell keeps a maximized
 *   window at the size of the monitor.
 * - `move_resize`: ask for the position and the size together.
 * - `move`: ask for the position alone. A window that refuses the size also ignores the position
 *   asked for in the same call, so every window gets this call after the first. This was seen
 *   with windows of X11 applications and with a terminal on Wayland given less than its
 *   smallest size.
 *
 * @param {{ maximized: boolean }} window
 * @returns {Array<'unmaximize' | 'move_resize' | 'move'>}
 */
export function placementCalls({ maximized }) {
    return maximized ? ['unmaximize', 'move_resize', 'move'] : ['move_resize', 'move'];
}

/**
 * A window number of the protocol: a string of digits.
 *
 * @param {unknown} value
 * @returns {string | null}
 */
function readWindow(value) {
    return typeof value === 'string' && /^\d+$/.test(value) ? value : null;
}

/**
 * @param {unknown} value
 * @returns {value is number}
 */
function isWhole(value) {
    return typeof value === 'number' && Number.isSafeInteger(value);
}
