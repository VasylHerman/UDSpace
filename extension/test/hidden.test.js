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

test('a hidden window the user shows through the shell is not hidden by the extension any more', () => {
    const hidden = new Hidden();
    hidden.hide('7', false);
    hidden.minimizedChanged('7', true);
    assert.equal(hidden.has('7'), true, 'its own minimizing changes nothing');
    hidden.minimizedChanged('7', false);
    assert.equal(hidden.has('7'), false);
    // The user minimizes it later: that is the user's.
    assert.equal(hidden.minimizedForUser('7', true), true);
    assert.equal(hidden.show('7'), false);
});

test('when the connection ends every hidden window is shown, once', () => {
    const hidden = new Hidden();
    hidden.hide('7', false);
    hidden.hide('8', false);
    hidden.hide('9', false);
    hidden.closed('9');
    assert.deepEqual(hidden.takeAll().sort(), ['7', '8']);
    assert.deepEqual(hidden.takeAll(), []);
    assert.equal(hidden.has('7'), false);
});
