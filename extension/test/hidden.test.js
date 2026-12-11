// Tests of the pure module of hidden windows. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Hidden } from '../hidden.js';

test('a window the extension hid is shown again, and is not minimized for the user', () => {
    const hidden = new Hidden();
    assert.equal(hidden.hide('7', false), true);
    assert.equal(hidden.hide('7', true), false, 'hidden already');
    assert.equal(hidden.minimizedForUser('7', true), false);
    assert.equal(hidden.show('7'), true);
    assert.equal(hidden.show('7'), false, 'shown already');
    assert.equal(hidden.minimizedForUser('7', true), true);
});

test('a window the user minimized stays minimized and is reported so', () => {
    const hidden = new Hidden();
    assert.equal(hidden.hide('7', true), false);
    assert.equal(hidden.minimizedForUser('7', true), true);
    assert.equal(hidden.show('7'), false, 'the extension does not show it');
});

test('a hidden window the user picks gets focus and is not hidden by the extension any more', () => {
    const hidden = new Hidden();
    hidden.hide('7', false);
    assert.equal(hidden.minimizedChanged('7', true), false, 'its own minimizing changes nothing');
    assert.equal(hidden.minimizedChanged('7', false), true, 'shown by someone else: wait');
    assert.equal(hidden.minimizedChanged('7', false), false, 'waited for already');
    assert.equal(hidden.focused('7'), true, 'the user picked it');
    assert.equal(hidden.has('7'), false);
    assert.equal(hidden.waitOver('7'), false, 'nothing to hide again');
    // The user minimizes it later: that is the user's.
    assert.equal(hidden.minimizedForUser('7', true), true);
    assert.equal(hidden.show('7'), false);
});

test('a hidden window picked before it is shown is the user\'s too', () => {
    const hidden = new Hidden();
    hidden.hide('7', false);
    assert.equal(hidden.focused('7'), true);
    assert.equal(hidden.minimizedChanged('7', false), false, 'nothing to wait for');
});

test('a hidden window its application shows without focus is hidden again and stays hidden', () => {
    const hidden = new Hidden();
    hidden.hide('7', false);
    assert.equal(hidden.minimizedChanged('7', false), true);
    assert.equal(hidden.minimizedForUser('7', false), false);
    assert.equal(hidden.waitOver('7'), true, 'no focus came: hide it again');
    assert.equal(hidden.minimizedChanged('7', true), false);
    assert.equal(hidden.has('7'), true);
    assert.equal(hidden.minimizedForUser('7', true), false, 'still hidden by the extension');
    assert.equal(hidden.show('7'), true, 'UDSpace shows it with its workspace');
});

test('a window that is waited for is hidden again when UDSpace asks', () => {
    const hidden = new Hidden();
    hidden.hide('7', false);
    hidden.minimizedChanged('7', false);
    assert.equal(hidden.hide('7', false), true);
    assert.equal(hidden.waitOver('7'), false);
    assert.equal(hidden.has('7'), true);
});

test('a window that is not hidden is never waited for', () => {
    const hidden = new Hidden();
    assert.equal(hidden.minimizedChanged('7', false), false);
    assert.equal(hidden.focused('7'), false);
});

test('when the connection ends every hidden window is shown, once', () => {
    const hidden = new Hidden();
    hidden.hide('7', false);
    hidden.hide('8', false);
    hidden.hide('9', false);
    hidden.minimizedChanged('8', false);
    hidden.closed('9');
    assert.deepEqual(hidden.takeAll().sort(), ['7', '8']);
    assert.deepEqual(hidden.takeAll(), []);
    assert.equal(hidden.waitOver('8'), false);
    assert.equal(hidden.has('7'), false);
});
