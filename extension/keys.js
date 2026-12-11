// Key combinations of UDSpace, the accelerators of the shell, and the shortcuts of GNOME they
// collide with.
//
// UDSpace writes a combination as modifiers and a key joined by dashes, such as `alt-shift-h`,
// with the modifiers in the order `cmd`, `ctrl`, `alt`, `shift`. The shell writes it as an
// accelerator, such as `<Alt><Shift>h`. `cmd` is the Super key.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell.

/** The modifiers of UDSpace in the order they are written, with the name the shell gives each. */
const MODIFIERS = /** @type {const} */ ([
    ['cmd', 'Super'],
    ['ctrl', 'Control'],
    ['alt', 'Alt'],
    ['shift', 'Shift'],
]);

/** Other names the shell accepts for a modifier, in lower case. */
const MODIFIER_ALIASES = new Map([
    ['super', 'cmd'],
    ['mod4', 'cmd'],
    ['control', 'ctrl'],
    ['ctrl', 'ctrl'],
    ['primary', 'ctrl'],
    ['alt', 'alt'],
    ['mod1', 'alt'],
    ['shift', 'shift'],
]);

/**
 * The key symbol of the shell for each key name of UDSpace. A key name is a physical key of the
 * QWERTY layout; the shell finds the key that types the symbol on any level, so `<Shift>1` is the
 * key 1 with Shift held.
 *
 * @type {Readonly<Record<string, string>>}
 */
export const KEYSYMS = Object.freeze({
    ...Object.fromEntries([...'abcdefghijklmnopqrstuvwxyz0123456789'].map(key => [key, key])),
    minus: 'minus',
    equal: 'equal',
    period: 'period',
    comma: 'comma',
    slash: 'slash',
    backslash: 'backslash',
    quote: 'apostrophe',
    semicolon: 'semicolon',
    backtick: 'grave',
    leftSquareBracket: 'bracketleft',
    rightSquareBracket: 'bracketright',
    space: 'space',
    enter: 'Return',
    esc: 'Escape',
    backspace: 'BackSpace',
    tab: 'Tab',
    left: 'Left',
    down: 'Down',
    up: 'Up',
    right: 'Right',
    home: 'Home',
    end: 'End',
    pageUp: 'Page_Up',
    pageDown: 'Page_Down',
    forwardDelete: 'Delete',
    ...Object.fromEntries(Array.from({ length: 20 }, (_, index) => [`f${index + 1}`, `F${index + 1}`])),
    ...Object.fromEntries(Array.from({ length: 10 }, (_, index) => [`keypad${index}`, `KP_${index}`])),
    // The key in the place of Clear on the keypad of a Mac.
    keypadClear: 'Num_Lock',
    keypadDecimalMark: 'KP_Decimal',
    keypadDivide: 'KP_Divide',
    keypadEnter: 'KP_Enter',
    keypadEqual: 'KP_Equal',
    keypadMinus: 'KP_Subtract',
    keypadMultiply: 'KP_Multiply',
    keypadPlus: 'KP_Add',
});

/**
 * Other symbols of the shell for a key, in lower case. `Above_Tab` is how the shell names the key
 * above Tab, whatever it types.
 *
 * @type {Readonly<Record<string, string>>}
 */
const KEYSYM_ALIASES = Object.freeze({
    above_tab: 'backtick',
    iso_left_tab: 'tab',
    prior: 'pageUp',
    next: 'pageDown',
    escape: 'esc',
    kp_delete: 'forwardDelete',
});

/** The key name of UDSpace for each key symbol of the shell, in lower case. */
const KEY_BY_SYMBOL = new Map([
    ...Object.entries(KEYSYMS).map(([key, symbol]) => /** @type {[string, string]} */ ([symbol.toLowerCase(), key])),
    ...Object.entries(KEYSYM_ALIASES),
]);

