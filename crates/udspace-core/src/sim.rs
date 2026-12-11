//! A simulated backend: fake monitors and windows that obey the effects of an [`Engine`].
//!
//! It exists for scenario tests, which read like a session: open windows, press keys, look at
//! the frames. It behaves like a well-mannered system: a new window gets focus, a window asked
//! to close does close, and every frame that is set is taken, except by a window opened with
//! a smallest size by [`Sim::open_with_min_size`].
//!
//! A window in the fullscreen of the system is shown on a screen of its own, the way macOS
//! does it: focusing it brings that screen, focusing any other window or
//! [`Effect::ShowDesktop`] brings the desktop back. [`Sim::screen`] tells which is shown.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::command::Chain;
use crate::config::Config;
use crate::engine::{Capabilities, Effect, Engine, Event, WindowInfo, WindowKind, WindowState};
use crate::keys::KeyCombo;
use crate::layout::Rect;
use crate::monitors::{Monitor, MonitorId};
use crate::tree::WindowId;
use crate::workspaces::Refusal;

/// A fake window.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SimWindow {
    info: WindowInfo,
    hidden: bool,
    state: WindowState,
    /// The smallest width and height the window takes.
    min_size: Option<(i32, i32)>,
    /// A window that answers every frame with another, larger one: how many it answered.
    hostile: Option<i32>,
}

/// A simulated session.
#[derive(Debug, Clone)]
pub struct Sim {
    /// The window manager under test.
    pub engine: Engine,
    monitors: Vec<Monitor>,
    windows: BTreeMap<WindowId, SimWindow>,
    focused: Option<WindowId>,
    /// The window in the fullscreen of the system whose screen is shown instead of the desktop.
    fullscreen_screen: Option<WindowId>,
    pointer: (i32, i32),
    hotkeys: Vec<KeyCombo>,
    messages: Vec<String>,
    effects: Vec<Effect>,
    reloads: usize,
}

/// A monitor of the given size whose left edge is at `x`. The first one made at `x = 0` is main.
#[must_use]
pub fn monitor(id: &str, x: i32, width: i32, height: i32) -> Monitor {
    let frame = Rect::new(x, 0, width, height);
    Monitor {
        id: MonitorId::new(id),
        name: id.to_owned(),
        frame,
        visible: frame,
        is_main: x == 0,
        is_built_in: x == 0,
    }
}

impl Sim {
    /// Starts a session with a config and monitors, and performs the first scan.
    ///
    /// # Panics
    ///
    /// Panics when the config is not valid: a scenario must start from a config that loads.
    #[must_use]
    pub fn new(config: &str, monitors: Vec<Monitor>) -> Self {
        let config = match Config::parse(config) {
            Ok(config) => config,
            Err(errors) => panic!("the scenario config is not valid: {errors:?}"),
        };
        let mut sim = Self {
            engine: Engine::new(config, Capabilities::default()),
            monitors,
            windows: BTreeMap::new(),
            focused: None,
            fullscreen_screen: None,
            pointer: (0, 0),
            hotkeys: Vec::new(),
            messages: Vec::new(),
            effects: Vec::new(),
            reloads: 0,
        };
        sim.scan();
        sim
    }

    /// One monitor of 1200 by 900 points, which divides evenly in tests.
    #[must_use]
    pub fn single(config: &str) -> Self {
        Self::new(config, vec![monitor("main", 0, 1200, 900)])
    }

    /// UDSpace ends and starts again on the same system: the monitors and windows stay, the
    /// window manager is new and is given `saved` to build. Every window is in sight again,
    /// as after UDSpace ended, and gets the identifier `new_id` makes from its old one. What
    /// the system did to a window, such as fullscreen, is reported before the first scan, as
    /// the macOS backend does.
    ///
    /// # Panics
    ///
    /// Panics when the config is not valid.
    #[must_use]
    pub fn restart(
        &self,
        config: &str,
        saved: Option<crate::saved::Saved>,
        new_id: impl Fn(&str) -> String,
    ) -> Self {
        let config = match Config::parse(config) {
            Ok(config) => config,
            Err(errors) => panic!("the scenario config is not valid: {errors:?}"),
        };
        let renamed = |id: &WindowId| WindowId::new(new_id(id.as_str()));
        let windows = self
            .windows
            .iter()
            .map(|(id, window)| {
                let mut info = window.info.clone();
                info.id = renamed(id);
                let window = SimWindow {
                    info,
                    hidden: false,
                    state: window.state,
                    min_size: window.min_size,
                    hostile: window.hostile,
                };
                (renamed(id), window)
            })
            .collect();
        let mut sim = Self {
            engine: Engine::new(config, Capabilities::default()),
            monitors: self.monitors.clone(),
            windows,
            focused: self.focused.as_ref().map(renamed),
            fullscreen_screen: self.fullscreen_screen.as_ref().map(renamed),
            pointer: self.pointer,
            hotkeys: Vec::new(),
            messages: Vec::new(),
            effects: Vec::new(),
            reloads: 0,
        };
        if let Some(saved) = saved {
            sim.engine.restore(saved);
        }
        let states: Vec<Event> = sim
            .windows
            .iter()
            .filter(|(_, window)| window.state != WindowState::Normal)
            .map(|(id, window)| Event::WindowState {
                window: id.clone(),
                state: window.state,
            })
            .collect();
        for event in states {
            sim.send(event);
        }
        sim.scan();
        sim
    }

