// The icon of UDSpace in the top bar. It draws what UDSpace sends in its `status` message: the
// text next to the icon and the lines of the menu. It works nothing out itself: a line that is
// chosen sends its action back to UDSpace as it was given. Without UDSpace it shows the state of
// the connection.

import Clutter from 'gi://Clutter';
import Pango from 'gi://Pango';
import St from 'gi://St';

import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

/** @typedef {import('./connection.js').State} State */
/** @typedef {import('./status.js').Action} Action */
/** @typedef {import('./status.js').Entry} Entry */
/** @typedef {import('./status.js').Status} Status */

/** The opacity of the icon while UDSpace is not connected, out of 255. */
const AWAY_OPACITY = 120;

/** The text of the icon before UDSpace says what to show. */
const NAME = 'UD';

/** How wide a line of text in the menu may be before it wraps, such as a message. */
const TEXT_WIDTH = 'max-width: 36em';

/** The symbol before the text while UDSpace is paused. */
const PAUSE_ICON = 'media-playback-pause-symbolic';

/**
 * What the indicator tells its owner.
 *
 * @typedef {object} Choices
 * @property {() => void} opened - the user opened the menu
 * @property {(action: Action) => void} chosen - the user chose a line of the menu
 */

/** The top-bar icon. {@link Indicator.destroy} removes it with everything it holds. */
export class Indicator {
    /** The button in the top bar, for `Main.panel.addToStatusArea`. */
    button = new PanelMenu.Button(0.0, 'UDSpace', false);
    #box = new St.BoxLayout();
    #pause = new St.Icon({ icon_name: PAUSE_ICON, style_class: 'system-status-icon', visible: false });
    #label = new St.Label({ text: NAME, y_align: Clutter.ActorAlign.CENTER });
    /** @type {Choices} */
    #choices;
    /** The state of the connection and its detail, shown while there is no status. */
    #state = '';
    /** @type {Status | null} */
    #status = null;
    /** A status that came while the menu was open: the menu is built again once it closes. */
    #menuStale = false;

    /** @param {Choices} choices */
    constructor(choices) {
        this.#choices = choices;
        this.#box.add_child(this.#pause);
        this.#box.add_child(this.#label);
        this.button.add_child(this.#box);
        this.#menu()?.connect('open-state-changed', (_menu, open) => {
            if (open) {
                this.#choices.opened();
            } else if (this.#menuStale) {
                this.#menuStale = false;
                this.#buildMenu();
            }
            return undefined;
        });
        this.showState('waiting', '');
    }

    /**
     * Shows the state of the connection. Any state but connected forgets the status of UDSpace.
     *
     * @param {State} state
     * @param {string} detail - the version of UDSpace when connected, the reason when refused
     */
    showState(state, detail) {
        this.#state = describe(state, detail);
        if (state !== 'connected')
            this.#status = null;
        this.#label.opacity = state === 'connected' ? 255 : AWAY_OPACITY;
        this.#draw();
    }

    /**
     * Shows what UDSpace sent.
     *
     * @param {Status} status
     */
    showStatus(status) {
        this.#status = status;
        this.#draw();
    }

    /** Removes the icon from the top bar and destroys it. */
    destroy() {
        this.button.destroy();
    }

    #draw() {
        const status = this.#status;
        if (status === null) {
            this.#pause.visible = false;
            this.#label.text = NAME;
            this.#label.visible = true;
            this.button.accessible_name = `UDSpace: ${this.#state}`;
        } else {
            this.#pause.visible = status.paused;
            this.#label.text = status.text;
            this.#label.visible = status.text !== '' || !status.paused;
            const said = [status.paused ? 'paused' : '', status.text].filter(part => part !== '');
            this.button.accessible_name = `UDSpace: ${said.join(' ')}`;
        }
        if (this.#menu()?.isOpen)
            this.#menuStale = true;
        else
            this.#buildMenu();
    }

    /** Builds the menu again from the status, or from the state of the connection without one. */
    #buildMenu() {
        const menu = this.#menu();
        if (menu === null)
            return;
        menu.removeAll();
        const status = this.#status;
        if (status === null) {
            menu.addMenuItem(textItem(this.#state));
            return;
        }
        for (const entry of status.menu) {
            const item = this.#item(entry);
            if (item instanceof PopupMenu.PopupSubMenuMenuItem) {
                for (const inner of entry.kind === 'submenu' ? entry.entries : [])
                    item.menu.addMenuItem(this.#item(inner));
            }
            menu.addMenuItem(item);
        }
    }

    /**
     * The line of the menu for an entry. A submenu is returned empty.
     *
     * @param {Entry} entry
     * @returns {PopupMenu.PopupBaseMenuItem}
     */
    #item(entry) {
        switch (entry.kind) {
        case 'separator':
            return new PopupMenu.PopupSeparatorMenuItem();
        case 'text':
            return textItem(entry.text);
        case 'submenu': {
            const item = new PopupMenu.PopupSubMenuMenuItem(entry.title, false);
            // The rows of workspaces line up their columns with spaces.
            item.label.style = 'font-family: monospace';
            item.setOrnament(ornament(entry.checked));
            return item;
        }
        case 'item': {
            const item = new PopupMenu.PopupMenuItem(entry.title);
            item.setOrnament(ornament(entry.checked));
            const action = entry.action;
            item.connect('activate', () => this.#choices.chosen(action));
            return item;
        }
        }
    }

    /** @returns {PopupMenu.PopupMenu | null} */
    #menu() {
        return this.button.menu instanceof PopupMenu.PopupMenu ? this.button.menu : null;
    }
}

/**
 * A line of the menu that cannot be chosen. A long one, such as a message, wraps.
 *
 * @param {string} text
 * @returns {PopupMenu.PopupMenuItem}
 */
function textItem(text) {
    const item = new PopupMenu.PopupMenuItem(text, { reactive: false });
    item.label.style = TEXT_WIDTH;
    item.label.clutter_text.line_wrap = true;
    item.label.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
    item.label.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
    return item;
}

/**
 * The mark before a line of the menu.
 *
 * @param {boolean} checked
 * @returns {PopupMenu.Ornament}
 */
function ornament(checked) {
    return checked ? PopupMenu.Ornament.CHECK : PopupMenu.Ornament.NONE;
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
