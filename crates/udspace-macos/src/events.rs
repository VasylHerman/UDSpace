//! The events `udspace subscribe` prints, worked out by comparing the state of the window
//! manager before and after.
//!
//! Nothing here sends anything: [`crate::manager`] reads a [`Snapshot`] after every change and
//! passes the lines [`Snapshot::changes`] returns to each subscriber. Every line is one JSON
//! object with the kind of the event and the [`VERSION`] of the format.

use std::sync::mpsc::{self, Receiver, Sender, SyncSender};

use serde_json::{Value, json};
use udspace_core::engine::Engine;

/// How many lines may wait for a subscriber that has not read them yet. One that falls this
/// far behind is disconnected, so that it never holds up the window manager or makes memory
/// grow.
pub const BACKLOG: usize = 256;

/// The version of the format of the events. It changes only when a field is removed or
/// changes its meaning; new fields can appear without a new version.
pub const VERSION: u32 = 1;

/// The last line of a stream when UDSpace ends on purpose. A stream that ends without it was
/// cut: the subscriber fell behind, or UDSpace stopped by a fault.
pub const END: &str = r#"{"event":"end","version":1}"#;

/// A line for a subscriber, without its line break, and whom to tell once it is written.
pub type Line = (String, Option<Sender<()>>);

/// The kinds of event, in the order they are printed when several change at once.
pub const KINDS: [Kind; 3] = [Kind::Focus, Kind::Workspace, Kind::Mode];

/// A kind of event a subscriber can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The focused window changed, or its title.
    Focus,
    /// The active workspace, or the workspace a monitor shows, changed.
    Workspace,
    /// The binding mode changed.
    Mode,
}

impl Kind {
    /// The name of the kind, as written on the command line and in the events.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Focus => "focus",
            Self::Workspace => "workspace",
            Self::Mode => "mode",
        }
    }
}