    /// Sends everything the fake system holds as a scan.
    pub fn scan(&mut self) {
        let event = Event::Scan {
            monitors: self.monitors.clone(),
            windows: self.windows.values().map(|w| w.info.clone()).collect(),
            focused: self.focused.clone(),
        };
        self.send(event);
    }

    /// Sends an event and carries out the effects, including the events they cause in turn.
    ///
    /// # Panics
    ///
    /// Panics when the engine and the fake system keep answering each other without end.
    pub fn send(&mut self, event: Event) {
        let mut pending = vec![event];
        // A well-behaved engine settles quickly; the bound turns a loop into a test failure.
        for _ in 0..1000 {
            let Some(event) = pending.pop() else {
                return;
            };
            for effect in self.engine.handle(event) {
                pending.extend(self.obey(&effect));
                self.effects.push(effect);
            }
        }
        panic!("the engine and the simulated backend did not settle");
    }

    /// Carries out one effect and returns the event the system would report back, if any.
    fn obey(&mut self, effect: &Effect) -> Option<Event> {
        match effect {
            Effect::SetFrame { window: id, frame } => {
                if let Some(window) = self.windows.get_mut(id) {
                    // A window with a smallest size keeps its top-left corner and grows to it,
                    // and the system reports the frame it really took.
                    let (width, height) = window.min_size.unwrap_or((0, 0));
                    let mut took = Rect::new(
                        frame.x,
                        frame.y,
                        frame.width.max(width),
                        frame.height.max(height),
                    );
                    if let Some(answered) = window.hostile.as_mut() {
                        *answered += 1;
                        took.width = frame.width + 20 + 10 * *answered;
                    }
                    window.info.frame = took;
                    if took != *frame {
                        return Some(Event::WindowResized {
                            window: id.clone(),
                            frame: took,
                        });
                    }
                }
            }
            Effect::Focus(window) => {
                self.focused = Some(window.clone());
                self.fullscreen_screen = self
                    .windows
                    .get(window)
                    .filter(|known| known.state == WindowState::NativeFullscreen)
                    .map(|_| window.clone());
            }
            Effect::ShowDesktop => {
                self.fullscreen_screen = None;
                self.focused = None;
            }
            Effect::Hide(window) => {
                if let Some(window) = self.windows.get_mut(window) {
                    window.hidden = true;
                }
            }
            Effect::Show(window) => {
                if let Some(window) = self.windows.get_mut(window) {
                    window.hidden = false;
                }
            }
            Effect::Close(window) => {
                if self.windows.remove(window).is_some() {
                    if self.focused.as_ref() == Some(window) {
                        self.focused = None;
                    }
                    return Some(Event::WindowGone(window.clone()));
                }
            }
            Effect::MovePointer {
                x,
                y,
                unless_within,
            } => {
                let (px, py) = self.pointer;
                let inside = unless_within.is_some_and(|area| {
                    px >= area.x && px < area.right() && py >= area.y && py < area.bottom()
                });
                if !inside {
                    self.pointer = (*x, *y);
                }
            }
            Effect::RegisterHotkeys(combos) => self.hotkeys.clone_from(combos),
            Effect::ShowMessage(message) => self.messages.push(message.clone()),
            Effect::ReloadConfig => self.reloads += 1,
            Effect::WindowRulesApplied { .. } | Effect::MoveFullscreen { .. } => {}
        }
        None
    }

    /// Opens a tiled window. Its identifier, application and title are all `name`.
    pub fn open(&mut self, name: &str) {
        self.open_window(name, name, name, WindowKind::Normal);
    }

    /// Opens a tiled window that is never smaller than `width` by `height`, as an application
    /// with a smallest size: given a smaller frame, it keeps the top-left corner, takes its
    /// smallest size, and the system reports the frame it took.
    pub fn open_with_min_size(&mut self, name: &str, width: i32, height: i32) {
        self.open_any(name, name, name, WindowKind::Normal, Some((width, height)));
    }

    /// Opens a tiled window that answers every frame it is given with another one: it keeps
    /// the top-left corner and is wider each time, more than any smallest size would explain.
    pub fn open_hostile(&mut self, name: &str) {
        self.open(name);
        if let Some(window) = self.windows.get_mut(&WindowId::new(name)) {
            window.hostile = Some(0);
        }
    }