/**
 * A combination of UDSpace as its modifiers and its key.
 *
 * @typedef {{ modifiers: string[], key: string }} Combo
 */

/**
 * Reads a combination of UDSpace. Returns null when it is not modifiers and a key of
 * {@link KEYSYMS} joined by dashes, or names a modifier twice.
 *
 * @param {string} text
 * @returns {Combo | null}
 */
export function readCombo(text) {
    const parts = text.split('-');
    const key = parts.pop() ?? '';
    if (!Object.hasOwn(KEYSYMS, key))
        return null;
    /** @type {string[]} */
    const modifiers = [];
    for (const part of parts) {
        if (!MODIFIERS.some(([name]) => name === part) || modifiers.includes(part))
            return null;
        modifiers.push(part);
    }
    return { modifiers: inOrder(modifiers), key };
}

/**
 * A combination written the way UDSpace writes it: the modifiers in their order.
 *
 * @param {Combo} combo
 * @returns {string}
 */
export function writeCombo(combo) {
    return [...inOrder(combo.modifiers), combo.key].join('-');
}

/**
 * The accelerator of the shell for a combination of UDSpace, such as `<Alt><Shift>h` for
 * `alt-shift-h`, or null when the text is not a combination.
 *
 * @param {string} text
 * @returns {string | null}
 */
export function accelerator(text) {
    const combo = readCombo(text);
    if (combo === null)
        return null;
    const modifiers = MODIFIERS
        .filter(([name]) => combo.modifiers.includes(name))
        .map(([, shell]) => `<${shell}>`)
        .join('');
    return `${modifiers}${KEYSYMS[combo.key]}`;
}

/**
 * The combination of UDSpace an accelerator of the shell stands for, written the way UDSpace
 * writes it, or null when it has a modifier or a key UDSpace has no name for, or is empty.
 *
 * @param {string} text - such as `<Shift><Alt>Tab` or `<Primary><Alt>F1`
 * @returns {string | null}
 */
export function comboOfAccelerator(text) {
    /** @type {string[]} */
    const modifiers = [];
    let rest = text.trim();
    for (;;) {
        const match = /^<([^>]*)>/.exec(rest);
        if (match === null)
            break;
        const modifier = MODIFIER_ALIASES.get(match[1].toLowerCase());
        if (modifier === undefined)
            return null;
        if (!modifiers.includes(modifier))
            modifiers.push(modifier);
        rest = rest.slice(match[0].length);
    }
    const key = KEY_BY_SYMBOL.get(rest.toLowerCase());
    if (key === undefined)
        return null;
    return writeCombo({ modifiers, key });
}

/**
 * @param {string[]} modifiers
 * @returns {string[]}
 */
function inOrder(modifiers) {
    return MODIFIERS.map(([name]) => name).filter(name => modifiers.includes(name));
}

// Shortcuts of GNOME.

/**
 * A key of the settings that holds shortcuts of GNOME.
 *
 * - `schema`, `path` and `key` say where it is; `path` is null but for a custom shortcut.
 * - `name` is what the user sees in the keyboard settings, such as "Switch applications".
 * - `service` is true for a shortcut of the settings service, which the shell does not refuse
 *   to UDSpace although it is taken.
 * - `value` is its accelerators; a key that holds one accelerator as a string is a list of one,
 *   or of none when it is empty.
 *
 * @typedef {object} Shortcut
 * @property {string} schema
 * @property {string | null} path
 * @property {string} key
 * @property {string} name
 * @property {boolean} service
 * @property {string[]} value
 */

/**
 * A combination of UDSpace that collides with shortcuts of GNOME.
 *
 * @typedef {object} Collision
 * @property {string} combo - as UDSpace writes it
 * @property {boolean} refused - whether the shell refused it to UDSpace
 * @property {Shortcut[]} holders - the shortcuts of GNOME that hold it; none when the shell
 *   refused it and no setting holds it, as for a shortcut of another extension
 */

