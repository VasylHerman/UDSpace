// The shortcuts of GNOME in the settings: read them, turn off the ones the user chose while
// UDSpace binds their combination, and give them back.
//
// The choices of the user and the shortcuts turned off now are kept in a file, so that a choice
// lasts and a shortcut turned off is given back even after the shell ended without disabling the
// extension.
//
// This module uses only GLib and Gio, not the shell, so it can be tried with `gjs` against the
// settings of a real system. Nothing here waits: the settings are read from memory and written
// in the background, and the file is read and written asynchronously.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import { fitsSchema, givenBack, readKept, samePlace, without, writeKept } from './keys.js';

/** @typedef {import('./keys.js').Shortcut} Shortcut */
/** @typedef {import('./keys.js').Collision} Collision */
/** @typedef {import('./keys.js').Kept} Kept */
/** @typedef {import('./keys.js').Place} Place */

/**
 * The settings that hold shortcuts of GNOME. `service` marks the settings service, whose
 * shortcuts the shell does not refuse. A schema that is not installed is left out.
 */
const SCHEMAS = [
    { id: 'org.gnome.desktop.wm.keybindings', service: false },
    { id: 'org.gnome.mutter.keybindings', service: false },
    { id: 'org.gnome.mutter.wayland.keybindings', service: false },
    { id: 'org.gnome.shell.keybindings', service: false },
    { id: 'org.gnome.settings-daemon.plugins.media-keys', service: true },
    // The dock and the tiling of Ubuntu.
    { id: 'org.gnome.shell.extensions.dash-to-dock', service: false },
    { id: 'org.gnome.shell.extensions.tiling-assistant', service: false },
];

/** The custom shortcuts of the settings service: a list of paths, one schema at each. */
const MEDIA_KEYS = 'org.gnome.settings-daemon.plugins.media-keys';
const CUSTOM_LIST = 'custom-keybindings';
const CUSTOM_SCHEMA = 'org.gnome.settings-daemon.plugins.media-keys.custom-keybinding';

/** The file the extension keeps its choices in: `$XDG_STATE_HOME/udspace/gnome-shortcuts.json`. */
function keptFile() {
    return Gio.File.new_for_path(
        GLib.build_filenamev([GLib.get_user_state_dir(), 'udspace', 'gnome-shortcuts.json']));
}

/** Reads and writes of the file, one after the other, also across a disable and an enable. */
let fileQueue = Promise.resolve();

/**
 * Reads the file the extension keeps, after every write started before.
 *
 * @returns {Promise<Kept>}
 */
function loadKept() {
    /** @type {Promise<Kept>} */
    const loaded = fileQueue.then(() => new Promise(resolve => {
        keptFile().load_contents_async(null, (file, result) => {
            try {
                const [, contents] = /** @type {Gio.File} */ (file).load_contents_finish(result);
                resolve(readKept(new TextDecoder().decode(contents)));
            } catch (error) {
                if (!(error instanceof GLib.Error && error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND)))
                    console.log(`UDSpace: the file of turned-off GNOME shortcuts cannot be read: ${String(error)}`);
                resolve(readKept(null));
            }
        });
    }));
    fileQueue = loaded.then(() => undefined);
    return loaded;
}

/**
 * Writes the file the extension keeps, after every read and write started before.
 *
 * @param {Kept} kept
 */
function saveKept(kept) {
    const text = writeKept(kept);
    fileQueue = fileQueue.then(async () => {
        const file = keptFile();
        try {
            await makeDirectory(/** @type {Gio.File} */ (file.get_parent()));
            await new Promise((resolve, reject) => {
                file.replace_contents_bytes_async(new GLib.Bytes(new TextEncoder().encode(text)),
                    null, false, Gio.FileCreateFlags.REPLACE_DESTINATION, null, (_file, result) => {
                        try {
                            resolve(file.replace_contents_finish(result));
                        } catch (error) {
                            reject(error);
                        }
                    });
            });
        } catch (error) {
            console.log(`UDSpace: the file of turned-off GNOME shortcuts cannot be written: ${String(error)}`);
        }
    });
}