    /// Opens a window that floats, such as a dialog.
    pub fn open_dialog(&mut self, name: &str) {
        self.open_window(name, name, name, WindowKind::Dialog);
    }

    /// Opens a window with every detail given. The system focuses it, unless a window rule
    /// sent it to a workspace that is not shown.
    pub fn open_window(&mut self, id: &str, app_id: &str, title: &str, kind: WindowKind) {
        self.open_any(id, app_id, title, kind, None);
    }

    /// Opens a window that floats where its application puts it, such as a window an
    /// application opens again where it was when the application quit.
    pub fn open_dialog_at(&mut self, name: &str, frame: Rect) {
        self.open_at(name, name, name, WindowKind::Dialog, None, frame);
    }

    fn open_any(
        &mut self,
        id: &str,
        app_id: &str,
        title: &str,
        kind: WindowKind,
        min_size: Option<(i32, i32)>,
    ) {
        let frame = Rect::new(100, 100, 400, 300);
        self.open_at(id, app_id, title, kind, min_size, frame);
    }

    fn open_at(
        &mut self,
        id: &str,
        app_id: &str,
        title: &str,
        kind: WindowKind,
        min_size: Option<(i32, i32)>,
        frame: Rect,
    ) {
        let info = WindowInfo {
            id: WindowId::new(id),
            app_id: app_id.to_owned(),
            app_name: app_id.to_owned(),
            title: title.to_owned(),
            frame,
            kind,
        };
        let id = info.id.clone();
        self.windows.insert(
            id.clone(),
            SimWindow {
                info: info.clone(),
                hidden: false,
                state: WindowState::Normal,
                min_size,
                hostile: None,
            },
        );
        self.send(Event::WindowAppeared(info));
        if self.windows.get(&id).is_some_and(|window| !window.hidden) {
            self.focused = Some(id.clone());
            self.send(Event::WindowFocused(id));
        }
    }

    /// The system says a window is of another kind now, as when an application gives an
    /// ordinary window a parent and it becomes a dialog.
    pub fn change_kind(&mut self, name: &str, kind: WindowKind) {
        let id = WindowId::new(name);
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        window.info.kind = kind;
        let info = window.info.clone();
        self.send(Event::WindowChanged(info));
    }

    /// The user closes a window.
    pub fn close(&mut self, name: &str) {
        let id = WindowId::new(name);
        self.windows.remove(&id);
        if self.focused.as_ref() == Some(&id) {
            self.focused = None;
        }
        self.send(Event::WindowGone(id));
    }

    /// The system minimizes a window, puts it in its own fullscreen, or undoes that. A window
    /// put in fullscreen gets a screen of its own, which is shown and has focus.
    pub fn set_state(&mut self, name: &str, state: WindowState) {
        let id = WindowId::new(name);
        if let Some(window) = self.windows.get_mut(&id) {
            window.state = state;
        }
        match state {
            WindowState::NativeFullscreen => {
                self.fullscreen_screen = Some(id.clone());
                self.focused = Some(id.clone());
            }
            _ if self.fullscreen_screen.as_ref() == Some(&id) => self.fullscreen_screen = None,
            _ => {}
        }
        self.send(Event::WindowState {
            window: id.clone(),
            state,
        });
        if state == WindowState::NativeFullscreen {
            self.send(Event::WindowFocused(id));
        }
    }

    /// The user clicks a window.
    pub fn click(&mut self, name: &str) {
        let id = WindowId::new(name);
        self.focused = Some(id.clone());
        self.send(Event::WindowFocused(id));
    }

    /// The user drags or resizes a window to a frame.
    pub fn drag(&mut self, name: &str, frame: Rect) {
        let id = WindowId::new(name);
        if let Some(window) = self.windows.get_mut(&id) {
            window.info.frame = frame;
        }
        self.send(Event::WindowMoved { window: id, frame });
    }

    /// The user moves the pointer to this point and leaves it there. What the real backend
    /// does is done here: the engine is asked which window is under the pointer, and told
    /// that the pointer is over it.
    pub fn hover(&mut self, x: i32, y: i32) {
        self.pointer = (x, y);
        if let Some(window) = self.engine.window_under((x, y)) {
            self.send(Event::PointerOver(window));
        }
    }

    /// The user presses the button on a window, to drag it or to pull an edge.
    pub fn grab(&mut self, name: &str) {
        self.send(Event::WindowGrabbed(WindowId::new(name)));
    }

    /// The user lets go of a window with the pointer at this point.
    pub fn release(&mut self, name: &str, x: i32, y: i32) {
        self.send(Event::WindowReleased {
            window: WindowId::new(name),
            pointer: (x, y),
        });
    }

