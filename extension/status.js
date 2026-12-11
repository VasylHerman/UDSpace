// What the top-bar icon shows, as UDSpace sends it in a `status` message, and the lines of its
// menu. UDSpace works it all out; this module only reads it.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell.

/**
 * What a line of the menu does when it is chosen. The extension sends it back to UDSpace as it
 * was given, without reading it.
 *
 * @typedef {Record<string, unknown>} Action
 */

/**
 * A line of the menu.
 *
 * @typedef {{ kind: 'separator' }
 *   | { kind: 'text', text: string }
 *   | { kind: 'item', title: string, action: Action, checked: boolean }
 *   | { kind: 'submenu', title: string, checked: boolean, entries: Entry[] }} Entry
 */

/**
 * What the top-bar icon shows.
 *
 * @typedef {object} Status
 * @property {string} text - the text next to the icon
 * @property {boolean} paused - whether the pause symbol shows before the text
 * @property {Entry[]} menu - the lines of the menu, top to bottom
 */

/**
 * Reads the body of a `status` message. Returns null when it is not as the protocol says; a line
 * of the menu that is not is left out.
 *
 * @param {unknown} body
 * @returns {Status | null}
 */
export function readStatus(body) {
    const fields = asObject(body);
    if (fields === null || typeof fields.text !== 'string' || typeof fields.paused !== 'boolean' ||
        !Array.isArray(fields.menu))
        return null;
    return { text: fields.text, paused: fields.paused, menu: readEntries(fields.menu, true) };
}

/**
 * The lines of a menu that are as the protocol says.
 *
 * @param {unknown[]} list
 * @param {boolean} top - whether this is the menu itself, where a line may open a submenu; a
 *   submenu in a submenu is shown as a line of its own, as the shell has no deeper menus
 * @returns {Entry[]}
 */
function readEntries(list, top) {
    /** @type {Entry[]} */
    const entries = [];
    for (const value of list) {
        const entry = readEntry(value, top);
        if (entry !== null)
            entries.push(entry);
    }
    return entries;
}

/**
 * @param {unknown} value
 * @param {boolean} top
 * @returns {Entry | null}
 */
function readEntry(value, top) {
    const message = asObject(value);
    if (message === null)
        return null;
    const keys = Object.keys(message);
    if (keys.length !== 1)
        return null;
    const name = keys[0];
    const fields = asObject(message[name]);
    if (fields === null)
        return null;
    switch (name) {
    case 'separator':
        return { kind: 'separator' };
    case 'text':
        return typeof fields.text === 'string' ? { kind: 'text', text: fields.text } : null;
    case 'item':
    case 'submenu': {
        const action = asObject(fields.action);
        if (typeof fields.title !== 'string' || typeof fields.checked !== 'boolean')
            return null;
        if (name === 'submenu' && top && Array.isArray(fields.entries)) {
            return {
                kind: 'submenu',
                title: fields.title,
                checked: fields.checked,
                entries: readEntries(fields.entries, false),
            };
        }
        return action !== null
            ? { kind: 'item', title: fields.title, action, checked: fields.checked }
            : null;
    }
    default:
        return null;
    }
}

/**
 * Whether an address may be opened from the menu: one of the web.
 *
 * @param {unknown} url
 * @returns {url is string}
 */
export function isWebAddress(url) {
    return typeof url === 'string' && /^https?:\/\/[^\s]+$/.test(url);
}

/**
 * Whether a path may be opened from the menu: an absolute one.
 *
 * @param {unknown} path
 * @returns {path is string}
 */
export function isAbsolutePath(path) {
    return typeof path === 'string' && path.startsWith('/') && !path.includes('\0');
}

/**
 * @param {unknown} value
 * @returns {Record<string, unknown> | null}
 */
function asObject(value) {
    return typeof value === 'object' && value !== null && !Array.isArray(value)
        ? /** @type {Record<string, unknown>} */ (value)
        : null;
}
