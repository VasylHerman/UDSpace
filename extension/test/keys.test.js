// Tests of the pure module of key combinations and GNOME shortcuts. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import {
    KEYSYMS,
    accelerator,
    collisions,
    comboOfAccelerator,
    describe,
    givenBack,
    readCombo,
    readKept,
    without,
    writeKept,
} from '../keys.js';

/** @typedef {import('../keys.js').Shortcut} Shortcut */

/**
 * @param {Partial<Shortcut> & { value: string[] }} fields
 * @returns {Shortcut}
 */
function shortcut(fields) {
    return {
        schema: 'org.gnome.desktop.wm.keybindings',
        path: null,
        key: 'some-key',
        name: 'Some shortcut',
        service: false,
        ...fields,
    };
}

test('every key name of the core has a key symbol of the shell, and no other', () => {
    const source = readFileSync(new URL('../../crates/udspace-core/src/keys.rs', import.meta.url), 'utf8');
    const table = source.slice(source.indexOf('pub const KEY_GROUPS'), source.indexOf('pub const MODIFIER_NAMES'));
    const names = [...table.matchAll(/"([^"]+)"/g)].map(match => match[1])
        .filter(name => !/^[A-Z]/.test(name));
    assert.ok(names.length > 90, 'the table of the core was read');
    assert.deepEqual([...names].sort(), Object.keys(KEYSYMS).sort());
});

test('a combination of UDSpace is written as an accelerator of the shell', () => {
    assert.equal(accelerator('alt-h'), '<Alt>h');
    assert.equal(accelerator('alt-shift-semicolon'), '<Alt><Shift>semicolon');
    assert.equal(accelerator('cmd-ctrl-alt-shift-1'), '<Super><Control><Alt><Shift>1');
    assert.equal(accelerator('shift-cmd-tab'), '<Super><Shift>Tab', 'any order of the modifiers');
    assert.equal(accelerator('esc'), 'Escape');
    assert.equal(accelerator('backtick'), 'grave');
    assert.equal(accelerator('alt-pageUp'), '<Alt>Page_Up');
    assert.equal(accelerator('keypadPlus'), 'KP_Add');
    assert.equal(accelerator('hyper-h'), null);
    assert.equal(accelerator('alt-alt-h'), null);
    assert.equal(accelerator('alt-toString'), null);
    assert.equal(accelerator('alt-'), null);
});

test('a combination is read with its modifiers in the order UDSpace writes them', () => {
    assert.deepEqual(readCombo('shift-alt-h'), { modifiers: ['alt', 'shift'], key: 'h' });
    assert.equal(readCombo('alt-constructor'), null);
});

test('an accelerator of the shell is read as the combination it stands for', () => {
    assert.equal(comboOfAccelerator('<Alt>Tab'), 'alt-tab');
    assert.equal(comboOfAccelerator('<Shift><Alt>Tab'), 'alt-shift-tab');
    assert.equal(comboOfAccelerator('<Primary><Alt>F1'), 'ctrl-alt-f1');
    assert.equal(comboOfAccelerator('<Ctrl><Shift><Alt>R'), 'ctrl-alt-shift-r');
    assert.equal(comboOfAccelerator('<Super>Above_Tab'), 'cmd-backtick');
    assert.equal(comboOfAccelerator('<Super><Shift>Page_Up'), 'cmd-shift-pageUp');
    assert.equal(comboOfAccelerator('<Mod4>l'), 'cmd-l');
    assert.equal(comboOfAccelerator('Escape'), 'esc');
    assert.equal(comboOfAccelerator('XF86Display'), null, 'a key UDSpace has no name for');
    assert.equal(comboOfAccelerator('<Hyper>a'), null, 'a modifier UDSpace has no name for');
    assert.equal(comboOfAccelerator('<Constructor>a'), null);
    assert.equal(comboOfAccelerator(''), null);
    assert.equal(comboOfAccelerator('/org/gnome/settings-daemon/custom0/'), null);
});

test('a combination the shell refused collides with the shortcut that holds it', () => {
    const switcher = shortcut({ key: 'switch-applications', name: 'Switch applications', value: ['<Super>Tab', '<Alt>Tab'] });
    const found = collisions(['alt-tab', 'alt-h'], new Set(['alt-tab']), [switcher]);
    assert.deepEqual(found, [{ combo: 'alt-tab', refused: true, holders: [switcher] }]);
    assert.equal(describe(found[0]), 'alt-tab: Switch applications');
});

test('a combination of the settings service collides although the shell gave it', () => {
    const lock = shortcut({ schema: 'org.gnome.settings-daemon.plugins.media-keys', key: 'screensaver', name: 'Lock screen', service: true, value: ['<Super>l'] });
    const minimize = shortcut({ key: 'minimize', name: 'Hide window', value: ['<Super>h'] });
    const found = collisions(['cmd-l', 'cmd-h'], new Set(), [lock, minimize]);
    assert.deepEqual(found.map(collision => collision.combo), ['cmd-l'],
        'a shortcut of the shell that did not refuse is not in the way');
});

test('a combination refused by something no setting names is told without a holder', () => {
    const found = collisions(['alt-x'], new Set(['alt-x']), []);
    assert.equal(describe(found[0]), 'alt-x: taken by GNOME Shell or another extension');
});

test('a shortcut turned off loses only the accelerators of the combination', () => {
    assert.deepEqual(without(['<Super>Tab', '<Alt>Tab'], 'alt-tab'), ['<Super>Tab']);
    assert.deepEqual(without(['<Shift><Alt>Tab'], 'alt-shift-tab'), []);
});

test('a shortcut given back gets its value back, and keeps a change the user made meanwhile', () => {
    const before = ['<Super>Tab', '<Alt>Tab'];
    assert.deepEqual(givenBack(['<Super>Tab'], before, ['<Alt>Tab']), before);
    assert.deepEqual(givenBack(['<Super>w'], before, ['<Alt>Tab']), ['<Super>w', '<Alt>Tab']);
    assert.deepEqual(givenBack(before, before, ['<Alt>Tab']), before, 'given back already');
});

test('two combinations turned off on one shortcut are given back in reverse order', () => {
    const first = ['<Super>Tab', '<Alt>Tab', '<Alt>w'];
    const second = without(first, 'alt-tab');
    const now = without(second, 'alt-w');
    const afterSecond = givenBack(now, second, ['<Alt>w']);
    assert.deepEqual(givenBack(afterSecond, first, ['<Alt>Tab']), first);
});

test('the kept file is read back as it was written, and a broken one as nothing', () => {
    const kept = {
        choices: [{ schema: 's', path: null, key: 'k', combo: 'alt-tab' }],
        turnedOff: [{ schema: 's', path: '/p/', key: 'binding', combo: 'cmd-l', before: ['<Super>l'], removed: ['<Super>l'] }],
    };
    assert.deepEqual(readKept(writeKept(kept)), kept);
    assert.deepEqual(readKept(null), { choices: [], turnedOff: [] });
    assert.deepEqual(readKept('not json'), { choices: [], turnedOff: [] });
    assert.deepEqual(readKept('{"choices":[{"schema":1}],"turned_off":[{"schema":"s","key":"k","combo":"x","before":"no"}]}'),
        { choices: [], turnedOff: [] });
});