/**
 * Makes a directory and the ones it is in, without waiting.
 *
 * @param {Gio.File} directory
 * @returns {Promise<void>}
 */
function makeDirectory(directory) {
    return new Promise((resolve, reject) => {
        directory.make_directory_async(GLib.PRIORITY_DEFAULT, null, (_directory, result) => {
            try {
                directory.make_directory_finish(result);
                resolve();
            } catch (error) {
                if (error instanceof GLib.Error && error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.EXISTS)) {
                    resolve();
                } else if (error instanceof GLib.Error &&
                    error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND) &&
                    directory.get_parent() !== null) {
                    makeDirectory(/** @type {Gio.File} */ (directory.get_parent()))
                        .then(() => makeDirectory(directory))
                        .then(resolve, reject);
                } else {
                    reject(error);
                }
            }
        });
    });
}

/**
 * The settings of a place, or null when they cannot be made safely: its schema or its key is not
 * installed, the key holds no accelerators, or the path does not fit the schema (see
 * `fitsSchema`). A place comes from the file of the extension or from the settings, and both
 * can hold anything: settings made from a bad place throw, report a critical error or read and
 * write a key at the wrong place, so every part is checked first.
 *
 * @param {Place} place
 * @returns {{ settings: Gio.Settings, single: boolean } | null}
 */
function settingsOf(place) {
    const schema = Gio.SettingsSchemaSource.get_default()?.lookup(place.schema, true) ?? null;
    if (schema === null || !fitsSchema(schema.get_path(), place.path) || !schema.has_key(place.key))
        return null;
    const type = keyType(schema, place.key);
    if (type !== 'as' && type !== 's')
        return null;
    try {
        const settings = place.path === null
            ? new Gio.Settings({ settings_schema: schema })
            : new Gio.Settings({ settings_schema: schema, path: place.path });
        return { settings, single: type === 's' };
    } catch (error) {
        console.log(`UDSpace: the settings ${place.schema} at ${String(place.path)} are left out: ${String(error)}`);
        return null;
    }
}

/**
 * The type of a key, such as `as` for a list of texts, or null when the schema has no such key.
 *
 * @param {Gio.SettingsSchema} schema
 * @param {string} key
 * @returns {string | null}
 */
function keyType(schema, key) {
    return schema.has_key(key) ? schema.get_key(key).get_value_type().dup_string() : null;
}

/**
 * The accelerators of a place.
 *
 * @param {{ settings: Gio.Settings, single: boolean }} found
 * @param {string} key
 * @returns {string[]}
 */
function valueOf(found, key) {
    if (!found.single)
        return found.settings.get_strv(key);
    const text = found.settings.get_string(key);
    return text === '' ? [] : [text];
}

/**
 * Sets the accelerators of a place. The settings are written in the background.
 *
 * @param {Place} place
 * @param {string[]} value
 */
function setValue(place, value) {
    const found = settingsOf(place);
    if (found === null)
        return;
    if (found.single)
        found.settings.set_string(place.key, value[0] ?? '');
    else
        found.settings.set_strv(place.key, value);
}

/**
 * Every shortcut of GNOME, read from the settings.
 *
 * @returns {Shortcut[]}
 */
