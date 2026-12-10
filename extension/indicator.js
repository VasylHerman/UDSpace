// The icon of UDSpace in the top bar. For now it shows only the state of the connection.

import Clutter from 'gi://Clutter';
import St from 'gi://St';

import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

/** @typedef {import('./connection.js').State} State */

/** The opacity of the icon while UDSpace is not connected, out of 255. */
const AWAY_OPACITY = 120;

/** The top-bar icon. {@link Indicator.destroy} removes it with everything it holds. */
export class Indicator {
    /** The button in the top bar, for `Main.panel.addToStatusArea`. */
    button = new PanelMenu.Button(0.0, 'UDSpace', false);
    #label = new St.Label({ text: 'UD', y_align: Clutter.ActorAlign.CENTER });
    #status = new PopupMenu.PopupMenuItem('', { reactive: false });

    constructor() {
        this.button.add_child(this.#label);
        if (this.button.menu instanceof PopupMenu.PopupMenu)
            this.button.menu.addMenuItem(this.#status);
        this.showState('waiting', '');
    }

    /**
     * Shows the state of the connection.
     *
     * @param {State} state
     * @param {string} detail - the version of UDSpace when connected, the reason when refused
     */
    showState(state, detail) {
        const text = describe(state, detail);
        this.#label.opacity = state === 'connected' ? 255 : AWAY_OPACITY;
        this.#status.label.text = text;
        this.button.accessible_name = `UDSpace: ${text}`;
    }

    /** Removes the icon from the top bar and destroys it. */
    destroy() {
        this.button.destroy();
    }
}

/**
 * @param {State} state
 * @param {string} detail
 * @returns {string}
 */
function describe(state, detail) {
    switch (state) {
    case 'connected':
        return `Connected to UDSpace ${detail}`;
    case 'connecting':
        return 'Connecting to UDSpace';
    case 'refused':
        return detail;
    default:
        return 'Waiting for UDSpace to start';
    }
}
