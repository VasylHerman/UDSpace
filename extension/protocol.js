// The protocol between the extension and the UDSpace process: lines of JSON over a Unix socket.
//
// This module is pure: no imports of the shell or of GObject, so it runs under Node.js for its
// tests as well as inside GNOME Shell.

/** The version of the protocol this extension speaks. */
export const PROTOCOL = 4;

/** The first pause before a new attempt to connect, in milliseconds. */
export const FIRST_PAUSE_MS = 500;

/** The longest pause between two attempts to connect, in milliseconds. */
export const LONGEST_PAUSE_MS = 30_000;

/** How long UDSpace has to answer the hello line before the connection is given up, in milliseconds. */
export const HELLO_TIMEOUT_MS = 5_000;

/**
 * A message read from UDSpace: the one key of the JSON object and its value.
 *
 * @typedef {{ name: string, body: unknown }} Message
 */

/**
 * The answer of UDSpace to the hello line.
 *
 * @typedef {{ kind: 'hello', udspace: string }
 *   | { kind: 'refuse', reason: string }
 *   | { kind: 'invalid', problem: string }} HelloAnswer
 */

/**
 * The pause before the attempt to connect that follows `failures` failed attempts in a row.
 * It doubles with every failure, from {@link FIRST_PAUSE_MS} up to {@link LONGEST_PAUSE_MS}.
 *
 * @param {number} failures - failed attempts since the last good connection, 0 or more
 * @returns {number} milliseconds
 */
export function pauseAfter(failures) {
    const steps = Math.max(0, Math.min(Math.floor(failures), 16));
    return Math.min(FIRST_PAUSE_MS * 2 ** steps, LONGEST_PAUSE_MS);
}

/**
 * The hello line the extension sends first, with its line end.
 *
 * @param {string} shell - the version of GNOME Shell, such as "50.1"
 * @param {string} extension - the version of this extension
 * @returns {string}
 */
export function helloLine(shell, extension) {
    return encode('hello', { protocol: PROTOCOL, shell, extension });
}

/**
 * One message as a line: a JSON object with one key that names it, and a line end.
 *
 * @param {string} name
 * @param {unknown} body
 * @returns {string}
 */
export function encode(name, body) {
    return `${JSON.stringify({ [name]: body })}\n`;
}

/**
 * Reads one line from UDSpace. Returns null for a line that is not one JSON object with exactly
 * one key.
 *
 * @param {string} line - without its line end
 * @returns {Message | null}
 */
export function decode(line) {
    /** @type {unknown} */
    let value;
    try {
        value = JSON.parse(line);
    } catch {
        return null;
    }
    if (typeof value !== 'object' || value === null || Array.isArray(value))
        return null;
    const keys = Object.keys(value);
    if (keys.length !== 1)
        return null;
    const name = keys[0];
    return { name, body: /** @type {Record<string, unknown>} */ (value)[name] };
}

/**
 * Reads the first line UDSpace sends, which answers the hello line.
 *
 * @param {string} line - without its line end
 * @returns {HelloAnswer}
 */
export function readHelloAnswer(line) {
    const message = decode(line);
    if (message === null)
        return { kind: 'invalid', problem: 'the first line from UDSpace is not a message' };
    const body = /** @type {Record<string, unknown> | null} */ (
        typeof message.body === 'object' ? message.body : null);
    if (message.name === 'refuse') {
        const reason = body?.reason;
        return {
            kind: 'refuse',
            reason: typeof reason === 'string' && reason !== ''
                ? reason
                : 'UDSpace refused the connection and gave no reason.',
        };
    }
    if (message.name !== 'hello')
        return { kind: 'invalid', problem: `UDSpace sent "${message.name}" before its hello` };
    if (body?.protocol !== PROTOCOL)
        return { kind: 'invalid', problem: `UDSpace answered with protocol ${String(body?.protocol)}, not ${PROTOCOL}` };
    const udspace = body?.udspace;
    return { kind: 'hello', udspace: typeof udspace === 'string' ? udspace : 'unknown' };
}