export function readShortcuts() {
    const source = Gio.SettingsSchemaSource.get_default();
    if (source === null)
        return [];
    /** @type {Shortcut[]} */
    const shortcuts = [];
    for (const { id, service } of SCHEMAS) {
        const schema = source.lookup(id, true);
        if (schema === null || !fitsSchema(schema.get_path(), null))
            continue;
        const settings = new Gio.Settings({ settings_schema: schema });
        for (const key of schema.list_keys()) {
            const schemaKey = schema.get_key(key);
            if (schemaKey.get_value_type().dup_string() !== 'as')
                continue;
            shortcuts.push({
                schema: id,
                path: null,
                key,
                name: schemaKey.get_summary() || key,
                service,
                value: settings.get_strv(key),
            });
        }
    }
    const media = source.lookup(MEDIA_KEYS, true);
    const custom = source.lookup(CUSTOM_SCHEMA, true);
    if (media !== null && fitsSchema(media.get_path(), null) && keyType(media, CUSTOM_LIST) === 'as' &&
        custom !== null) {
        const paths = new Gio.Settings({ settings_schema: media }).get_strv(CUSTOM_LIST);
        for (const path of paths) {
            // A path the user or another program wrote: settingsOf leaves out one that is not
            // a path of the settings.
            const place = { schema: CUSTOM_SCHEMA, path, key: 'binding' };
            const found = settingsOf(place);
            if (found === null) {
                console.log(`UDSpace: the custom shortcut at "${path}" is left out: not a path of the settings`);
                continue;
            }
            const named = keyType(custom, 'name') === 's' ? found.settings.get_string('name') : '';
            shortcuts.push({
                ...place,
                name: named || 'a custom shortcut',
                service: true,
                value: valueOf(found, 'binding'),
            });
        }
    }
    return shortcuts;
}

/**
 * The shortcuts of GNOME the user chose to turn off, and the ones turned off now. A shortcut is
 * turned off only while UDSpace binds its combination, and given back when the connection ends.
 */
export class TurnedOff {
    /** @type {Kept} */
    #kept = { choices: [], turnedOff: [] };
    #loaded = false;
    #destroyed = false;

    /** @param {() => void} onLoaded - the choices were read: apply them */
    constructor(onLoaded) {
        loadKept().then(kept => {
            if (this.#destroyed)
                return;
            this.#kept = kept;
            this.#loaded = true;
            // Shortcuts still turned off from a shell that ended without disabling the
            // extension are given back first.
            if (this.#kept.turnedOff.length > 0)
                this.giveBack();
            onLoaded();
        }).catch(error => console.log(`UDSpace: the turned-off GNOME shortcuts were not read: ${String(error)}`));
    }

    /** Whether the choices of the user were read. */
    get loaded() {
        return this.#loaded;
    }

    /**
     * Turns off the shortcuts the user chose for these combinations. Returns whether a setting
     * was changed.
     *
     * @param {string[]} wanted - the combinations UDSpace binds now
     * @returns {boolean}
     */
    apply(wanted) {
        if (!this.#loaded)
            return false;
        let changed = false;
        for (const choice of this.#kept.choices) {
            if (!wanted.includes(choice.combo))
                continue;
            if (this.#kept.turnedOff.some(off => samePlace(off, choice) && off.combo === choice.combo))
                continue;
            const found = settingsOf(choice);
            if (found === null)
                continue;
            const before = valueOf(found, choice.key);
            const after = without(before, choice.combo);
            if (after.length === before.length)
                continue;
            this.#kept.turnedOff.push({
                ...choice,
                before,
                removed: before.filter(text => !after.includes(text)),
            });
            setValue(choice, after);
            changed = true;
        }
        if (changed)
            saveKept(this.#kept);
        return changed;
    }

    /**
     * The user chose to turn off the shortcuts that hold these combinations.
     *
     * @param {Collision[]} found
     */
    choose(found) {
        if (!this.#loaded)
            return;
        for (const collision of found) {
            for (const holder of collision.holders) {
                const choice = { schema: holder.schema, path: holder.path, key: holder.key, combo: collision.combo };
                if (!this.#kept.choices.some(known => samePlace(known, choice) && known.combo === choice.combo))
                    this.#kept.choices.push(choice);
            }
        }
        saveKept(this.#kept);
    }

    /** Gives back every shortcut turned off, the last one first. */
    giveBack() {
        if (!this.#loaded || this.#kept.turnedOff.length === 0)
            return;
        for (const off of [...this.#kept.turnedOff].reverse()) {
            const found = settingsOf(off);
            if (found !== null)
                setValue(off, givenBack(valueOf(found, off.key), off.before, off.removed));
        }
        this.#kept.turnedOff = [];
        saveKept(this.#kept);
    }

    /** Gives back every shortcut and stops. */
    destroy() {
        this.giveBack();
        this.#destroyed = true;
    }
}
