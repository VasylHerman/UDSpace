//! The layout as it is written to a file, so that a restart of UDSpace keeps it.
//!
//! Windows get new identifiers when UDSpace starts again, so a saved window also carries its
//! application and title. [`pair`] decides which window of now is which saved window.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The version of the format. A file of another version is not used.
pub const VERSION: u32 = 1;

/// Directory name under the state home.
pub const STATE_DIR: &str = "udspace";
/// File name inside [`STATE_DIR`].
pub const STATE_FILE: &str = "layout.json";

/// Resolves the path of the file from the two environment values that decide it.
///
/// `$XDG_STATE_HOME/udspace/layout.json` wins when `xdg_state_home` is an absolute path;
/// otherwise the path is `$HOME/.local/state/udspace/layout.json`. Returns `None` when neither
/// value gives an absolute base directory.
#[must_use]
pub fn path(xdg_state_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    let absolute = |raw: &str| {
        let path = PathBuf::from(raw);
        path.is_absolute().then_some(path)
    };
    let base = xdg_state_home.and_then(absolute).or_else(|| {
        home.and_then(absolute)
            .map(|home| home.join(".local").join("state"))
    })?;
    Some(base.join(STATE_DIR).join(STATE_FILE))
}

/// Everything that is kept across a restart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// The version of the format: [`VERSION`].
    pub version: u32,
    /// The name of the focused workspace.
    pub focused: String,
    /// The workspaces that hold windows or are shown.
    pub workspaces: Vec<Workspace>,
}

/// One workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    /// Its name.
    pub name: String,
    /// The monitor it belongs to, if one is known.
    pub monitor: Option<String>,
    /// Whether that monitor shows it.
    pub shown: bool,
    /// The tiled windows. Always a container.
    pub root: Node,
    /// The floating windows.
    pub floating: Vec<Window>,
}

/// A node of the tiling tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Node {
    /// A container with its children in order.
    Container {
        /// `tiles` or `accordion`.
        layout: String,
        /// `horizontal` or `vertical`.
        orientation: String,
        /// The share of its parent it takes, relative to its siblings.
        weight: f64,
        /// What it holds.
        children: Vec<Node>,
    },
    /// A window.
    Window {
        /// The share of its parent it takes, relative to its siblings.
        weight: f64,
        /// Which window.
        window: Window,
    },
}

/// What is known about a window that can find it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    /// The identifier the backend gave it.
    pub id: String,
    /// The identifier of its application.
    pub app: String,
    /// Its title.
    pub title: String,
    /// Whether it is in the fullscreen of the system, on a desktop of its own. It tells two
    /// windows of one application apart that have the same title.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fullscreen: bool,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the signature serde asks for"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

impl Saved {
    /// Reads what [`Saved::to_text`] wrote.
    ///
    /// # Errors
    ///
    /// Returns a sentence for the log when the text is not a saved layout of this version.
    pub fn parse(text: &str) -> Result<Self, String> {
        let saved: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        if saved.version != VERSION {
            return Err(format!(
                "it has version {} and this UDSpace reads version {VERSION}",
                saved.version
            ));
        }
        Ok(saved)
    }

    /// The text to write to the file.
    #[must_use]
    pub fn to_text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Every saved window, in a fixed order.
    #[must_use]
    pub fn windows(&self) -> Vec<&Window> {
        fn collect<'a>(node: &'a Node, into: &mut Vec<&'a Window>) {
            match node {
                Node::Window { window, .. } => into.push(window),
                Node::Container { children, .. } => {
                    for child in children {
                        collect(child, into);
                    }
                }
            }
        }
        let mut all = Vec::new();
        for workspace in &self.workspaces {
            collect(&workspace.root, &mut all);
            all.extend(&workspace.floating);
        }
        all
    }
}