/**
 * Whether a shortcut holds a combination.
 *
 * @param {Shortcut} shortcut
 * @param {string} combo - as UDSpace writes it
 * @returns {boolean}
 */
export function holds(shortcut, combo) {
    return shortcut.value.some(text => comboOfAccelerator(text) === combo);
}

/**
 * The combinations UDSpace wants that collide with shortcuts of GNOME: each one the shell
 * refused, and each one a shortcut of the settings service holds, which the shell does not
 * refuse.
 *
 * @param {string[]} wanted - the combinations UDSpace wants, as it writes them
 * @param {ReadonlySet<string>} refused - those the shell refused
 * @param {Shortcut[]} shortcuts - every shortcut of GNOME
 * @returns {Collision[]}
 */
export function collisions(wanted, refused, shortcuts) {
    /** @type {Collision[]} */
    const found = [];
    for (const combo of wanted) {
        const holders = shortcuts.filter(shortcut => holds(shortcut, combo));
        const isRefused = refused.has(combo);
        if (isRefused || holders.some(holder => holder.service))
            found.push({ combo, refused: isRefused, holders });
    }
    return found;
}

/**
 * One line for the user about a collision, such as `alt-tab: Switch applications`.
 *
 * @param {Collision} collision
 * @returns {string}
 */
export function describe(collision) {
    if (collision.holders.length === 0)
        return `${collision.combo}: taken by GNOME Shell or another extension`;
    return `${collision.combo}: ${collision.holders.map(holder => holder.name).join(', ')}`;
}

/**
 * The value of a shortcut without the accelerators of a combination.
 *
 * @param {string[]} value
 * @param {string} combo - as UDSpace writes it
 * @returns {string[]}
 */
export function without(value, combo) {
    return value.filter(text => comboOfAccelerator(text) !== combo);
}

/**
 * The value of a shortcut given back: the value it had before UDSpace turned it off when only
 * what UDSpace removed is missing, and otherwise the value the user has now with what UDSpace
 * removed added at the end, so that a change the user made meanwhile stays.
 *
 * @param {string[]} now
 * @param {string[]} before - the value before UDSpace turned it off
 * @param {string[]} removed - the accelerators UDSpace removed
 * @returns {string[]}
 */
export function givenBack(now, before, removed) {
    const expected = before.filter(text => !removed.includes(text));
    if (sameList(now, expected))
        return [...before];
    return [...now, ...removed.filter(text => !now.includes(text))];
}

/**
 * @param {string[]} a
 * @param {string[]} b
 * @returns {boolean}
 */
function sameList(a, b) {
    return a.length === b.length && a.every((item, index) => item === b[index]);
}

// Where settings are.

/**
 * Whether a text is a path of the settings: it starts and ends with `/` and has no empty part.
 * The settings of a schema without a path of its own are at such a path, such as a custom
 * shortcut at `/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/`.
 *
 * @param {unknown} path
 * @returns {path is string}
 */
export function isSettingsPath(path) {
    return typeof path === 'string' && path.startsWith('/') && path.endsWith('/') &&
        !path.includes('//');
}

/**
 * Whether settings of a schema may be made with a path. A schema with a path of its own takes
 * none; a schema without one, which can be at many places, needs a path of the settings. Any
 * other pair makes the settings refuse, or reach a key at the wrong place, so it is left out.
 *
 * @param {string | null} schemaPath - the path of the schema, null when it has none
 * @param {string | null} path - the path asked for
 * @returns {boolean}
 */
export function fitsSchema(schemaPath, path) {
    return schemaPath === null ? isSettingsPath(path) : path === null;
}

// Taking combinations.

/**
 * Whether the extension takes the combinations UDSpace wants now. It waits until the choices of
 * the user are read, so that a shortcut the user turned off before is turned off first, and a
 * collision the user settled is not told again.
 *
 * @param {boolean} loaded - whether the choices of the user were read
 * @param {string[]} wanted - the combinations UDSpace wants
 * @returns {boolean}
 */
