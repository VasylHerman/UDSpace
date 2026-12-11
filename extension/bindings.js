// Takes the key combinations of UDSpace from the shell and reports each press to UDSpace.
//
// UDSpace sends `bind_keys` with every combination of its active mode, on every change of mode
// and reload of the config. The extension takes those combinations, gives back every other, and
// sends `key_pressed` when one is pressed. It knows no commands: UDSpace runs them.
//
// The shell refuses a combination it uses itself. One that the settings service holds, such as
// the lock screen, is not refused, and both would act on it. Either way the extension tells the
// user which shortcut of GNOME holds it and offers to turn that shortcut off while UDSpace binds
// the combination. The choice is kept in a file, and every shortcut turned off is given back when
// the connection to UDSpace ends or the extension is disabled. See `keys.js` for the pure part.
//
// The shortcuts of GNOME are read and turned off in `shortcuts.js`. Nothing here waits.

import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as MessageTray from 'resource:///org/gnome/shell/ui/messageTray.js';

import {
    accelerator,
    afterTaking,
    collisions,
    describe,
    readCombo,
    readyToTake,
    writeCombo,
} from './keys.js';
import { TurnedOff, readShortcuts } from './shortcuts.js';

/**
 * How long after a shortcut of GNOME was turned off its combination is asked for again, in
 * milliseconds. The shell takes the change of the settings on a later turn of its main loop.
 */
export const RETRY_MS = 250;

/**
 * The key combinations of UDSpace: taken from the shell, reported when pressed, and given back.
 */
export class Bindings {
    /** The action of the shell for each combination taken. @type {Map<string, number>} */
    #taken = new Map();
    /** The combination of each action of the shell. @type {Map<number, string>} */
    #byAction = new Map();
    /** The combinations UDSpace wants now. @type {string[]} */
    #wanted = [];
    /** What the user was told, so that a change of mode does not tell it again. @type {Set<string>} */
    #told = new Set();
    /** @type {(combo: string) => void} */
    #pressed;
    /** @type {TurnedOff} */
    #turnedOff;
    #signal = 0;
    #retryTimer = 0;
    /** @type {MessageTray.Notification | null} */
    #notification = null;

