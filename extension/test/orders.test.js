// Tests of the pure orders module. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { contains, placementCalls, readFrame, readOrder } from '../orders.js';
import { decode } from '../protocol.js';

/**
 * Reads a line as UDSpace writes it.
 *
 * @param {string} line
 */
function order(line) {
    const message = decode(line);
    assert.ok(message !== null, line);
    return readOrder(message.name, message.body);
}

test('the orders UDSpace writes are read', () => {
    assert.deepEqual(
        order('{"set_frame":{"window":"101","frame":{"x":0,"y":32,"width":960,"height":1048}}}'),
        { kind: 'set_frame', window: '101', frame: { x: 0, y: 32, width: 960, height: 1048 } });
    assert.deepEqual(order('{"focus":{"window":"7"}}'), { kind: 'focus', window: '7' });
    assert.deepEqual(order('{"close":{"window":"7"}}'), { kind: 'close', window: '7' });
    assert.deepEqual(order('{"hide":{"window":"7"}}'), { kind: 'hide', window: '7' });
    assert.deepEqual(order('{"show":{"window":"7"}}'), { kind: 'show', window: '7' });
    assert.deepEqual(
        order('{"move_pointer":{"x":-5,"y":10}}'),
        { kind: 'move_pointer', x: -5, y: 10, unlessWithin: null });
    assert.deepEqual(
        order('{"move_pointer":{"x":1,"y":2,"unless_within":{"x":0,"y":0,"width":9,"height":9}}}'),
        { kind: 'move_pointer', x: 1, y: 2, unlessWithin: { x: 0, y: 0, width: 9, height: 9 } });
});

test('a frame on another monitor may start left of or above the origin', () => {
    assert.deepEqual(
        readFrame({ x: -1280, y: -24, width: 1280, height: 1000 }),
        { x: -1280, y: -24, width: 1280, height: 1000 });
});

test('an order that is not as the protocol says is not read', () => {
    assert.equal(readOrder('set_frame', { window: '1' }), null);
    assert.equal(readOrder('set_frame', { window: 1, frame: { x: 0, y: 0, width: 1, height: 1 } }), null);
    assert.equal(readOrder('set_frame', { window: 'a', frame: { x: 0, y: 0, width: 1, height: 1 } }), null);
    assert.equal(readOrder('set_frame', { window: '1', frame: { x: 0, y: 0, width: 0, height: 1 } }), null);
    assert.equal(readOrder('set_frame', { window: '1', frame: { x: 0.5, y: 0, width: 1, height: 1 } }), null);
    assert.equal(readOrder('set_frame', { window: '1', frame: { x: '0', y: 0, width: 1, height: 1 } }), null);
    assert.equal(readOrder('focus', {}), null);
    assert.equal(readOrder('focus', null), null);
    assert.equal(readOrder('focus', ['7']), null);
    assert.equal(readOrder('close', { window: '' }), null);
    assert.equal(readOrder('move_pointer', { x: 1 }), null);
    assert.equal(readOrder('move_pointer', { x: 1, y: 2, unless_within: { x: 0 } }), null);
});

test('a message that is not one of these orders is not read', () => {
    assert.equal(readOrder('bind_keys', { keys: [] }), null);
    assert.equal(readOrder('send_snapshot', {}), null);
});

test('a point on the right or bottom edge belongs to the frame next to it', () => {
    const left = { x: 0, y: 0, width: 960, height: 1080 };
    assert.ok(contains(left, 0, 0));
    assert.ok(contains(left, 959, 1079));
    assert.ok(!contains(left, 960, 10));
    assert.ok(!contains(left, 10, 1080));
    assert.ok(!contains(left, -1, 10));
});

test('a maximized window leaves that state before it is placed', () => {
    assert.deepEqual(placementCalls({ maximized: true }), ['unmaximize', 'move_resize', 'move']);
});

test('every window is asked for its position again in a call of its own', () => {
    assert.deepEqual(placementCalls({ maximized: false }), ['move_resize', 'move']);
});
