// Tests of the pure reports module. Run by `mise run ext:test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Reports, appIdOf, enumName, monitorNames, sameFrame, windowState } from '../reports.js';

/** @typedef {import('../reports.js').Window} Window */

/**
 * @param {Partial<Window>} fields
 * @returns {Window}
 */
function window(fields = {}) {
    return {
        id: '7',
        app_id: 'org.gnome.Nautilus',
        app_name: 'Files',
        title: 'Home',
        kind: 'normal',
        frame: { x: 0, y: 32, width: 800, height: 600 },
        state: 'normal',
        ...fields,
    };
}

/** @param {string[]} lines */
function names(lines) {
    return lines.map(line => Object.keys(JSON.parse(line))[0]);
}

test('a window type is named in lower case with underscores', () => {
    const types = { NORMAL: 0, DIALOG: 3, MODAL_DIALOG: 4, POPUP_MENU: 9, $gtype: 9 };
    assert.equal(enumName(types, 4), 'modal_dialog');
    assert.equal(enumName(types, 9), 'popup_menu');
    assert.equal(enumName(types, 42), 'unknown');
});

test('a minimized window is minimized whatever else is true of it', () => {
    assert.equal(windowState({ minimized: true, fullscreen: true, maximized: true }), 'minimized');
    assert.equal(windowState({ minimized: false, fullscreen: true, maximized: true }), 'fullscreen');
    assert.equal(windowState({ minimized: false, fullscreen: false, maximized: true }), 'maximized');
    assert.equal(windowState({ minimized: false, fullscreen: false, maximized: false }), 'normal');
});

test('the application identifier leaves out .desktop', () => {
    assert.equal(appIdOf('org.gnome.Nautilus.desktop'), 'org.gnome.Nautilus');
    assert.equal(appIdOf('firefox_firefox.desktop'), 'firefox_firefox');
    assert.equal(appIdOf('xterm'), 'xterm');
});

test('frames are the same only when all four numbers are', () => {
    const frame = { x: 1, y: 2, width: 3, height: 4 };
    assert.ok(sameFrame(frame, { ...frame }));
    assert.ok(!sameFrame(frame, { ...frame, height: 5 }));
});

test('a window opened is reported once, and only its changes after that', () => {
    const reports = new Reports();
    assert.deepEqual(JSON.parse(reports.opened(window())[0]), { window_opened: { window: window() } });
    assert.deepEqual(reports.opened(window()), []);
    assert.deepEqual(names(reports.opened(window({ title: 'Documents' }))), ['window_changed']);
});

test('a frame is reported when it differs from the one reported last', () => {
    const reports = new Reports();
    reports.opened(window());
    const frame = { x: 0, y: 32, width: 637, height: 1039 };
    assert.deepEqual(reports.frame('7', frame), ['{"window_frame":{"window":"7","frame":{"x":0,"y":32,"width":637,"height":1039}}}\n']);
    assert.deepEqual(reports.frame('7', { ...frame }), []);
    assert.deepEqual(reports.frame('8', frame), [], 'a window not reported has no frame to report');
});

test('a window that refuses the frame asked for is reported with the frame it has', () => {
    const reports = new Reports();
    reports.opened(window());
    const asked = { x: 0, y: 32, width: 400, height: 1048 };
    reports.asked('7', asked);
    // It did not change at all: the frame it still has is not the one UDSpace takes it to have.
    assert.deepEqual(
        JSON.parse(reports.frame('7', window().frame)[0]),
        { window_frame: { window: '7', frame: window().frame } });
});

test('a window that took the frame asked for is not reported again', () => {
    const reports = new Reports();
    reports.opened(window());
    const asked = { x: 0, y: 32, width: 400, height: 1048 };
    reports.asked('7', asked);
    assert.deepEqual(reports.frame('7', { ...asked }), []);
    // A terminal sizes in steps of a character.
    assert.deepEqual(names(reports.frame('7', { ...asked, width: 397, height: 1039 })), ['window_frame']);
});

