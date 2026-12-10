// The connection to the UDSpace process over its Unix socket.
//
// Everything here runs on the thread that draws the desktop, so nothing waits: every connect,
// read, write and close is asynchronous, and a pause is a timer of the main loop.

import GLib from 'gi://GLib';
import Gio from 'gi://Gio';

import {
    HELLO_TIMEOUT_MS,
    decode,
    helloLine,
    pauseAfter,
    readHelloAnswer,
} from './protocol.js';

/**
 * Where the connection stands.
 *
 * - `waiting`: not connected; the next attempt starts after a pause.
 * - `connecting`: connected to the socket, the hello line sent, no answer yet.
 * - `connected`: UDSpace answered the hello line.
 * - `refused`: UDSpace refused the connection; `detail` is its reason, a sentence for the user.
 *
 * @typedef {'waiting' | 'connecting' | 'connected' | 'refused'} State
 */

/**
 * What the owner of a connection is told.
 *
 * @typedef {object} Handlers
 * @property {(state: State, detail: string) => void} onState - the state changed
 * @property {(name: string, body: unknown) => void} onMessage - a message after the hello
 */

/** One attempt: a socket connection and what belongs to it. */
class Attempt {
    /** @type {Gio.Cancellable} */
    cancellable = new Gio.Cancellable();
    /** @type {Gio.SocketConnection | null} */
    socket = null;
    /** @type {Gio.DataInputStream | null} */
    input = null;
    /** @type {GLib.Bytes[]} */
    queue = [];
    writing = false;
    helloAnswered = false;
    /** @type {number} */
    helloTimer = 0;
}

/** The path of the socket UDSpace listens on: `$XDG_RUNTIME_DIR/udspace/shell.sock`. */
export function socketPath() {
    return GLib.build_filenamev([GLib.get_user_runtime_dir(), 'udspace', 'shell.sock']);
}

/**
 * Connects to UDSpace, sends the hello line, reads messages, and connects again with a growing
 * pause whenever the connection fails or ends. {@link Connection.stop} ends it all and leaves
 * no timer, no pending call and no open socket behind.
 */
export class Connection {
    /** @type {string} */
    #path;
    /** @type {string} */
    #hello;
    /** @type {Handlers} */
    #handlers;
    /** @type {Attempt | null} */
    #attempt = null;
    /** @type {number} */
    #retryTimer = 0;
    #failures = 0;
    #stopped = true;
    /** @type {State} */
    #state = 'waiting';
    /** @type {string} */
    #refusal = '';
    #encoder = new TextEncoder();

    /**
     * @param {object} options
     * @param {string} options.path - the socket to connect to
     * @param {string} options.shell - the version of GNOME Shell, for the hello line
     * @param {string} options.extension - the version of this extension, for the hello line
     * @param {Handlers} options.handlers
     */
    constructor({ path, shell, extension, handlers }) {
        this.#path = path;
        this.#hello = helloLine(shell, extension);
        this.#handlers = handlers;
    }

    /** The current state. */
    get state() {
        return this.#state;
    }

