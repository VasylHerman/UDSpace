// The windows the extension hid because their workspace is not shown.
//
// The extension hides a window by minimizing it. It remembers which windows it minimized itself,
// so that a window the user minimizes is still reported as minimized and one the extension hid
// is not, and so that it can show every window it hid when the connection to UDSpace ends.
//
// A window the extension hid can be shown by someone else: the user picks it in the window
// switcher or the overview, which also gives it focus, or its application shows it, which does
// not. Such a window is waited for: when it gets focus in a moment, the user picked it and it is
// not hidden any more; when it does not, it is hidden again.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell. It knows windows by their number in the protocol.

/** Which windows the extension minimized itself. */
export class Hidden {
    /** @type {Set<string>} */
    #ids = new Set();
    /** Windows of {@link Hidden.#ids} someone else showed, waiting for focus. @type {Set<string>} */
    #waiting = new Set();

    /**
     * UDSpace asked to hide a window. Returns whether the extension minimizes it: a window that
     * is minimized already was minimized by the user or its application, and stays theirs. A
     * window that is waited for is minimized again.
     *
     * @param {string} id
     * @param {boolean} minimized - whether the window is minimized now
     * @returns {boolean}
     */
    hide(id, minimized) {
        if (this.#waiting.delete(id))
            return !minimized;
        if (this.#ids.has(id) || minimized)
            return false;
        this.#ids.add(id);
        return true;
    }

    /**
     * UDSpace asked to show a window. Returns whether the extension shows it again: only a
     * window it hid itself, so that a window the user minimized stays minimized.
     *
     * @param {string} id
     * @returns {boolean}
     */
    show(id) {
        this.#waiting.delete(id);
        return this.#ids.delete(id);
    }

    /**
     * Whether the window is hidden by the extension, or waited for.
     *
     * @param {string} id
     * @returns {boolean}
     */
    has(id) {
        return this.#ids.has(id);
    }

    /**
     * The shell says whether a window is minimized. Returns true when a window the extension hid
     * was shown by someone else: it is waited for from then on, and {@link Hidden.waitOver} says
     * what to do when no focus came.
     *
     * @param {string} id
     * @param {boolean} minimized
     * @returns {boolean}
     */
    minimizedChanged(id, minimized) {
        if (minimized) {
            this.#waiting.delete(id);
            return false;
        }
        if (!this.#ids.has(id) || this.#waiting.has(id))
            return false;
        this.#waiting.add(id);
        return true;
    }

    /**
     * A window got focus. Returns true when the extension had hidden it: the user picked it in
     * the window switcher or the overview, and it is not hidden by the extension any more.
     *
     * @param {string} id
     * @returns {boolean}
     */
    focused(id) {
        this.#waiting.delete(id);
        return this.#ids.delete(id);
    }

    /**
     * The moment of waiting for focus is over. Returns true when the window is still waited for:
     * it did not get focus, so it is hidden again, and it stays hidden by the extension.
     *
     * @param {string} id
     * @returns {boolean}
     */
    waitOver(id) {
        return this.#waiting.delete(id);
    }

    /**
     * A window closed.
     *
     * @param {string} id
     */
    closed(id) {
        this.#ids.delete(id);
        this.#waiting.delete(id);
    }

    /**
     * Forgets every window and returns the ones to show again: the connection to UDSpace ended.
     *
     * @returns {string[]}
     */
    takeAll() {
        const ids = [...this.#ids];
        this.#ids.clear();
        this.#waiting.clear();
        return ids;
    }

    /**
     * Whether a window is minimized as the user and UDSpace see it: a window the extension hid
     * is not.
     *
     * @param {string} id
     * @param {boolean} minimized - whether the shell has it minimized
     * @returns {boolean}
     */
    minimizedForUser(id, minimized) {
        return minimized && !this.#ids.has(id);
    }
}