test('a frame asked for a window that was not reported is not remembered', () => {
    const reports = new Reports();
    reports.asked('9', { x: 0, y: 0, width: 10, height: 10 });
    assert.equal(reports.has('9'), false);
    assert.deepEqual(reports.frame('9', { x: 0, y: 0, width: 20, height: 20 }), []);
});

test('a change of the title reports the whole window with the frame and state reported last', () => {
    const reports = new Reports();
    reports.opened(window());
    const [line] = reports.changed(window({ title: 'Documents', frame: { x: 9, y: 9, width: 9, height: 9 }, state: 'minimized' }));
    assert.deepEqual(JSON.parse(line).window_changed.window, window({ title: 'Documents' }));
    assert.deepEqual(reports.changed(window({ title: 'Documents' })), []);
});

test('a window of an X11 application that sets its class late is reported changed', () => {
    const reports = new Reports();
    const xterm = window({ app_id: undefined, app_name: '', wm_class: undefined });
    delete xterm.app_id;
    delete xterm.wm_class;
    reports.opened(xterm);
    const [line] = reports.changed({ ...xterm, wm_class: 'XTerm' });
    assert.equal(JSON.parse(line).window_changed.window.wm_class, 'XTerm');
});

test('a state is reported when it changes', () => {
    const reports = new Reports();
    reports.opened(window());
    assert.deepEqual(reports.state('7', 'normal'), []);
    assert.deepEqual(reports.state('7', 'maximized'), ['{"window_state":{"window":"7","state":"maximized"}}\n']);
    assert.deepEqual(reports.state('7', 'maximized'), []);
});

test('a window that got focus before it was reported is reported focused after it opened', () => {
    const reports = new Reports();
    assert.deepEqual(reports.focused('7'), []);
    assert.deepEqual(names(reports.opened(window())), ['window_opened', 'window_focused']);
    assert.deepEqual(reports.focused('7'), [], 'focus that did not move is not reported again');
});

test('focus that moves to another window and back is reported each time', () => {
    const reports = new Reports();
    reports.opened(window());
    reports.opened(window({ id: '8' }));
    assert.deepEqual(names(reports.focused('8')), ['window_focused']);
    assert.deepEqual(names(reports.focused('7')), ['window_focused']);
    assert.deepEqual(reports.focused(null), []);
});

test('a hidden window the user picks is reported focused even when it was focused last', () => {
    const reports = new Reports();
    reports.opened(window());
    assert.deepEqual(names(reports.focused('7')), ['window_focused']);
    assert.deepEqual(reports.focused('7'), []);
    assert.deepEqual(names(reports.focused('7', true)), ['window_focused']);
});

test('focus UDSpace asked for is taken as reported, and nothing is sent for it', () => {
    const reports = new Reports();
    reports.opened(window());
    reports.opened(window({ id: '8' }));
    reports.focused('7');
    reports.assumeFocus('8');
    assert.deepEqual(reports.focused('8'), [], 'UDSpace knows it');
    reports.assumeFocus(null);
    assert.deepEqual(names(reports.focused('8')), ['window_focused']);
});

test('a window that gets focus again after no window had it is reported again', () => {
    const reports = new Reports();
    reports.opened(window());
    assert.deepEqual(names(reports.focused('7')), ['window_focused']);
    // Its workspace was hidden, and the user picked it in the window switcher.
    assert.deepEqual(reports.focused(null), []);
    assert.deepEqual(names(reports.focused('7')), ['window_focused']);
});

test('a window that closes is reported once, and never when it was not reported', () => {
    const reports = new Reports();
    assert.deepEqual(reports.closed('7'), []);
    reports.opened(window());
    assert.deepEqual(reports.closed('7'), ['{"window_closed":{"window":"7"}}\n']);
    assert.deepEqual(reports.closed('7'), []);
    assert.deepEqual(reports.frame('7', { x: 1, y: 1, width: 1, height: 1 }), []);
});

