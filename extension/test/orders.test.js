// Tests of the pure orders module. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
    askedFocus,
    contains,
    focusAfterBatch,
    placementCalls,
    readFrame,
    readOrder,
    readOrders,
    sequence,
    unfocusBeforeHides,
} from '../orders.js';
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

/**
 * Reads the orders of a line as UDSpace writes it.
 *
 * @param {string} line
 */
function batch(line) {
    const message = decode(line);
    assert.ok(message !== null && message.name === 'orders', line);
    const read = readOrders(message.body);
    assert.ok(read !== null, line);
    return read;
}

test('the orders of one step are read together, and the ones not as the protocol says are named', () => {
    const read = batch('{"orders":{"orders":[{"hide":{"window":"1"}},{"show":{"window":"2"}},' +
        '{"show":{}},{"a":{},"b":{}},{"bind_keys":{"keys":[]}}]}}');
    assert.deepEqual(read.orders, [{ kind: 'hide', window: '1' }, { kind: 'show', window: '2' }]);
    assert.deepEqual(read.invalid, ['show', 'an order without a name', 'bind_keys']);
    assert.equal(readOrders({ orders: 'no' }), null);
    assert.equal(readOrders(null), null);
});

test('a batch places and shows windows, then focuses, then hides', () => {
    const frame = { x: 0, y: 0, width: 9, height: 9 };
    /** @type {import('../orders.js').Order[]} */
    const orders = [
        { kind: 'hide', window: '1' },
        { kind: 'focus', window: '2' },
        { kind: 'show', window: '2' },
        { kind: 'hide', window: '3' },
        { kind: 'set_frame', window: '2', frame },
        { kind: 'move_pointer', x: 1, y: 1, unlessWithin: null },
    ];
    assert.deepEqual(sequence(orders).map(order => `${order.kind}`), [
        'set_frame', 'show', 'move_pointer', 'focus', 'hide', 'hide',
    ]);
    assert.deepEqual(sequence(orders).filter(order => order.kind === 'hide'),
        [{ kind: 'hide', window: '1' }, { kind: 'hide', window: '3' }], 'hides keep their order');
    assert.equal(askedFocus(orders), '2');
    assert.equal(askedFocus([{ kind: 'hide', window: '1' }]), null);
});

test('focus is taken away before the window with it is hidden, when UDSpace asked for none', () => {
    /** @type {import('../orders.js').Order[]} */
    const orders = [{ kind: 'hide', window: '1' }];
    assert.equal(unfocusBeforeHides({ asked: null, focused: '1', orders }), true);
    assert.equal(unfocusBeforeHides({ asked: '2', focused: '1', orders }), false, 'focus moved already');
    assert.equal(unfocusBeforeHides({ asked: null, focused: '5', orders }), false, 'it stays');
    assert.equal(unfocusBeforeHides({ asked: null, focused: null, orders }), false);
});

test('after a batch only focus that UDSpace did not cause is reported', () => {
    assert.equal(focusAfterBatch({ asked: '2', now: '2', hidFocused: false }), 'quiet');
    assert.equal(focusAfterBatch({ asked: null, now: null, hidFocused: true }), 'quiet');
    // The shell gave focus to a window of the other monitor because the batch hid the focused
    // window: it is taken away again and never reported.
    assert.equal(focusAfterBatch({ asked: null, now: '9', hidFocused: true }), 'unfocus');
    assert.equal(focusAfterBatch({ asked: '2', now: '9', hidFocused: true }), 'quiet');
    // Nothing of the batch moved it.
    assert.equal(focusAfterBatch({ asked: null, now: '9', hidFocused: false }), 'report');
});
