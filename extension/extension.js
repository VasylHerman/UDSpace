// The GNOME Shell extension of UDSpace. It reports what happens on the desktop to the UDSpace
// process and carries out what UDSpace decides. It decides nothing itself: no layout, no rules,
// no workspaces.
//
// Rules for every module of the extension:
// - It runs on the thread that draws the desktop: never a call that waits. Every connect, read
//   and write is asynchronous.
// - Everything `enable` changes, `disable` undoes: every signal is disconnected, every key
//   combination given back, every actor destroyed, every timer removed, every hidden window shown.

import * as Config from 'resource:///org/gnome/shell/misc/config.js';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import { Actions } from './actions.js';
import { Bindings } from './bindings.js';
import { Connection, socketPath } from './connection.js';
import { PointerFollow } from './follow.js';
import { Hidden } from './hidden.js';
import { Indicator } from './indicator.js';
import { encode } from './protocol.js';
import { Reporter } from './reporter.js';

/** The extension: an icon in the top bar, the connection to UDSpace and what it reports. */
export default class UDSpaceExtension extends Extension {
    /** @type {Indicator | null} */
    _indicator = null;
    /** @type {Connection | null} */
    _connection = null;
    /** @type {Reporter | null} */
    _reporter = null;
    /** @type {Actions | null} */
    _actions = null;
    /** @type {Bindings | null} */
    _bindings = null;
    /** @type {PointerFollow | null} */
    _follow = null;
    /** The last refusal the user was told about, so that a retry does not tell it again. */
    _toldRefusal = '';

    enable() {
        const indicator = new Indicator();
        this._indicator = indicator;
        Main.panel.addToStatusArea(this.uuid, indicator.button);

        const hidden = new Hidden();
        const reporter = new Reporter(line => this._connection?.send(line), hidden);
        this._reporter = reporter;
        const actions = new Actions(reporter, hidden);
        this._actions = actions;
        const bindings = new Bindings(keys => this._connection?.send(encode('key_pressed', { keys })));
        this._bindings = bindings;
        const follow = new PointerFollow(line => this._connection?.send(line));
        this._follow = follow;

        const connection = new Connection({
            path: socketPath(),
            shell: Config.PACKAGE_VERSION,
            extension: String(this.metadata['version-name'] ?? this.metadata.version ?? '0'),
            handlers: {
                onState: (state, detail) => {
                    indicator.showState(state, detail);
                    // Without UDSpace no window may stay hidden, no key combination taken and no
                    // pointer followed: it shows the windows, gives back the combinations and stops
                    // reading the pointer, and UDSpace asks for all of it again once it is
                    // connected.
                    if (state !== 'connected') {
                        actions.showAll();
                        bindings.releaseAll();
                        follow.stop();
                    }
                    if (state === 'refused' && detail !== this._toldRefusal) {
                        this._toldRefusal = detail;
                        Main.notify('UDSpace', detail);
                    } else if (state === 'connected') {
                        this._toldRefusal = '';
                    }
                },
                onMessage: (name, body) => {
                    if (name === 'send_snapshot')
                        reporter.sendSnapshot();
                    else if (name === 'bind_keys')
                        bindings.bind(body);
                    else if (name === 'follow_pointer')
                        follow.set(body);
                    else
                        actions.handle(name, body);
                },
            },
        });
        this._connection = connection;
        reporter.start();
        connection.start();
    }

    disable() {
        this._connection?.stop();
        this._connection = null;
        this._actions?.showAll();
        this._actions = null;
        this._bindings?.destroy();
        this._bindings = null;
        this._follow?.stop();
        this._follow = null;
        this._reporter?.stop();
        this._reporter = null;
        this._indicator?.destroy();
        this._indicator = null;
        this._toldRefusal = '';
    }
}
