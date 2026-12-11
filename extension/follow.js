// Reports where the pointer comes to rest, while UDSpace asks for it: the setting
// `focus-follows-mouse` is on. UDSpace decides which window, if any, gets focus.
//
// It reads the place of the pointer on a timer of the main loop and never waits.

import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import { encode } from './protocol.js';
import { BUTTONS, POINTER_CHECK_MS, Rest, topmostAt } from './pointer.js';

/**
 * Follows the pointer while {@link PointerFollow.set} turned it on. {@link PointerFollow.stop}
 * removes the timer.
 */
export class PointerFollow {
    /** @type {(line: string) => void} */
    #send;
    /** The timer that reads the pointer. */
    #timer = 0;
    #rest = new Rest();

    /** @param {(line: string) => void} send - sends one whole line to UDSpace */
    constructor(send) {
        this.#send = send;
    }

    /**
     * Reads the body of `follow_pointer` and starts or stops following the pointer.
     *
     * @param {unknown} body
     */
    set(body) {
        const enabled = typeof body === 'object' && body !== null
            ? /** @type {Record<string, unknown>} */ (body).enabled
            : undefined;
        if (typeof enabled !== 'boolean') {
            console.log('UDSpace: the message "follow_pointer" is not as the protocol says; it is left out');
            return;
        }
        if (!enabled) {
            this.stop();
            return;
        }
        if (this.#timer !== 0)
            return;
        this.#rest = new Rest();
        this.#timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, POINTER_CHECK_MS, () => {
            this.#read();
            return GLib.SOURCE_CONTINUE;
        });
    }

    /** Stops following the pointer. */
    stop() {
        if (this.#timer !== 0) {
            GLib.source_remove(this.#timer);
            this.#timer = 0;
        }
    }

    #read() {
        const [x, y, modifiers] = global.get_pointer();
        if (!this.#rest.read(x, y, (Number(modifiers) & BUTTONS) !== 0))
            return;
        // A menu of the top bar, the overview, the lock screen or a dialog of the shell is in
        // front of every window.
        // The types of the shell give `actionMode` the value it starts with; the shell changes it.
        if (/** @type {Shell.ActionMode} */ (Main.actionMode) !== Shell.ActionMode.NORMAL)
            return;
        const window = topmostAt(shownWindows(), x, y);
        this.#send(encode('pointer_rested', window === null ? { x, y } : { x, y, window }));
    }
}

/**
 * Every window the shell shows, of any kind, the topmost first: a window of a hidden workspace or
 * a minimized window is not shown.
 *
 * @returns {Array<{ id: string, frame: { x: number, y: number, width: number, height: number } }>}
 */
function shownWindows() {
    return global.get_window_actors()
        .filter(actor => actor.visible)
        .map(actor => actor.get_meta_window())
        .filter(/** @returns {window is Meta.Window} */ window =>
            window !== null && !window.minimized)
        .reverse()
        .map(window => {
            const rect = window.get_frame_rect();
            return {
                id: String(window.get_id()),
                frame: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
            };
        });
}