    /** @param {(combo: string) => void} pressed - a combination of UDSpace was pressed */
    constructor(pressed) {
        this.#pressed = pressed;
        this.#turnedOff = new TurnedOff(() => this.#take(true));
        this.#signal = global.display.connect('accelerator-activated', (_display, action) => {
            const combo = this.#byAction.get(action);
            if (combo !== undefined)
                this.#pressed(combo);
        });
    }

    /**
     * Takes exactly these combinations and gives back every other: the body of `bind_keys`.
     *
     * @param {unknown} body
     */
    bind(body) {
        const keys = typeof body === 'object' && body !== null
            ? /** @type {Record<string, unknown>} */ (body).keys
            : undefined;
        if (!Array.isArray(keys)) {
            console.log('UDSpace: the order "bind_keys" is not as the protocol says; it is left out');
            return;
        }
        /** @type {string[]} */
        const wanted = [];
        for (const key of keys) {
            const combo = typeof key === 'string' ? readCombo(key) : null;
            if (combo === null)
                console.log(`UDSpace: the key combination "${String(key)}" is not one UDSpace knows; it is left out`);
            else if (!wanted.includes(writeCombo(combo)))
                wanted.push(writeCombo(combo));
        }
        this.#wanted = wanted;
        for (const combo of [...this.#taken.keys()]) {
            if (!wanted.includes(combo))
                this.#giveBackCombo(combo);
        }
        this.#take(true);
    }

    /**
     * Gives back every combination and every shortcut of GNOME turned off: the connection to
     * UDSpace ended. UDSpace binds them again when it is connected again.
     */
    releaseAll() {
        this.#wanted = [];
        this.#stopRetry();
        for (const combo of [...this.#taken.keys()])
            this.#giveBackCombo(combo);
        this.#turnedOff.giveBack();
        this.#notification?.destroy();
        this.#notification = null;
    }

    /** Gives back everything and disconnects: the extension is disabled. */
    destroy() {
        this.releaseAll();
        this.#turnedOff.destroy();
        if (this.#signal !== 0) {
            global.display.disconnect(this.#signal);
            this.#signal = 0;
        }
        this.#told.clear();
    }

    /**
     * Turns off the shortcuts the user chose, takes the combinations not taken yet, and tells the
     * user about collisions. Until the choices of the user are read it waits, so that a shortcut
     * turned off before is not told again and the offer is never shown before it can be kept. When a shortcut was turned off just now, the shell gives its
     * combination free only on a later turn of its main loop, so the combinations are asked for
     * again a moment later, and only then the user is told.
     *
     * @param {boolean} mayRetry
     */
    #take(mayRetry) {
        // Before the choices of the user are read nothing is taken: the read calls this again.
        if (!readyToTake(this.#turnedOff.loaded, this.#wanted))
            return;
        const changed = this.#turnedOff.apply(this.#wanted);
        for (const combo of this.#wanted) {
            if (!this.#taken.has(combo))
                this.#takeCombo(combo);
        }
        const refused = this.#wanted.filter(combo => !this.#taken.has(combo)).length;
        if (afterTaking({ changed, mayRetry, refused }) === 'retry') {
            this.#stopRetry();
            this.#retryTimer = GLib.timeout_add(GLib.PRIORITY_LOW, RETRY_MS, () => {
                this.#retryTimer = 0;
                this.#take(false);
                return GLib.SOURCE_REMOVE;
            });
            return;
        }
        this.#tell();
    }

    /** @param {string} combo */
    #takeCombo(combo) {
        const accel = accelerator(combo);
        if (accel === null)
            return;
        const action = global.display.grab_accelerator(accel, Meta.KeyBindingFlags.NONE);
        if (action === Meta.KeyBindingAction.NONE)
            return;
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NORMAL);
        this.#taken.set(combo, action);
        this.#byAction.set(action, combo);
    }

    /** @param {string} combo */
    #giveBackCombo(combo) {
        const action = this.#taken.get(combo);
        this.#taken.delete(combo);
        if (action === undefined)
            return;
        this.#byAction.delete(action);
        if (global.display.ungrab_accelerator(action))
            Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NONE);
    }

    #stopRetry() {
        if (this.#retryTimer !== 0) {
            GLib.source_remove(this.#retryTimer);
            this.#retryTimer = 0;
        }
    }

    /** Tells the user about each collision not told before, and offers to turn them off. */
    #tell() {
        const refused = new Set(this.#wanted.filter(combo => !this.#taken.has(combo)));
        const found = collisions(this.#wanted, refused, readShortcuts());
        const fresh = found.filter(collision => !this.#told.has(describe(collision)));
        if (fresh.length === 0)
            return;
        for (const collision of fresh) {
            this.#told.add(describe(collision));
            console.log(`UDSpace: the key binding ${describe(collision)}`);
        }
        const lines = fresh.map(describe);
        const title = fresh.length === 1
            ? 'UDSpace: a key binding collides with a GNOME shortcut'
            : `UDSpace: ${fresh.length} key bindings collide with GNOME shortcuts`;
        this.#notification?.destroy();
        const notification = new MessageTray.Notification({
            source: MessageTray.getSystemSource(),
            title,
            body: lines.join('\n'),
        });
        const offered = fresh.filter(collision => collision.holders.length > 0);
        if (offered.length > 0) {
            notification.addAction('Turn the GNOME shortcuts off', () => {
                this.#turnedOff.choose(offered);
                // A combination told about may collide again later, as after a change in the
                // keyboard settings: it is told again then.
                for (const collision of offered)
                    this.#told.delete(describe(collision));
                this.#take(true);
            });
        }
        notification.connect('destroy', () => {
            if (this.#notification === notification)
                this.#notification = null;
        });
        this.#notification = notification;
        MessageTray.getSystemSource().addNotification(notification);
    }
}