/// Reads the kinds of event to print from the words after `subscribe`. No word means every
/// kind; a kind named twice counts once.
///
/// # Errors
///
/// Returns a sentence for the user when a word is not a kind.
pub fn parse<S: AsRef<str>>(words: &[S]) -> Result<Vec<Kind>, String> {
    let mut kinds = Vec::new();
    for word in words {
        let word = word.as_ref();
        let Some(kind) = KINDS.into_iter().find(|kind| kind.name() == word) else {
            return Err(format!(
                "subscribe: unknown kind '{word}'; the kinds are focus, workspace and mode"
            ));
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    if kinds.is_empty() {
        kinds = KINDS.to_vec();
    }
    kinds.sort_unstable();
    Ok(kinds)
}

/// What the events say about the state of the window manager at one moment: the event of
/// each kind, as it would be printed now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The line of each kind, in the order of [`KINDS`].
    lines: [String; 3],
}

impl Snapshot {
    /// Reads the state of the window manager.
    #[must_use]
    pub fn of(engine: &Engine) -> Self {
        Self {
            lines: KINDS.map(|kind| event(engine, kind).to_string()),
        }
    }

    /// The line of one kind of event, without the line break.
    #[must_use]
    pub fn line(&self, kind: Kind) -> &str {
        &self.lines[index(kind)]
    }

    /// The lines of the kinds in `kinds` that differ from `before`, in the order of
    /// [`KINDS`]. Without `before`, the state now of every kind in `kinds`.
    #[must_use]
    pub fn changes(&self, before: Option<&Self>, kinds: &[Kind]) -> Vec<String> {
        KINDS
            .into_iter()
            .filter(|kind| kinds.contains(kind))
            .filter(|&kind| before.is_none_or(|before| before.line(kind) != self.line(kind)))
            .map(|kind| self.line(kind).to_owned())
            .collect()
    }
}

/// Everyone who follows the events, with the state they were last told.
#[derive(Debug, Default)]
pub struct Subscribers {
    list: Vec<Subscriber>,
    /// The state at the last [`Subscribers::publish`]; `None` while nobody listens.
    last: Option<Snapshot>,
}

#[derive(Debug)]
struct Subscriber {
    kinds: Vec<Kind>,
    to: SyncSender<Line>,
    /// Whether it was told the state at least once.
    told: bool,
}

impl Subscribers {
    /// Adds a subscriber of `kinds` and returns where its lines arrive. It gets the state now
    /// at the next [`Subscribers::publish`]. When it falls behind by more than
    /// [`BACKLOG`] lines, or drops the receiver, it is left out from then on, and the
    /// receiver sees the end.
    pub fn add(&mut self, kinds: Vec<Kind>) -> Receiver<Line> {
        let (to, from) = mpsc::sync_channel(BACKLOG);
        self.list.push(Subscriber {
            kinds,
            to,
            told: false,
        });
        from
    }

    /// Whether anybody listens.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// How many listen.
    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Tells every subscriber what changed since the last call, never waiting for one.
    pub fn publish(&mut self, now: Snapshot) {
        let last = self.last.as_ref();
        self.list.retain_mut(|subscriber| {
            let before = if subscriber.told { last } else { None };
            subscriber.told = true;
            now.changes(before, &subscriber.kinds)
                .into_iter()
                .all(|line| subscriber.to.try_send((line, None)).is_ok())
        });
        self.last = (!self.list.is_empty()).then_some(now);
    }

    /// Tells every subscriber that UDSpace ends, with [`END`] as its last line, and lets them
    /// all go. The returned receiver sees the end once every subscriber wrote that line or
    /// went away; one that fell too far behind gets no last line.
    pub fn end(&mut self) -> Receiver<()> {
        let (written, all_written) = mpsc::channel();
        for subscriber in self.list.drain(..) {
            let _ = subscriber
                .to
                .try_send((END.to_owned(), Some(written.clone())));
        }
        self.last = None;
        all_written
    }
}

fn index(kind: Kind) -> usize {
    match kind {
        Kind::Focus => 0,
        Kind::Workspace => 1,
        Kind::Mode => 2,
    }
}

fn event(engine: &Engine, kind: Kind) -> Value {
    let tree = engine.tree();
    let active = engine.focus().workspace();
    let name_of = |workspace| tree.workspace_name(workspace).unwrap_or_default();
    let mut event = json!({ "event": kind.name(), "version": VERSION });
    let fields = match kind {
        Kind::Focus => {
            let focused = engine.focus().focused(tree).window;
            let window = focused.as_ref().and_then(|id| {
                engine.windows().find(|info| info.id == *id).map(|info| {
                    json!({
                        "id": info.id.as_str(),
                        "app-id": info.app_id,
                        "app-name": info.app_name,
                        "title": info.title,
                    })
                })
            });
            let workspace = focused
                .as_ref()
                .and_then(|id| tree.node_of(id))
                .and_then(|node| tree.workspace_of(node))
                .unwrap_or(active);
            json!({ "window": window, "workspace": name_of(workspace) })
        }
        Kind::Workspace => {
            let monitors = engine.monitors();
            let shown: Vec<Value> = monitors
                .list()
                .iter()
                .map(|monitor| {
                    json!({
                        "name": monitor.name,
                        "workspace": monitors.shown_on(&monitor.id).map(name_of),
                    })
                })
                .collect();
            json!({ "workspace": name_of(active), "monitors": shown })
        }
        Kind::Mode => json!({ "mode": engine.mode() }),
    };
    if let (Value::Object(event), Value::Object(fields)) = (&mut event, fields) {
        event.extend(fields);
    }
    event
}

#[cfg(test)]
mod tests {
    use udspace_core::sim::{Sim, monitor};

    use super::*;

    const CONFIG: &str = "
[mode.main.binding]
alt-r = 'mode resize'

[mode.resize.binding]
esc = 'mode main'
";

    fn parsed(line: &str) -> Value {
        serde_json::from_str(line).expect("every line is JSON")
    }

    fn kinds_of(lines: &[String]) -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                parsed(line)["event"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn when_no_kind_is_named_then_every_kind_is_printed() {
        assert_eq!(parse::<&str>(&[]), Ok(KINDS.to_vec()));
    }

    #[test]
    fn when_kinds_are_named_then_only_those_are_printed_once_each() {
        assert_eq!(
            parse(&["mode", "focus", "mode"]),
            Ok(vec![Kind::Focus, Kind::Mode])
        );
    }

    #[test]
    fn when_a_kind_is_unknown_then_it_is_refused_with_the_kinds_there_are() {
        let problem = parse(&["focus", "windows"]).unwrap_err();
        assert!(problem.contains("'windows'"), "{problem}");
        assert!(problem.contains("focus, workspace and mode"), "{problem}");
    }

    #[test]
    fn when_a_subscriber_starts_then_it_gets_the_state_now_of_each_kind_it_asked_for() {
        let mut sim = Sim::single(CONFIG);
        sim.open("a");
        let now = Snapshot::of(&sim.engine);
        let lines = now.changes(None, &[Kind::Focus, Kind::Mode]);
        assert_eq!(kinds_of(&lines), ["focus", "mode"]);
        let focus = parsed(&lines[0]);
        assert_eq!(focus["version"], 1);
        assert_eq!(focus["window"]["title"], "a");
        assert_eq!(focus["window"]["id"], sim.focused());
        assert_eq!(focus["workspace"], "1");
        assert_eq!(parsed(&lines[1])["mode"], "main");
    }

    #[test]
    fn when_nothing_changed_then_nothing_is_printed() {
        let mut sim = Sim::single(CONFIG);
        sim.open("a");
        let before = Snapshot::of(&sim.engine);
        sim.command("workspace 1");
        let after = Snapshot::of(&sim.engine);
        assert_eq!(after.changes(Some(&before), &KINDS), Vec::<String>::new());
    }

    #[test]
    fn when_the_workspace_changes_then_workspace_and_focus_are_printed() {
        let mut sim = Sim::single(CONFIG);
        sim.open("a");
        let before = Snapshot::of(&sim.engine);
        sim.command("workspace 2");
        let after = Snapshot::of(&sim.engine);
        let lines = after.changes(Some(&before), &KINDS);
        assert_eq!(kinds_of(&lines), ["focus", "workspace"]);
        let focus = parsed(&lines[0]);
        assert_eq!(focus["window"], Value::Null);
        assert_eq!(focus["workspace"], "2");
        let workspace = parsed(&lines[1]);
        assert_eq!(workspace["workspace"], "2");
        assert_eq!(workspace["monitors"][0]["workspace"], "2");
    }

    #[test]
    fn when_only_some_kinds_are_asked_for_then_other_changes_are_left_out() {
        let mut sim = Sim::single(CONFIG);
        let before = Snapshot::of(&sim.engine);
        sim.command("workspace 2");
        sim.press("alt-r");
        let after = Snapshot::of(&sim.engine);
        let lines = after.changes(Some(&before), &[Kind::Mode]);
        assert_eq!(kinds_of(&lines), ["mode"]);
        assert_eq!(parsed(&lines[0])["mode"], "resize");
    }

    #[test]
    fn when_the_focus_moves_within_a_workspace_then_only_focus_is_printed() {
        let mut sim = Sim::single(CONFIG);
        sim.open("a");
        sim.open("b");
        let before = Snapshot::of(&sim.engine);
        sim.command("focus left");
        let after = Snapshot::of(&sim.engine);
        let lines = after.changes(Some(&before), &KINDS);
        assert_eq!(kinds_of(&lines), ["focus"]);
        assert_eq!(parsed(&lines[0])["window"]["title"], "a");
    }

    #[test]
    fn when_there_are_several_monitors_then_each_is_listed_left_to_right() {
        let sim = Sim::new(
            CONFIG,
            vec![
                monitor("right", 1200, 1200, 900),
                monitor("left", 0, 1200, 900),
            ],
        );
        let now = Snapshot::of(&sim.engine);
        let workspace = parsed(now.line(Kind::Workspace));
        let monitors = workspace["monitors"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(monitors.len(), 2);
        assert_eq!(monitors[0]["name"], "left");
        assert_eq!(monitors[1]["name"], "right");
        assert!(
            monitors
                .iter()
                .all(|monitor| monitor["workspace"].is_string())
        );
    }

    #[test]
    fn when_several_subscribe_then_each_gets_every_event_it_asked_for() {
        let mut sim = Sim::single(CONFIG);
        let mut subscribers = Subscribers::default();
        let all = subscribers.add(KINDS.to_vec());
        let modes = subscribers.add(vec![Kind::Mode]);
        subscribers.publish(Snapshot::of(&sim.engine));
        sim.press("alt-r");
        subscribers.publish(Snapshot::of(&sim.engine));
        subscribers.publish(Snapshot::of(&sim.engine));
        let all: Vec<String> = all.try_iter().map(|(line, _)| line).collect();
        let modes: Vec<String> = modes.try_iter().map(|(line, _)| line).collect();
        assert_eq!(kinds_of(&all), ["focus", "workspace", "mode", "mode"]);
        assert_eq!(kinds_of(&modes), ["mode", "mode"]);
    }

    #[test]
    fn when_a_subscriber_joins_late_then_it_gets_the_state_now_first() {
        let mut sim = Sim::single(CONFIG);
        let mut subscribers = Subscribers::default();
        let early = subscribers.add(vec![Kind::Mode]);
        subscribers.publish(Snapshot::of(&sim.engine));
        sim.press("alt-r");
        let late = subscribers.add(vec![Kind::Mode]);
        subscribers.publish(Snapshot::of(&sim.engine));
        let early: Vec<String> = early.try_iter().map(|(line, _)| line).collect();
        let late: Vec<String> = late.try_iter().map(|(line, _)| line).collect();
        assert_eq!(early.len(), 2);
        assert_eq!(late.len(), 1);
        assert_eq!(parsed(&late[0])["mode"], "resize");
    }

    #[test]
    fn when_a_subscriber_stops_reading_then_it_is_disconnected_and_others_go_on() {
        let mut sim = Sim::single(CONFIG);
        let mut subscribers = Subscribers::default();
        let stuck = subscribers.add(vec![Kind::Mode]);
        let reading = subscribers.add(vec![Kind::Mode]);
        let mut read = 0;
        for step in 0..=BACKLOG {
            sim.press(if step % 2 == 0 { "alt-r" } else { "esc" });
            subscribers.publish(Snapshot::of(&sim.engine));
            read += reading.try_iter().count();
        }
        assert_eq!(subscribers.len(), 1);
        assert_eq!(read, BACKLOG + 1);
        // What was sent before stays readable, then the stream ends.
        assert_eq!(stuck.try_iter().count(), BACKLOG);
        assert!(stuck.recv().is_err());
    }

    #[test]
    fn when_a_reader_goes_away_then_it_is_left_out() {
        let mut sim = Sim::single(CONFIG);
        let mut subscribers = Subscribers::default();
        drop(subscribers.add(KINDS.to_vec()));
        subscribers.publish(Snapshot::of(&sim.engine));
        assert!(subscribers.is_empty());
        sim.press("alt-r");
        subscribers.publish(Snapshot::of(&sim.engine));
        assert!(subscribers.is_empty());
    }

    #[test]
    fn when_udspace_ends_then_each_subscriber_gets_the_end_last_and_is_let_go() {
        let sim = Sim::single(CONFIG);
        let mut subscribers = Subscribers::default();
        let reading = subscribers.add(vec![Kind::Mode]);
        let gone = subscribers.add(vec![Kind::Mode]);
        subscribers.publish(Snapshot::of(&sim.engine));
        drop(gone);
        let all_written = subscribers.end();
        assert!(subscribers.is_empty());
        let lines: Vec<Line> = reading.try_iter().collect();
        assert_eq!(lines.len(), 2);
        let (last, written) = &lines[1];
        assert_eq!(last, END);
        assert_eq!(parsed(last)["event"], "end");
        assert_eq!(parsed(last)["version"], VERSION);
        // The stream ends after the last line.
        assert!(reading.recv().is_err());
        // Waiting goes on until the one who got the last line says it is written.
        assert!(
            all_written
                .try_recv()
                .is_err_and(|error| error == mpsc::TryRecvError::Empty)
        );
        if let Some(written) = written {
            written.send(()).expect("the end is awaited");
        }
        drop(lines);
        assert_eq!(all_written.recv(), Ok(()));
        assert!(all_written.recv().is_err());
    }

    #[test]
    fn every_line_is_one_line_of_json() {
        let mut sim = Sim::single(CONFIG);
        sim.open("a");
        let now = Snapshot::of(&sim.engine);
        for line in now.changes(None, &KINDS) {
            assert!(!line.contains('\n'));
            assert_eq!(parsed(&line)["version"], VERSION);
        }
    }
}
