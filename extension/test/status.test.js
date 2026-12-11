// Tests of the pure status module. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { isAbsolutePath, isWebAddress, readStatus } from '../status.js';

// A status as UDSpace sends it: the same line is checked on the side of UDSpace.
const LINE = '{"text":"1 !","paused":false,"menu":[' +
    '{"text":{"text":"UDSpace 1 · arranging"}},{"separator":{}},' +
    '{"submenu":{"title":"1   Files","action":{"workspace":{"name":"1"}},' +
    '"checked":true,"entries":[{"item":{"title":"Files — Home",' +
    '"action":{"focus_window":{"window":"7"}},"checked":false}}]}},' +
    '{"item":{"title":"Pause","action":{"set_enabled":{"enabled":false}},' +
    '"checked":false}}]}';

test('a status of UDSpace is read as it was sent', () => {
    assert.deepEqual(readStatus(JSON.parse(LINE)), {
        text: '1 !',
        paused: false,
        menu: [
            { kind: 'text', text: 'UDSpace 1 · arranging' },
            { kind: 'separator' },
            {
                kind: 'submenu',
                title: '1   Files',
                checked: true,
                entries: [{
                    kind: 'item',
                    title: 'Files — Home',
                    action: { focus_window: { window: '7' } },
                    checked: false,
                }],
            },
            {
                kind: 'item',
                title: 'Pause',
                action: { set_enabled: { enabled: false } },
                checked: false,
            },
        ],
    });
});

test('a status that is not as the protocol says is not used', () => {
    assert.equal(readStatus(null), null);
    assert.equal(readStatus([]), null);
    assert.equal(readStatus({ text: 1, paused: false, menu: [] }), null);
    assert.equal(readStatus({ text: '1', menu: [] }), null);
    assert.equal(readStatus({ text: '1', paused: false, menu: {} }), null);
});

test('a line of the menu that is not as the protocol says is left out', () => {
    const status = readStatus({
        text: '1',
        paused: false,
        menu: [
            { text: { text: 2 } },
            { item: { title: 'No action', checked: false } },
            { something_new: {} },
            { separator: {}, text: { text: 'two keys' } },
            'line',
            { text: { text: 'kept' } },
        ],
    });
    assert.deepEqual(status?.menu, [{ kind: 'text', text: 'kept' }]);
});

test('a submenu in a submenu is a line of its own', () => {
    const status = readStatus({
        text: '1',
        paused: true,
        menu: [{
            submenu: {
                title: 'outer',
                action: { workspace: { name: '1' } },
                checked: false,
                entries: [{
                    submenu: {
                        title: 'inner',
                        action: { workspace: { name: '2' } },
                        checked: true,
                        entries: [],
                    },
                }],
            },
        }],
    });
    assert.deepEqual(status?.menu, [{
        kind: 'submenu',
        title: 'outer',
        checked: false,
        entries: [{ kind: 'item', title: 'inner', action: { workspace: { name: '2' } }, checked: true }],
    }]);
});

test('only web addresses and absolute paths are opened', () => {
    assert.ok(isWebAddress('https://vasylherman.github.io/UDSpace/'));
    assert.ok(isWebAddress('http://localhost/'));
    assert.ok(!isWebAddress('file:///etc/passwd'));
    assert.ok(!isWebAddress('javascript:alert(1)'));
    assert.ok(!isWebAddress(7));
    assert.ok(isAbsolutePath('/home/u/.config/udspace/udspace.toml'));
    assert.ok(!isAbsolutePath('udspace.toml'));
    assert.ok(!isAbsolutePath('/a\0b'));
    assert.ok(!isAbsolutePath(null));
});
