// The windows the extension hid because their workspace is not shown.
//
// The extension hides a window by minimizing it. It remembers which windows it minimized itself,
// so that a window the user minimizes is still reported as minimized and one the extension hid
// is not, and so that it can show every window it hid when the connection to UDSpace ends.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell. It knows windows by their number in the protocol.

/** Which windows the extension minimized itself. */
export class Hidden {
    /** @type {Set<string>} */
    #ids = new Set();

    /**
     * UDSpace asked to hide a window. Returns whether the extension minimizes it: a window that
     * is minimized already was minimized by the user or its application, and stays theirs.
     *
     * @param {string} id
     * @param {boolean} minimized - whether the window is minimized now
     * @returns {boolean}
     */
    hide(id, minimized) {
        if (this.#ids.has(id))
            return false;
        if (minimized)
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
        return this.#ids.delete(id);
    }

    /**
     * Whether the window is hidden by the extension.
     *
     * @param {string} id
     * @returns {boolean}
     */
    has(id) {
        return this.#ids.has(id);
    }

    /**
     * The shell says whether a window is minimized. A window the extension hid that is not
     * minimized any more was shown by the user through the shell, such as by picking it in the
     * window switcher or the overview: it is not hidden by the extension from then on.
     *
     * @param {string} id
     * @param {boolean} minimized
     */
    minimizedChanged(id, minimized) {
        if (!minimized)
            this.#ids.delete(id);
    }

    /**
     * A window closed.
     *
     * @param {string} id
     */
    closed(id) {
        this.#ids.delete(id);
    }

    /**
     * Forgets every window and returns the ones to show again: the connection to UDSpace ended.
     *
     * @returns {string[]}
     */
    takeAll() {
        const ids = [...this.#ids];
        this.#ids.clear();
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