/// Decides which window of now is which saved window. The answer maps the identifier of a
/// saved window to the identifier of the window that takes its place.
///
/// The closest match wins, and only windows of the same application match. The rounds, in
/// order: the same title and state (in the fullscreen of the system or not), the same
/// identifier first; the same title in the other state, the same identifier first; the same
/// identifier, the same state first; any window, the same state first, in order. So the state
/// tells apart two windows with one title, but never wins over a title: a window can enter or
/// leave the fullscreen while UDSpace is not running. The identifier counts for less than it
/// seems: it holds the order in which the windows of an application were found, which can
/// differ from one start to the next. A window takes the place of one saved window at most.
#[must_use]
pub fn pair(saved: &[&Window], now: &[Window]) -> BTreeMap<String, String> {
    type Same = fn(&Window, &Window) -> bool;
    let rounds: [Same; 8] = [
        |a, b| a.fullscreen == b.fullscreen && a.app == b.app && a.id == b.id && a.title == b.title,
        |a, b| a.fullscreen == b.fullscreen && a.app == b.app && a.title == b.title,
        |a, b| a.app == b.app && a.id == b.id && a.title == b.title,
        |a, b| a.app == b.app && a.title == b.title,
        |a, b| a.fullscreen == b.fullscreen && a.app == b.app && a.id == b.id,
        |a, b| a.app == b.app && a.id == b.id,
        |a, b| a.fullscreen == b.fullscreen && a.app == b.app,
        |a, b| a.app == b.app,
    ];
    let mut pairs = BTreeMap::new();
    let mut taken = vec![false; now.len()];
    for same in rounds {
        for old in saved {
            if pairs.contains_key(&old.id) {
                continue;
            }
            let found = now
                .iter()
                .enumerate()
                .find(|(index, new)| !taken[*index] && same(old, new));
            if let Some((index, new)) = found {
                taken[index] = true;
                pairs.insert(old.id.clone(), new.id.clone());
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: &str, app: &str, title: &str) -> Window {
        Window {
            id: id.to_owned(),
            app: app.to_owned(),
            title: title.to_owned(),
            fullscreen: false,
        }
    }

    fn fullscreen(id: &str, app: &str, title: &str) -> Window {
        Window {
            fullscreen: true,
            ..window(id, app, title)
        }
    }

    fn paired(saved: &[Window], now: &[Window]) -> Vec<(String, String)> {
        let saved: Vec<&Window> = saved.iter().collect();
        pair(&saved, now).into_iter().collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(old, new)| ((*old).to_owned(), (*new).to_owned()))
            .collect()
    }

    #[test]
    fn when_nothing_changed_then_every_window_is_itself() {
        let windows = [window("1.1", "editor", "a"), window("1.2", "editor", "b")];
        assert_eq!(
            paired(&windows, &windows),
            pairs(&[("1.1", "1.1"), ("1.2", "1.2")])
        );
    }

    #[test]
    fn when_two_windows_with_one_title_were_found_in_another_order_then_the_state_decides() {
        let saved = [
            fullscreen("1.1", "web", "Start"),
            window("1.2", "web", "Start"),
        ];
        let now = [
            window("1.1", "web", "Start"),
            fullscreen("1.2", "web", "Start"),
        ];
        assert_eq!(
            paired(&saved, &now),
            pairs(&[("1.1", "1.2"), ("1.2", "1.1")])
        );
    }

    #[test]
    fn when_a_window_left_fullscreen_meanwhile_then_it_is_still_matched() {
        let saved = [fullscreen("1.1", "web", "Start")];
        let now = [window("1.1", "web", "Start")];
        assert_eq!(paired(&saved, &now), pairs(&[("1.1", "1.1")]));
    }

    #[test]
    fn when_a_window_entered_fullscreen_meanwhile_then_it_keeps_its_place() {
        let saved = [window("1.1", "web", "Mail")];
        let now = [
            fullscreen("1.1", "web", "Mail"),
            window("1.2", "web", "Compose"),
        ];
        assert_eq!(paired(&saved, &now), pairs(&[("1.1", "1.1")]));
    }

    #[test]
    fn when_a_window_left_fullscreen_meanwhile_then_the_title_wins_over_the_state() {
        let saved = [
            fullscreen("1.1", "web", "Mail"),
            window("1.2", "web", "Compose"),
        ];
        // The window that showed Compose was closed.
        let now = [window("1.1", "web", "Mail")];
        assert_eq!(paired(&saved, &now), pairs(&[("1.1", "1.1")]));
    }

    #[test]
    fn when_a_layout_was_saved_without_the_state_then_it_still_reads() {
        let window: Window =
            serde_json::from_str(r#"{"id":"1.1","app":"web","title":"Start"}"#).unwrap();
        assert!(!window.fullscreen);
    }

    #[test]
    fn when_identifiers_are_new_then_application_and_title_decide() {
        let saved = [window("1.1", "editor", "a"), window("1.2", "editor", "b")];
        let now = [window("9.1", "editor", "b"), window("9.2", "editor", "a")];
        assert_eq!(
            paired(&saved, &now),
            pairs(&[("1.1", "9.2"), ("1.2", "9.1")])
        );
    }

    #[test]
    fn when_identifiers_were_dealt_again_then_the_title_wins_over_the_identifier() {
        let saved = [window("1.1", "editor", "a"), window("1.2", "editor", "b")];
        let now = [window("1.1", "editor", "b"), window("1.2", "editor", "a")];
        assert_eq!(
            paired(&saved, &now),
            pairs(&[("1.1", "1.2"), ("1.2", "1.1")])
        );
    }

    #[test]
    fn when_a_title_changed_then_the_identifier_decides() {
        let saved = [window("1.1", "editor", "a"), window("1.2", "editor", "b")];
        let now = [window("1.2", "editor", "b2"), window("1.1", "editor", "a2")];
        assert_eq!(
            paired(&saved, &now),
            pairs(&[("1.1", "1.1"), ("1.2", "1.2")])
        );
    }

    #[test]
    fn when_only_the_application_is_the_same_then_windows_are_taken_in_order() {
        let saved = [window("1.1", "editor", "a"), window("1.2", "editor", "b")];
        let now = [window("9.5", "editor", "x"), window("9.6", "editor", "y")];
        assert_eq!(
            paired(&saved, &now),
            pairs(&[("1.1", "9.5"), ("1.2", "9.6")])
        );
    }

    #[test]
    fn when_the_application_differs_then_there_is_no_match() {
        let saved = [window("1.1", "editor", "a")];
        let now = [window("1.1", "browser", "a")];
        assert_eq!(paired(&saved, &now), pairs(&[]));
    }

    #[test]
    fn when_there_are_fewer_windows_now_then_each_is_used_once() {
        let saved = [window("1.1", "editor", "a"), window("1.2", "editor", "a")];
        let now = [window("9.1", "editor", "a")];
        assert_eq!(paired(&saved, &now), pairs(&[("1.1", "9.1")]));
    }

    #[test]
    fn when_a_layout_is_written_and_read_then_it_is_the_same() {
        let saved = Saved {
            version: VERSION,
            focused: "2".to_owned(),
            workspaces: vec![Workspace {
                name: "2".to_owned(),
                monitor: Some("left".to_owned()),
                shown: true,
                root: Node::Container {
                    layout: "tiles".to_owned(),
                    orientation: "horizontal".to_owned(),
                    weight: 1.0,
                    children: vec![Node::Window {
                        weight: 0.5,
                        window: window("1.1", "editor", "a"),
                    }],
                },
                floating: vec![window("2.1", "calc", "Calculator")],
            }],
        };
        assert_eq!(Saved::parse(&saved.to_text()), Ok(saved.clone()));
        assert_eq!(saved.windows().len(), 2);
    }

    #[test]
    fn when_the_file_is_damaged_then_it_is_refused_with_a_reason() {
        assert!(Saved::parse("{ not json").is_err());
        assert!(Saved::parse("{}").is_err());
    }

    #[test]
    fn when_the_file_has_another_version_then_it_is_refused() {
        let text = r#"{"version": 99, "focused": "1", "workspaces": []}"#;
        let problem = Saved::parse(text).unwrap_err();
        assert!(problem.contains("version 99"), "{problem}");
    }

    #[test]
    fn when_the_state_home_is_set_then_the_file_is_there() {
        assert_eq!(
            path(Some("/state"), Some("/Users/me")),
            Some(PathBuf::from("/state/udspace/layout.json"))
        );
        assert_eq!(
            path(None, Some("/Users/me")),
            Some(PathBuf::from("/Users/me/.local/state/udspace/layout.json"))
        );
        assert_eq!(path(Some("relative"), None), None);
    }
}
