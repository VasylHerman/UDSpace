// The GNOME Shell extension of UDSpace. It reports what happens on the desktop to the UDSpace
// process and carries out what UDSpace decides. It decides nothing itself: no layout, no rules,
// no workspaces.
//
// Rules for every module of the extension:
// - It runs on the thread that draws the desktop: never a call that waits. Every connect, read
//   and write is asynchronous.
// - Everything `enable` changes, `disable` undoes: every signal is disconnected, every key
//   combination given back, every actor destroyed, every timer removed, every hidden window shown.
//
// The extension stays enabled while the screen is locked (`unlock-dialog` in the session modes of
// its metadata), so that locking and unlocking leaves every window where it is and hidden windows
// do not show behind the lock screen and hide again after it. While locked it shows no icon in the
// top bar, and its key bindings and the pointer are not read: they work in the normal mode of the
// shell only.

import Gio from 'gi://Gio';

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
import { isAbsolutePath, isWebAddress, readStatus } from './status.js';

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
    /** The handler of changes of the session mode, or 0. */
    _sessionModeChanged = 0;

    enable() {
        const indicator = new Indicator({
            opened: () => this._connection?.send(encode('menu_opened', {})),
            chosen: action => this._connection?.send(encode('menu_chosen', { action })),
        });
        this._indicator = indicator;
        Main.panel.addToStatusArea(this.uuid, indicator.button);
        // The top-bar icon and its menu are not for the lock screen.
        const showIcon = () => {
            const locked = Main.sessionMode.isLocked;
            if (locked)
                indicator.button.menu?.close?.();
            indicator.button.visible = !locked;
        };
        this._sessionModeChanged = Main.sessionMode.connect('updated', showIcon);
        showIcon();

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
                    else if (name === 'status')
                        showStatus(indicator, body);
                    else if (name === 'open_file' || name === 'open_url')
                        open(name, body);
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
        if (this._sessionModeChanged !== 0) {
            Main.sessionMode.disconnect(this._sessionModeChanged);
            this._sessionModeChanged = 0;
        }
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

/**
 * Shows the status UDSpace sent in the top bar.
 *
 * @param {Indicator} indicator
 * @param {unknown} body
 */
function showStatus(indicator, body) {
    const status = readStatus(body);
    if (status === null)
        console.log('UDSpace: the status is not as the protocol says; it is left out');
    else
        indicator.showStatus(status);
}

/**
 * Opens a file or a web address the user chose in the menu, in the application the desktop opens
 * it with. Nothing waits for the application to start.
 *
 * @param {'open_file' | 'open_url'} name
 * @param {unknown} body
 */
function open(name, body) {
    const fields = /** @type {Record<string, unknown>} */ (typeof body === 'object' && body !== null ? body : {});
    /** @type {string | null} */
    let uri = null;
    if (name === 'open_file' && isAbsolutePath(fields.path))
        uri = Gio.File.new_for_path(fields.path).get_uri();
    else if (name === 'open_url' && isWebAddress(fields.url))
        uri = fields.url;
    if (uri === null) {
        console.log(`UDSpace: the message "${name}" is not as the protocol says; it is left out`);
        return;
    }
    const opening = uri;
    const context = global.create_app_launch_context(0, -1);
    Gio.AppInfo.launch_default_for_uri_async(opening, context, null, (_source, result) => {
        try {
            Gio.AppInfo.launch_default_for_uri_finish(result);
        } catch (error) {
            const why = error instanceof Error ? error.message : String(error);
            console.log(`UDSpace: cannot open ${opening}: ${why}`);
            Main.notify('UDSpace', `Cannot open ${opening}: ${why}`);
        }
    });
}
