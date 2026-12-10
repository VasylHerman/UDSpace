// Tests of the pure protocol module. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
    FIRST_PAUSE_MS,
    LONGEST_PAUSE_MS,
    decode,
    encode,
    helloLine,
    pauseAfter,
    readHelloAnswer,
} from '../protocol.js';

test('the hello line is the agreed one, on one line', () => {
    assert.equal(
        helloLine('50.1', '1'),
        '{"hello":{"protocol":1,"shell":"50.1","extension":"1"}}\n');
});

test('a message is one object with one key and ends the line', () => {
    assert.equal(encode('focus', { window: 7 }), '{"focus":{"window":7}}\n');
    assert.equal(encode('snapshot', null), '{"snapshot":null}\n');
});

test('the pause doubles from the first pause up to the longest', () => {
    assert.equal(pauseAfter(0), FIRST_PAUSE_MS);
    assert.equal(pauseAfter(1), FIRST_PAUSE_MS * 2);
    assert.equal(pauseAfter(2), FIRST_PAUSE_MS * 4);
    assert.equal(pauseAfter(10), LONGEST_PAUSE_MS);
    assert.equal(pauseAfter(Number.MAX_SAFE_INTEGER), LONGEST_PAUSE_MS);
    assert.equal(pauseAfter(-3), FIRST_PAUSE_MS);
    for (let failures = 0; failures < 40; failures++)
        assert.ok(pauseAfter(failures + 1) >= pauseAfter(failures));
});

test('a line is read as a message only when it is one object with one key', () => {
    assert.deepEqual(decode('{"ping":{}}'), { name: 'ping', body: {} });
    assert.deepEqual(decode('{"ping":1}'), { name: 'ping', body: 1 });
    assert.equal(decode(''), null);
    assert.equal(decode('not json'), null);
    assert.equal(decode('[1]'), null);
    assert.equal(decode('null'), null);
    assert.equal(decode('"hello"'), null);
    assert.equal(decode('{}'), null);
    assert.equal(decode('{"a":1,"b":2}'), null);
});

test('the hello of UDSpace gives its version', () => {
    assert.deepEqual(
        readHelloAnswer('{"hello":{"protocol":1,"udspace":"1.0.1"}}'),
        { kind: 'hello', udspace: '1.0.1' });
    assert.deepEqual(
        readHelloAnswer('{"hello":{"protocol":1}}'),
        { kind: 'hello', udspace: 'unknown' });
});

test('a refusal keeps the reason for the user', () => {
    assert.deepEqual(
        readHelloAnswer('{"refuse":{"reason":"Update the extension."}}'),
        { kind: 'refuse', reason: 'Update the extension.' });
    assert.equal(readHelloAnswer('{"refuse":{}}').kind, 'refuse');
    assert.notEqual(
        /** @type {{ reason: string }} */ (readHelloAnswer('{"refuse":null}')).reason, '');
});

test('any other first line is not an answer', () => {
    assert.equal(readHelloAnswer('garbage').kind, 'invalid');
    assert.equal(readHelloAnswer('{"ping":{}}').kind, 'invalid');
    assert.equal(readHelloAnswer('{"hello":{"protocol":2,"udspace":"9"}}').kind, 'invalid');
    assert.equal(readHelloAnswer('{"hello":"1"}').kind, 'invalid');
});
