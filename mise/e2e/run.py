# The scenarios of `mise run test:e2e`, run inside the virtual machine against the headless
# session of ext:session, with UDSpace installed from its package and the helper extension
# enabled. Usage: python3 run.py <work directory>. The work directory holds reference.toml and
# gets udspace.log. Prints one line per check, PASS or FAIL, and the scenarios a headless session
# cannot cover; exits 1 when a check failed.
import json
import os
import subprocess
import sys
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

WORK = sys.argv[1]
HOME = os.path.expanduser("~")
RUNTIME = f"/run/user/{os.getuid()}"
SESSION = f"{HOME}/.cache/udspace-session"
UDSPACE = "/usr/bin/udspace"
UUID = "udspace@vasylherman.github.io"
CONFIG = f"{HOME}/.config/udspace/udspace.toml"
UNIT = f"{HOME}/.config/systemd/user/udspace.service"
LOG = f"{WORK}/udspace.log"

with open(f"{SESSION}/bus") as f:
    BUS_ADDRESS = f.read().strip()
with open(f"{SESSION}/x11") as f:
    X11 = dict(line.strip().split("=", 1) for line in f if "=" in line)
BUS = Gio.DBusConnection.new_for_address_sync(
    BUS_ADDRESS,
    Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,
    None, None)

results = []


class Stop(Exception):
    """A step that the next steps need did not happen."""


def check(name, ok, detail=""):
    results.append((name, bool(ok)))
    print(f"{'PASS' if ok else 'FAIL'}  {name}{': ' + detail if detail else ''}", flush=True)
    return ok


def require(name, ok, detail=""):
    if not check(name, ok, detail):
        raise Stop(name)


def until(probe, within, every=0.25):
    """Calls probe until it returns something true or the time is up; returns the last answer."""
    deadline = time.monotonic() + within
    while True:
        answer = probe()
        if answer or time.monotonic() >= deadline:
            return answer
        time.sleep(every)


# --- the shell ---------------------------------------------------------------------------------

def ev(js):
    """Runs JavaScript in the shell; the code returns JSON text, which is decoded."""
    answer = BUS.call_sync("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell", "Eval",
                           GLib.Variant("(s)", (js,)), None, Gio.DBusCallFlags.NONE, 5000, None)
    ok, text = answer.unpack()
    if not ok:
        raise RuntimeError(f"the shell refused the JavaScript: {text}")
    return json.loads(json.loads(text)) if text else None


def extension_info(uuid):
    answer = BUS.call_sync("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell.Extensions",
                           "GetExtensionInfo", GLib.Variant("(s)", (uuid,)), None,
                           Gio.DBusCallFlags.NONE, 5000, None)
    return answer.unpack()[0]


SHELL_WINDOWS = """JSON.stringify(global.display.list_all_windows()
    .filter(w => w.get_window_type() === 0)
    .map(w => ({ id: String(w.get_id()), title: w.get_title(), min: w.minimized,
                 frame: (r => ({ x: r.x, y: r.y, width: r.width, height: r.height }))(w.get_frame_rect()) })))"""


def shell():
    """Every normal window the shell has, by its number."""
    return {w["id"]: w for w in ev(SHELL_WINDOWS)}