    /** Starts connecting. */
    start() {
        if (!this.#stopped)
            return;
        this.#stopped = false;
        this.#failures = 0;
        this.#connect();
    }

    /** Ends the connection and every pending call and timer. Nothing is reported afterwards. */
    stop() {
        if (this.#stopped)
            return;
        this.#stopped = true;
        if (this.#retryTimer !== 0) {
            GLib.source_remove(this.#retryTimer);
            this.#retryTimer = 0;
        }
        this.#close();
    }

    /**
     * Sends one message once the connection is established. A message sent while there is no
     * connection is dropped: on every connection UDSpace starts from what the extension reports.
     *
     * @param {string} line - a whole line, with its line end
     */
    send(line) {
        const attempt = this.#attempt;
        if (attempt === null || !attempt.helloAnswered)
            return;
        this.#write(attempt, line);
    }

    #connect() {
        const attempt = new Attempt();
        this.#attempt = attempt;
        const client = new Gio.SocketClient();
        const address = Gio.UnixSocketAddress.new(this.#path);
        client.connect_async(address, attempt.cancellable, (_client, result) => {
            if (attempt !== this.#attempt)
                return;
            try {
                attempt.socket = client.connect_finish(result);
            } catch (error) {
                this.#fail(attempt, '', error);
                return;
            }
            attempt.input = new Gio.DataInputStream({
                base_stream: attempt.socket.get_input_stream(),
                close_base_stream: false,
            });
            this.#setState('connecting', '');
            attempt.helloTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, HELLO_TIMEOUT_MS, () => {
                attempt.helloTimer = 0;
                this.#fail(attempt, 'UDSpace did not answer the hello line', null);
                return GLib.SOURCE_REMOVE;
            });
            this.#write(attempt, this.#hello);
            this.#read(attempt);
        });
    }

    /** @param {Attempt} attempt */
    #read(attempt) {
        const input = attempt.input;
        if (input === null)
            return;
        input.read_line_async(GLib.PRIORITY_DEFAULT, attempt.cancellable, (_input, result) => {
            if (attempt !== this.#attempt)
                return;
            /** @type {string | null} */
            let line;
            try {
                [line] = input.read_line_finish_utf8(result);
            } catch (error) {
                this.#fail(attempt, '', error);
                return;
            }
            if (line === null) {
                this.#fail(attempt, 'UDSpace closed the connection', null);
                return;
            }
            if (!this.#take(attempt, line))
                return;
            this.#read(attempt);
        });
    }

    /**
     * Handles one line. Returns false when the connection was given up because of it.
     *
     * @param {Attempt} attempt
     * @param {string} line
     * @returns {boolean}
     */
    #take(attempt, line) {
        if (!attempt.helloAnswered) {
            const answer = readHelloAnswer(line);
            if (answer.kind === 'refuse') {
                this.#refuse(attempt, answer.reason);
                return false;
            }
            if (answer.kind === 'invalid') {
                this.#fail(attempt, answer.problem, null);
                return false;
            }
            attempt.helloAnswered = true;
            if (attempt.helloTimer !== 0) {
                GLib.source_remove(attempt.helloTimer);
                attempt.helloTimer = 0;
            }
            this.#failures = 0;
            this.#refusal = '';
            this.#setState('connected', answer.udspace);
            return true;
        }
        const message = decode(line);
        if (message === null) {
            this.#fail(attempt, 'UDSpace sent a line that is not a message', null);
            return false;
        }
        this.#handlers.onMessage(message.name, message.body);
        return attempt === this.#attempt;
    }

    /**
     * @param {Attempt} attempt
     * @param {string} line
     */
    #write(attempt, line) {
        attempt.queue.push(new GLib.Bytes(this.#encoder.encode(line)));
        this.#flush(attempt);
    }

    /** @param {Attempt} attempt */
    #flush(attempt) {
        const socket = attempt.socket;
        if (attempt.writing || socket === null || attempt.queue.length === 0)
            return;
        const bytes = attempt.queue[0];
        const output = socket.get_output_stream();
        attempt.writing = true;
        output.write_bytes_async(bytes, GLib.PRIORITY_DEFAULT, attempt.cancellable, (_output, result) => {
            if (attempt !== this.#attempt)
                return;
            attempt.writing = false;
            /** @type {number} */
            let written;
            try {
                written = output.write_bytes_finish(result);
            } catch (error) {
                this.#fail(attempt, '', error);
                return;
            }
            const size = bytes.get_size();
            if (written < size)
                attempt.queue[0] = GLib.Bytes.new_from_bytes(bytes, written, size - written);
            else
                attempt.queue.shift();
            this.#flush(attempt);
        });
    }

    /**
     * Gives up the current attempt and schedules the next one.
     *
     * @param {Attempt} attempt
     * @param {string} problem - why, for the log; empty when `error` says it
     * @param {unknown} error
     */
    #fail(attempt, problem, error) {
        if (attempt !== this.#attempt || this.#stopped)
            return;
        const wasConnected = attempt.helloAnswered;
        this.#close();
        if (wasConnected)
            this.#failures = 0;
        const why = problem !== '' ? problem : errorText(error);
        // A socket that is not there yet is the usual state while UDSpace is not running: no log.
        if (!isExpectedWhileAway(error))
            console.log(`UDSpace: ${why}`);
        this.#retry(this.#refusal !== '' ? 'refused' : 'waiting', this.#refusal);
    }

    /**
     * UDSpace refused this extension. Tries again only after the longest pause, as UDSpace may be
     * updated in the meantime.
     *
     * @param {Attempt} attempt
     * @param {string} reason
     */
    #refuse(attempt, reason) {
        if (attempt !== this.#attempt || this.#stopped)
            return;
        this.#close();
        this.#refusal = reason;
        this.#failures = Number.MAX_SAFE_INTEGER;
        console.log(`UDSpace refused the connection: ${reason}`);
        this.#retry('refused', reason);
    }

    /**
     * @param {State} state
     * @param {string} detail
     */
    #retry(state, detail) {
        const pause = pauseAfter(this.#failures);
        if (this.#failures < Number.MAX_SAFE_INTEGER)
            this.#failures += 1;
        this.#setState(state, detail);
        this.#retryTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, pause, () => {
            this.#retryTimer = 0;
            this.#connect();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Ends the current attempt: cancels its calls and closes its socket without waiting. */
    #close() {
        const attempt = this.#attempt;
        this.#attempt = null;
        if (attempt === null)
            return;
        if (attempt.helloTimer !== 0) {
            GLib.source_remove(attempt.helloTimer);
            attempt.helloTimer = 0;
        }
        attempt.cancellable.cancel();
        attempt.queue = [];
        attempt.socket?.close_async(GLib.PRIORITY_DEFAULT, null, (socket, result) => {
            try {
                socket?.close_finish(result);
            } catch {
                // The socket is gone either way.
            }
        });
    }

    /**
     * @param {State} state
     * @param {string} detail
     */
    #setState(state, detail) {
        this.#state = state;
        if (!this.#stopped)
            this.#handlers.onState(state, detail);
    }
}

/**
 * @param {unknown} error
 * @returns {string}
 */
function errorText(error) {
    return error instanceof Error || error instanceof GLib.Error ? error.message : String(error);
}

/**
 * True for the errors of a connect while UDSpace is not running.
 *
 * @param {unknown} error
 * @returns {boolean}
 */
function isExpectedWhileAway(error) {
    return error instanceof GLib.Error &&
        (error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND) ||
         error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CONNECTION_REFUSED));
}
