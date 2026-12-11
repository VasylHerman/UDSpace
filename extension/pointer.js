// What the extension reads from the pointer: whether the user took a window with it, and whether
// it came to rest. UDSpace decides what either means.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell.

/** How often the place of the pointer is read while UDSpace asks for it, in milliseconds. */
export const POINTER_CHECK_MS = 40;

/** The bit of `Meta.GrabOp` that every grab of a window has: a move or a resize. */
const WINDOW_GRAB = 0x1;

/** The bit of `Meta.GrabOp` of a move or a resize from the keyboard menu of the window. */
const KEYBOARD_GRAB = 0x100;

/** The bits of `Clutter.ModifierType` of the first three buttons of the pointer. */
export const BUTTONS = 0x100 | 0x200 | 0x400;

/**
 * Whether a `Meta.GrabOp` is the user moving a window or pulling one of its edges with the
 * pointer. A move or a resize from the keyboard is not: the pointer says nothing about where the
 * window was left.
 *
 * @param {number} op
 * @returns {boolean}
 */
export function isPointerGrab(op) {
    return (op & WINDOW_GRAB) !== 0 && (op & KEYBOARD_GRAB) === 0;
}

/**
 * Notices when the pointer moved and then came to rest: it was at the same place at two reads in
 * a row. A pointer that rests from the start, or rests again where it rested before, is not
 * reported, so focus set from the keyboard stays until the pointer moves.
 */
export class Rest {
    /** Where the pointer was at the last read. @type {{ x: number, y: number } | null} */
    #last = null;
    /** The pointer moved since it last came to rest. */
    #moved = false;

    /**
     * Takes one read of the pointer. Returns true when it moved and came to rest now, with no
     * button held.
     *
     * @param {number} x
     * @param {number} y
     * @param {boolean} buttonDown - a button of the pointer is held
     * @returns {boolean}
     */
    read(x, y, buttonDown) {
        const moved = this.#last === null || this.#last.x !== x || this.#last.y !== y;
        const first = this.#last === null;
        this.#last = { x, y };
        if (moved) {
            this.#moved = !first;
            return false;
        }
        const rested = this.#moved;
        this.#moved = false;
        return rested && !buttonDown;
    }
}

/**
 * The window shown at a point: the first, from the top, whose frame holds it.
 *
 * @param {Array<{ id: string, frame: { x: number, y: number, width: number, height: number } }>} windows
 *   - the windows shown, the topmost first
 * @param {number} x
 * @param {number} y
 * @returns {string | null}
 */
export function topmostAt(windows, x, y) {
    const found = windows.find(({ frame }) =>
        x >= frame.x && x < frame.x + frame.width && y >= frame.y && y < frame.y + frame.height);
    return found?.id ?? null;
}