    /// Presses a key combination such as `alt-h`.
    ///
    /// # Panics
    ///
    /// Panics when the combination is not valid or not registered in the active mode: the real
    /// system would not deliver it.
    pub fn press(&mut self, keys: &str) {
        let combo = match KeyCombo::parse(keys) {
            Ok(combo) => combo,
            Err(error) => panic!("'{keys}' is not a key combination: {error:?}"),
        };
        assert!(
            self.hotkeys.contains(&combo),
            "'{keys}' is not bound in mode '{}'",
            self.engine.mode()
        );
        self.send(Event::HotkeyPressed(combo));
    }

    /// Runs a command as the command line would send it.
    ///
    /// # Panics
    ///
    /// Panics when the text is not a valid command text.
    pub fn command(&mut self, text: &str) {
        let _ = self.command_line(text);
    }

    /// Runs a command text the way the command line does, with `&&`, `||` and `;`, and returns
    /// the result of the whole text.
    ///
    /// # Errors
    ///
    /// Returns the failure of the last command that ran, when it failed.
    ///
    /// # Panics
    ///
    /// Panics when the text is not a valid command text, or as [`Sim::send`] does.
    pub fn command_line(&mut self, text: &str) -> Result<(), Refusal> {
        let chain = Chain::parse(text)
            .unwrap_or_else(|error| panic!("'{text}' is not a command text: {error:?}"));
        let (result, effects) = self.engine.handle_chain(&chain);
        // The system carries out every effect, then reports what came of them, as `send` does.
        let mut reports = Vec::new();
        for effect in effects {
            reports.extend(self.obey(&effect));
            self.effects.push(effect);
        }
        for event in reports {
            self.send(event);
        }
        result
    }

    /// Replaces the connected monitors.
    pub fn connect(&mut self, monitors: Vec<Monitor>) {
        self.monitors.clone_from(&monitors);
        self.send(Event::MonitorsChanged(monitors));
    }

    /// Loads another config, as after `reload-config`.
    ///
    /// # Panics
    ///
    /// Panics when the config is not valid.
    pub fn load_config(&mut self, config: &str) {
        match Config::parse(config) {
            Ok(config) => self.send(Event::ConfigChanged(Box::new(config))),
            Err(errors) => panic!("the scenario config is not valid: {errors:?}"),
        }
    }

    /// Every visible window with its frame, one per line: `name x,y widthxheight`, in the order
    /// of their names.
    #[must_use]
    pub fn frames(&self) -> String {
        let mut text = String::new();
        for (id, window) in &self.windows {
            if !window.hidden {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = window.info.frame;
                let _ = writeln!(text, "{id} {x},{y} {width}x{height}");
            }
        }
        text
    }

    /// The names of the hidden windows, separated by spaces.
    #[must_use]
    pub fn hidden(&self) -> String {
        let names: Vec<&str> = self
            .windows
            .iter()
            .filter(|(_, window)| window.hidden)
            .map(|(id, _)| id.as_str())
            .collect();
        names.join(" ")
    }

    /// What the fake system shows: `desktop`, or `fullscreen <name>` for the screen of a window
    /// in its fullscreen.
    #[must_use]
    pub fn screen(&self) -> String {
        self.fullscreen_screen
            .as_ref()
            .map_or_else(|| "desktop".to_owned(), |id| format!("fullscreen {id}"))
    }

    /// The name of the window the fake system has focused, or `-`.
    #[must_use]
    pub fn focused(&self) -> &str {
        self.focused.as_ref().map_or("-", WindowId::as_str)
    }

    /// The window tree as text.
    #[must_use]
    pub fn tree(&self) -> String {
        self.engine.tree().to_string()
    }

    /// Each monitor with the workspace it shows: `main:1 side:2`.
    #[must_use]
    pub fn workspaces(&self) -> String {
        let engine = &self.engine;
        let shown: Vec<String> = engine
            .monitors()
            .list()
            .iter()
            .map(|monitor| {
                let name = engine
                    .monitors()
                    .shown_on(&monitor.id)
                    .and_then(|workspace| engine.tree().workspace_name(workspace))
                    .unwrap_or("-");
                format!("{}:{name}", monitor.id.as_str())
            })
            .collect();
        shown.join(" ")
    }

    /// Where the pointer is.
    #[must_use]
    pub fn pointer(&self) -> (i32, i32) {
        self.pointer
    }

    /// The registered key combinations as text, sorted.
    #[must_use]
    pub fn hotkeys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.hotkeys.iter().map(ToString::to_string).collect();
        keys.sort();
        keys
    }

    /// Messages shown to the user so far.
    #[must_use]
    pub fn messages(&self) -> &[String] {
        &self.messages
    }

    /// How often the engine asked for the config to be read again.
    #[must_use]
    pub fn reloads(&self) -> usize {
        self.reloads
    }

    /// The effects emitted since the last call, in order.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }
}
