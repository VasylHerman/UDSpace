// Tests of the pure pointer module. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { RELEASE_LIMIT_MS, Rest, isPointerGrab, releasePause, topmostAt } from '../pointer.js';

test('a move or a resize with the pointer is a grab and one from the keyboard is not', () => {
    // The values of Meta.GrabOp in GNOME 46 to 50.
    const MOVING = 1;
    const MOVING_UNCONSTRAINED = 1025;
    const RESIZING_E = 8193;
    const RESIZING_NW = 36865;
    const KEYBOARD_MOVING = 257;
    const KEYBOARD_RESIZING_E = 8449;
    const NONE = 0;
    for (const op of [MOVING, MOVING_UNCONSTRAINED, RESIZING_E, RESIZING_NW])
        assert.equal(isPointerGrab(op), true, String(op));
    for (const op of [KEYBOARD_MOVING, KEYBOARD_RESIZING_E, NONE])
        assert.equal(isPointerGrab(op), false, String(op));
});

test('a pointer that moved and then stays put came to rest once', () => {
    const rest = new Rest();
    assert.equal(rest.read(10, 10, false), false, 'the first read only says where it is');
    assert.equal(rest.read(10, 10, false), false, 'it did not move');
    assert.equal(rest.read(20, 10, false), false, 'moving');
    assert.equal(rest.read(30, 10, false), false, 'still moving');
    assert.equal(rest.read(30, 10, false), true, 'came to rest');
    assert.equal(rest.read(30, 10, false), false, 'reported once');
});

test('a pointer that comes to rest with a button held is not reported', () => {
    const rest = new Rest();
    rest.read(0, 0, false);
    rest.read(5, 5, true);
    assert.equal(rest.read(5, 5, true), false);
    assert.equal(rest.read(5, 5, false), false, 'letting go of the button is not a move');
    rest.read(6, 5, false);
    assert.equal(rest.read(6, 5, false), true);
});

test('the window at a point is the topmost one that holds it', () => {
    const windows = [
        { id: 'dialog', frame: { x: 100, y: 100, width: 50, height: 50 } },
        { id: 'tiled', frame: { x: 0, y: 0, width: 960, height: 1000 } },
    ];
    assert.equal(topmostAt(windows, 120, 120), 'dialog');
    assert.equal(topmostAt(windows, 10, 10), 'tiled');
    assert.equal(topmostAt(windows, 960, 10), null, 'the right edge is outside');
    assert.equal(topmostAt([], 10, 10), null);
});

test('a window let go waits for its frame to settle, but not past the limit', () => {
    const deadline = 5000 + RELEASE_LIMIT_MS;
    assert.equal(releasePause(5000, deadline, 100), 100, 'right after the button went up');
    assert.equal(releasePause(deadline - 30, deadline, 100), 30, 'near the limit');
    assert.equal(releasePause(deadline + 200, deadline, 100), 0, 'past it: at once');
});