def load_main():
    """Makes the shell ready for keys and the pointer, as a user's session would be."""
    ev("import('resource:///org/gnome/shell/ui/main.js').then(m => { global._e2eMain = m; }); JSON.stringify(true)")
    require("the shell's main module is reachable", until(lambda: ev("JSON.stringify(!!global._e2eMain)"), 5))
    # The virtual keyboard and pointer are made once, a moment before they are first used.
    ev("""const C = imports.gi.Clutter; const seat = C.get_default_backend().get_default_seat();
        global._e2eKeyboard ??= seat.create_virtual_device(C.InputDeviceType.KEYBOARD_DEVICE);
        global._e2ePointer ??= seat.create_virtual_device(C.InputDeviceType.POINTER_DEVICE);
        JSON.stringify(true)""")
    # A headless shell starts with the pointer at 0,0, inside the barriers of the hot corner,
    # where no user keeps it. Moving it out presses on the barriers, which can stop it at their
    # edge and open the overview; from there, a warp to the second monitor ends in that
    # monitor's own hot corner. So the pointer goes to the middle of the main monitor first, in
    # as many warps as that takes, and the overview is closed after that.
    middle = ev("""const m = global._e2eMain.layoutManager.primaryMonitor;
        JSON.stringify([m.x + m.width / 2, m.y + m.height / 2])""")
    centred = until(lambda: ev(f"""imports.gi.Clutter.get_default_backend().get_default_seat()
        .warp_pointer({middle[0]}, {middle[1]});
        JSON.stringify(global.get_pointer().slice(0, 2).join() === '{middle[0]},{middle[1]}')"""), 5, 0.5)
    require("the pointer starts in the middle of the main monitor", centred,
            str(ev("JSON.stringify(global.get_pointer().slice(0, 2))")))

    # A headless shell also starts in the overview. It counts as closed only when it is still
    # closed two seconds after a hide.
    def closed():
        if not ev("global._e2eMain.overview.hide(); JSON.stringify(global._e2eMain.overview.visible)"):
            time.sleep(2)
            return not overview_open()
        return False
    require("the overview of the start closes", until(closed, 30, 1))


def overview_open():
    return ev("JSON.stringify(global._e2eMain.overview.visible)")


def press(*keys):
    """Holds each key in order and lets them go in reverse, with a virtual keyboard."""
    names = json.dumps(list(keys))
    ev(f"""const C = imports.gi.Clutter; const G = imports.gi.GLib;
        if (!global._e2eKeyboard) global._e2eKeyboard = C.get_default_backend().get_default_seat()
            .create_virtual_device(C.InputDeviceType.KEYBOARD_DEVICE);
        const d = global._e2eKeyboard; let t = G.get_monotonic_time();
        const ks = {names}.map(n => C['KEY_' + n]);
        for (const k of ks) d.notify_keyval(t += 1000, k, C.KeyState.PRESSED);
        for (const k of [...ks].reverse()) d.notify_keyval(t += 1000, k, C.KeyState.RELEASED);
        JSON.stringify(true)""")


def pointer(action):
    ev(f"""const C = imports.gi.Clutter; const G = imports.gi.GLib;
        if (!global._e2ePointer) global._e2ePointer = C.get_default_backend().get_default_seat()
            .create_virtual_device(C.InputDeviceType.POINTER_DEVICE);
        const p = global._e2ePointer; const t = G.get_monotonic_time(); {action}; JSON.stringify(true)""")


def key(name, pressed):
    state = "PRESSED" if pressed else "RELEASED"
    ev(f"""const C = imports.gi.Clutter; global._e2eKeyboard.notify_keyval(
        imports.gi.GLib.get_monotonic_time(), C.KEY_{name}, C.KeyState.{state}); JSON.stringify(true)""")


def drag(start, end):
    """Holds Super, presses the first button at one place, moves to the other in steps and lets
    go: the move of the shell that works anywhere in a window."""
    (x0, y0), (x1, y1) = start, end
    pointer(f"p.notify_absolute_motion(t, {x0}, {y0})")
    time.sleep(0.3)
    key("Super_L", True)
    time.sleep(0.1)
    pointer("p.notify_button(t, 1, C.ButtonState.PRESSED)")
    time.sleep(0.3)
    for step in range(1, 11):
        pointer(f"p.notify_absolute_motion(t, {x0 + (x1 - x0) * step // 10}, {y0 + (y1 - y0) * step // 10})")
        time.sleep(0.05)
    time.sleep(0.3)
    pointer("p.notify_button(t, 1, C.ButtonState.RELEASED)")
    time.sleep(0.1)
    key("Super_L", False)


def keys_given_back():
    """Whether alt-1, which the reference config binds, is free again: a grab of our own works."""
    return ev("""const a = global.display.grab_accelerator('<Alt>1', 0);
        if (a) global.display.ungrab_accelerator(a); JSON.stringify(a !== 0)""")


