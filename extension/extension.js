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

import { Connection, socketPath } from './connection.js';
import { Indicator } from './indicator.js';

/** The extension: an icon in the top bar and the connection to UDSpace. */
export default class UDSpaceExtension extends Extension {
    /** @type {Indicator | null} */
    _indicator = null;
    /** @type {Connection | null} */
    _connection = null;
    /** The last refusal the user was told about, so that a retry does not tell it again. */
    _toldRefusal = '';

    enable() {
        const indicator = new Indicator();
        this._indicator = indicator;
        Main.panel.addToStatusArea(this.uuid, indicator.button);

        this._connection = new Connection({
            path: socketPath(),
            shell: Config.PACKAGE_VERSION,
            extension: String(this.metadata['version-name'] ?? this.metadata.version ?? '0'),
            handlers: {
                onState: (state, detail) => {
                    indicator.showState(state, detail);
                    if (state === 'refused' && detail !== this._toldRefusal) {
                        this._toldRefusal = detail;
                        Main.notify('UDSpace', detail);
                    } else if (state === 'connected') {
                        this._toldRefusal = '';
                    }
                },
                onMessage: () => {
                    // Messages after the hello are handled by the issues that add them.
                },
            },
        });
        this._connection.start();
    }

    disable() {
        this._connection?.stop();
        this._connection = null;
        this._indicator?.destroy();
        this._indicator = null;
        this._toldRefusal = '';
    }
}