test('monitors are reported when any of them changed', () => {
    const reports = new Reports();
    const monitor = {
        id: 'DP-1',
        name: 'Monitor',
        frame: { x: 0, y: 0, width: 1920, height: 1080 },
        usable: { x: 0, y: 32, width: 1920, height: 1048 },
        scale: 1,
        primary: true,
        built_in: false,
    };
    assert.deepEqual(names(reports.monitors([monitor])), ['monitors_changed']);
    assert.deepEqual(reports.monitors([{ ...monitor }]), []);
    assert.deepEqual(names(reports.monitors([{ ...monitor, scale: 2 }])), ['monitors_changed']);
});

test('the snapshot starts again from what it lists', () => {
    const reports = new Reports();
    reports.opened(window({ id: '1' }));
    const [line] = reports.snapshot([], [window()], '7');
    assert.deepEqual(JSON.parse(line), { snapshot: { monitors: [], windows: [window()], focused: '7' } });
    assert.ok(!reports.has('1'));
    assert.deepEqual(reports.closed('1'), []);
    assert.deepEqual(reports.opened(window()), [], 'the snapshot reported it');
    assert.deepEqual(reports.monitors([]), []);
});

test('a focused window the snapshot does not list is not named in it', () => {
    const reports = new Reports();
    const [line] = reports.snapshot([], [window()], '99');
    assert.equal(JSON.parse(line).snapshot.focused, null);
    assert.deepEqual(names(reports.opened(window({ id: '99' }))), ['window_opened', 'window_focused']);
});

test('the names of the monitors are read from the display configuration', () => {
    const spec = (/** @type {string} */ connector) => [connector, 'Vendor', 'Product', 'serial'];
    const state = [
        7,
        [
            [spec('DP-1'), [], { 'display-name': 'Dell 27"' }],
            [spec('eDP-1'), [], { 'display-name': 'Built-in display', 'is-builtin': true }],
            [spec('HDMI-1'), [], {}],
        ],
        [
            [0, 0, 1, 0, true, [spec('DP-1')], {}],
            [1920, 0, 2, 0, false, [spec('HDMI-1'), spec('eDP-1')], {}],
        ],
        {},
    ];
    assert.deepEqual(monitorNames(state), [
        { x: 0, y: 0, id: 'DP-1', name: 'Dell 27"', built_in: false },
        { x: 1920, y: 0, id: 'HDMI-1', name: '', built_in: true },
    ]);
});

test('an answer of another shape gives no names', () => {
    assert.deepEqual(monitorNames(null), []);
    assert.deepEqual(monitorNames([1, 'x', []]), []);
    assert.deepEqual(monitorNames([1, [[null]], [[0, 0, 1, 0, true, [], {}], 'x']]), []);
});

test('a parent is told apart from the one reported', () => {
    const reports = new Reports();
    assert.equal(reports.parentDiffers('7', '1'), false, 'a window not reported');
    reports.opened(window());
    assert.equal(reports.parentDiffers('7', undefined), false);
    assert.equal(reports.parentDiffers('7', '1'), true);
    const [line] = reports.changed(window({ transient_for: '1' }));
    assert.equal(JSON.parse(line).window_changed.window.transient_for, '1');
    assert.equal(reports.parentDiffers('7', '1'), false);
    assert.equal(reports.parentDiffers('7', undefined), true);
});

test('a window taken with the pointer and let go is reported with where it was left', () => {
    const reports = new Reports();
    assert.deepEqual(reports.grabbed('7'), [], 'a window not reported is not');
    reports.snapshot([], [window()], null);
    assert.deepEqual(names(reports.grabbed('7')), ['window_grabbed']);
    const frame = { x: 900, y: 100, width: 800, height: 600 };
    const lines = reports.released('7', frame, 1500, 400);
    assert.deepEqual(lines.map(line => JSON.parse(line)), [
        { window_released: { window: '7', frame, x: 1500, y: 400 } },
    ]);
    assert.deepEqual(reports.frame('7', frame), [], 'the frame was reported with it');
    assert.deepEqual(reports.released('8', frame, 0, 0), []);
});