def quit_from_menu():
    ev(f"""const b = global._e2eMain.panel.statusArea['{UUID}'];
        const item = b.menu._getMenuItems().find(i => (i.label?.text ?? '') === 'Quit UDSpace');
        if (item) item.activate(null); JSON.stringify(!!item)""")


# --- applications ------------------------------------------------------------------------------

def launch(command, x11):
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=BUS_ADDRESS, XDG_RUNTIME_DIR=RUNTIME)
    if x11:
        env.update(X11)
        env.pop("WAYLAND_DISPLAY", None)
    else:
        env["WAYLAND_DISPLAY"] = "wayland-0"
        env.pop("DISPLAY", None)
    subprocess.Popen(["setsid", *command], env=env, stdin=subprocess.DEVNULL,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def xterm(title):
    return ["xterm", "-T", title, "-e", "sleep", "infinity"], True


def editor():
    return ["gnome-text-editor", "--new-window"], False


def open_window(app):
    """Opens a window and returns its number once UDSpace manages it."""
    before = set(windows())
    launch(*app)
    fresh = until(lambda: [i for i in windows() if i not in before], 20, 0.5)
    if not fresh:
        raise Stop(f"no window from {app[0][0]} within 20 seconds")
    return fresh[0]


# --- UDSpace -----------------------------------------------------------------------------------

def ud(*words):
    out = subprocess.run([UDSPACE, *words], env=dict(os.environ, XDG_RUNTIME_DIR=RUNTIME),
                         capture_output=True, text=True, timeout=10)
    return out.stdout


def ud_json(*words):
    text = ud(*words, "--json")
    return json.loads(text) if text.strip() else []


def windows():
    return {w["id"]: w for w in ud_json("list-windows")}


def shows():
    """The workspace each monitor shows, by monitor."""
    return {m["id"]: m["workspace"] for m in ud_json("list-monitors")}


def running():
    return subprocess.run(["pgrep", "-x", "udspace"], capture_output=True).returncode == 0


def connections():
    try:
        with open(LOG) as f:
            return sum("the shell extension connected" in line for line in f)
    except FileNotFoundError:
        return 0


def wait_connected(count_before, within=30):
    """Waits until UDSpace logged one more connection of the extension and knows both monitors."""
    return until(lambda: connections() > count_before and len(ud_json("list-monitors")) == 2, within, 0.5)


def start_udspace():
    before = connections()
    subprocess.Popen(["setsid", UDSPACE], env=dict(os.environ, XDG_RUNTIME_DIR=RUNTIME),
                     stdin=subprocess.DEVNULL, stdout=open(LOG, "a"), stderr=subprocess.STDOUT)
    return wait_connected(before)


def systemctl(*words):
    env = dict(os.environ, XDG_RUNTIME_DIR=RUNTIME)
    env.pop("DBUS_SESSION_BUS_ADDRESS", None)
    return subprocess.run(["systemctl", "--user", *words], env=env, capture_output=True,
                          text=True).stdout.strip()


def agree(ids):
    """The windows whose frame in UDSpace differs from the frame the shell gives, with both."""
    ours, theirs = windows(), shell()
    return {i: (ours[i]["frame"], theirs[i]["frame"]) for i in ids
            if i not in ours or i not in theirs or ours[i]["frame"] != theirs[i]["frame"]}


def settled(ids, within=10):
    """Waits until UDSpace and the shell agree on the frames; returns what still differs."""
    until(lambda: not agree(ids), within, 0.5)
    return agree(ids)


def places():
    """Every window: workspace, visible, minimized in the shell and, when visible, its frame."""
    s = shell()
    return {i: (w["workspace"], w["visible"], s[i]["min"], s[i]["frame"] if w["visible"] else None)
            for i, w in windows().items() if i in s}


def inside(frame, area):
    return (area["x"] <= frame["x"] and area["y"] <= frame["y"]
            and frame["x"] + frame["width"] <= area["x"] + area["width"]
            and frame["y"] + frame["height"] <= area["y"] + area["height"])


# --- scenarios ---------------------------------------------------------------------------------

state = {}


def package():
    info = extension_info(UUID)
    path = str(info.get("path", ""))
    # Type 1 is an extension of the system, 2 one of the user.
    check("the shell runs the extension of the package", path.startswith("/usr/share/") and info.get("type") == 1,
          f"path {path}, type {info.get('type')}")
    version = subprocess.run([UDSPACE, "--version"], capture_output=True, text=True).stdout.strip()
    check("udspace is the binary of the package", version.startswith("udspace "), version)


def reference():
    os.makedirs(os.path.dirname(CONFIG), exist_ok=True)
    with open(f"{WORK}/reference.toml") as source, open(CONFIG, "w") as target:
        target.write(source.read())
    require("udspace starts and the extension connects", start_udspace())
    load_main()
    monitors = ud_json("list-monitors")
    main = next(m for m in monitors if m["main"])
    second = next(m for m in monitors if not m["main"])
    state.update(main=main, second=second)
    ud("workspace", "1")
    six = [open_window(app) for app in
           [editor(), xterm("e2e-1"), editor(), xterm("e2e-2"), editor(), xterm("e2e-3")]]
    state["six"] = six
    differs = settled(six)
    w, s = windows(), shell()
    require("six windows on workspace 1", all(w[i]["workspace"] == "1" and w[i]["visible"] for i in six),
            str({i: (w[i]["app-id"], w[i]["workspace"]) for i in six}))
    check("the frames of UDSpace and the shell agree", not differs,
          "; ".join(f"{i}: udspace {a} shell {b}" for i, (a, b) in differs.items()))
    check("every window shown on the main monitor",
          all(not s[i]["min"] and inside(s[i]["frame"], main["usable"]) for i in six),
          str({i: s[i]["frame"] for i in six}))
    state["six_frames"] = {i: s[i]["frame"] for i in six}


def untouched(ids):
    s = shell()
    return all(not s[i]["min"] and s[i]["frame"] == state["six_frames"][i] for i in ids)


def monitors():
    main, second, six = state["main"]["id"], state["second"]["id"], state["six"]
    # Workspace 2 and 3 belong to the second monitor in the reference config.
    ud("workspace", "2")
    check("workspace 2 shows on the second monitor", until(lambda: shows().get(second) == "2", 5), str(shows()))
    seventh = open_window(xterm("e2e-7"))
    state["seventh"] = seventh
    settled([seventh])
    check("a window opened there lands on the second monitor",
          inside(shell()[seventh]["frame"], state["second"]["usable"]), str(shell()[seventh]["frame"]))
    ud("workspace", "3")
    check("the second monitor switches alone: its window is hidden",
          until(lambda: shell()[seventh]["min"], 5), f"shows {shows()}")
    check("... and the main monitor is left as it was", untouched(six) and shows().get(main) == "1", str(shows()))
    ud("focus-monitor", "left")
    ud("workspace", "4")
    check("the main monitor switches alone: its six windows are hidden",
          until(lambda: all(shell()[i]["min"] for i in six), 5), f"shows {shows()}")
    check("... and the second monitor still shows workspace 3",
          shows().get(second) == "3" and shell()[seventh]["min"], str(shows()))


def keys():
    main, second, six = state["main"]["id"], state["second"]["id"], state["six"]
    check("the overview stays closed", not overview_open(), "keys of the shell's overview are not UDSpace's")
    press("Alt_L", "1")
    check("alt-1 shows workspace 1 again", until(lambda: shows().get(main) == "1" and untouched(six), 5),
          f"shows {shows()}")
    press("Alt_L", "3")
    check("alt-3 goes to workspace 3 on the second monitor",
          until(lambda: shows().get(second) == "3" and next(m for m in ud_json("list-monitors") if m["id"] == second)["focused"], 5),
          str(ud_json("list-monitors")))


def dragging():
    ud("workspace", "3")
    left = open_window(xterm("e2e-8"))
    right = open_window(xterm("e2e-9"))
    ud("layout", "tiles")
    ud("layout", "horizontal")
    settled([left, right])
    s = shell()
    a, b = sorted([left, right], key=lambda i: s[i]["frame"]["x"])
    fa, fb = s[a]["frame"], s[b]["frame"]
    require("two windows side by side on workspace 3", fa["x"] + fa["width"] <= fb["x"], f"{fa} {fb}")
    drag((fa["x"] + fa["width"] // 2, fa["y"] + fa["height"] // 2), (fb["x"] + fb["width"] // 2, fb["y"] + fb["height"] // 2))
    swapped = until(lambda: (lambda t: t[a]["frame"]["x"] > t[b]["frame"]["x"])(shell()), 5)
    differs = settled([a, b])
    s = shell()
    # Super let go alone opens the overview; after a drag the shell must not.
    time.sleep(0.5)
    check("the overview stays closed after the drag", not overview_open())
    check("a drag swaps two windows", swapped and not differs,
          f"dragged {s[a]['frame']}, other {s[b]['frame']}, differs {differs}")


def restart():
    time.sleep(4)  # the layout file is written a moment after a change
    before, shown_before = places(), shows()
    quit_from_menu()
    require("Quit UDSpace ends udspace", until(lambda: not running(), 10))
    s = shell()
    check("every window is shown after the quit", not any(w["min"] for w in s.values()),
          str({i: w["min"] for i, w in s.items()}))
    check("the keys are given back after the quit", keys_given_back())
    require("udspace starts again", start_udspace())
    until(lambda: places() == before, 10, 0.5)
    after = places()
    check("the layout is back after the start", after == before and shows() == shown_before,
          f"monitors {shown_before} / {shows()}; differs "
          f"{ {i: (before.get(i), after.get(i)) for i in set(before) | set(after) if before.get(i) != after.get(i)} }")


def service():
    unit = open(UNIT).read() if os.path.exists(UNIT) else ""
    check("start-at-login wrote a user service for the binary of the package", f'ExecStart="{UDSPACE}"' in unit
          and systemctl("is-enabled", "udspace") == "enabled", " / ".join(unit.splitlines()[:3]))
    time.sleep(4)
    before, shown_before = places(), shows()
    quit_from_menu()
    require("Quit UDSpace ends udspace", until(lambda: not running(), 10))
    systemctl("start", "udspace")
    # The service writes its log to the journal, so the connection is seen through the command.
    started = until(lambda: systemctl("is-active", "udspace") == "active" and len(ud_json("list-monitors")) == 2
                    and bool(windows()), 30, 0.5)
    require("the service starts and the extension connects", started, systemctl("is-active", "udspace"))
    until(lambda: places() == before, 10, 0.5)
    check("the layout is back under the service", places() == before and shows() == shown_before,
          f"monitors {shown_before} / {shows()}")
    systemctl("stop", "udspace")
    stopped = until(lambda: systemctl("is-active", "udspace") != "active" and not running(), 10)
    check("the service stops", stopped, systemctl("is-active", "udspace"))
    s = shell()
    check("every window is shown after the service stopped",
          until(lambda: not any(w["min"] for w in shell().values()), 5), str({i: w["min"] for i, w in s.items()}))
    check("the keys are given back after the service stopped", keys_given_back())


NOT_COVERED = [
    ("lock and unlock", "a headless session has no lock screen"),
    ("a real login", "a headless session starts without a display manager or a login"),
    ("a restart of the shell with windows", "the windows of a headless shell end with it"),
]


def main():
    scenarios = [package, reference, monitors, keys, dragging, restart, service]
    for scenario in scenarios:
        print(f"--- {scenario.__name__}", flush=True)
        try:
            scenario()
        except Stop as stop:
            print(f"stopped: the steps after '{stop}' need it", flush=True)
            break
        except Exception as error:  # noqa: BLE001 - any error ends the run as a failure
            check(f"{scenario.__name__} ran to the end", False, f"{type(error).__name__}: {error}")
            break
    for name, reason in NOT_COVERED:
        print(f"NOT COVERED  {name}: {reason}", flush=True)
    failed = [name for name, ok in results if not ok]
    print(f"==> {len(results) - len(failed)} of {len(results)} checks passed", flush=True)
    return 1 if failed or not results else 0


if __name__ == "__main__":
    sys.exit(main())