export function readyToTake(loaded, wanted) {
    return loaded && wanted.length > 0;
}

/**
 * What follows taking the combinations: ask again a moment later for those the shell refused when
 * a shortcut of GNOME was turned off just now, as the shell takes that change on a later turn of
 * its main loop; else tell the user about the collisions.
 *
 * @param {{ changed: boolean, mayRetry: boolean, refused: number }} taken
 * @returns {'retry' | 'tell'}
 */
export function afterTaking({ changed, mayRetry, refused }) {
    return changed && mayRetry && refused > 0 ? 'retry' : 'tell';
}

// What is kept between sessions.

/**
 * Where a shortcut of GNOME is in the settings.
 *
 * @typedef {{ schema: string, path: string | null, key: string }} Place
 */

/**
 * A shortcut of GNOME the user chose to turn off while UDSpace binds a combination.
 *
 * @typedef {Place & { combo: string }} Choice
 */

/**
 * A shortcut of GNOME turned off now: what to give back.
 *
 * @typedef {Place & { combo: string, before: string[], removed: string[] }} TurnedOff
 */

/**
 * What the extension keeps in its file: the choices of the user, and the shortcuts turned off
 * now, so that they are given back after the shell ended without disabling the extension.
 *
 * @typedef {{ choices: Choice[], turnedOff: TurnedOff[] }} Kept
 */

/**
 * Whether two places are the same key of the settings.
 *
 * @param {Place} a
 * @param {Place} b
 * @returns {boolean}
 */
export function samePlace(a, b) {
    return a.schema === b.schema && a.path === b.path && a.key === b.key;
}

/**
 * Reads the file the extension keeps. A file that is missing or not as this module writes it
 * reads as nothing kept, leaving out each entry that is not as it should be.
 *
 * @param {string | null} text
 * @returns {Kept}
 */
export function readKept(text) {
    /** @type {Kept} */
    const kept = { choices: [], turnedOff: [] };
    if (text === null)
        return kept;
    /** @type {unknown} */
    let value;
    try {
        value = JSON.parse(text);
    } catch {
        return kept;
    }
    if (typeof value !== 'object' || value === null)
        return kept;
    const fields = /** @type {Record<string, unknown>} */ (value);
    for (const item of Array.isArray(fields.choices) ? fields.choices : []) {
        const place = readPlace(item);
        const combo = place && /** @type {Record<string, unknown>} */ (item).combo;
        if (place !== null && typeof combo === 'string')
            kept.choices.push({ ...place, combo });
    }
    for (const item of Array.isArray(fields.turned_off) ? fields.turned_off : []) {
        const place = readPlace(item);
        if (place === null)
            continue;
        const { combo, before, removed } = /** @type {Record<string, unknown>} */ (item);
        if (typeof combo === 'string' && isTextList(before) && isTextList(removed))
            kept.turnedOff.push({ ...place, combo, before, removed });
    }
    return kept;
}

/**
 * The text of the file the extension keeps.
 *
 * @param {Kept} kept
 * @returns {string}
 */
export function writeKept(kept) {
    return `${JSON.stringify({ choices: kept.choices, turned_off: kept.turnedOff }, null, 2)}\n`;
}

/**
 * @param {unknown} item
 * @returns {Place | null}
 */
function readPlace(item) {
    if (typeof item !== 'object' || item === null)
        return null;
    const { schema, path, key } = /** @type {Record<string, unknown>} */ (item);
    if (typeof schema !== 'string' || schema === '' || typeof key !== 'string' || key === '')
        return null;
    if (path === null || path === undefined)
        return { schema, path: null, key };
    return isSettingsPath(path) ? { schema, path, key } : null;
}

/**
 * @param {unknown} value
 * @returns {value is string[]}
 */
function isTextList(value) {
    return Array.isArray(value) && value.every(item => typeof item === 'string');
}
