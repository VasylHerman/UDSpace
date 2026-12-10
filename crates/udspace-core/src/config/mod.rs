//! The typed config and the parser that fills it from the text of a config file.
//!
//! Parsing is pure: it takes the text and returns either a [`Config`] or every problem found, each
//! with its line and column. Reading the file is the caller's job.
//!
//! Key combinations and commands are read by [`crate::keys`] and [`crate::command`]; a mistake in
//! either is a config problem like any other.

mod error;
mod parse;

pub use error::{ConfigError, ErrorKind};

use crate::command::Chain;
use crate::keys::KeyCombo;

/// The only config format version this build understands.
pub const CONFIG_VERSION: u32 = 2;

/// Name of the mode that is active after startup and always exists.
pub const MAIN_MODE: &str = "main";

const DEFAULT_CONFIG: &str = include_str!("default.toml");

/// Everything a config file can set.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent on/off setting of the config file"
)]
pub struct Config {
    /// Start UDSpace when the user logs in.
    pub start_at_login: bool,
    /// Give focus to the window under the pointer, without a click.
    pub focus_follows_mouse: bool,
    /// Confirm on screen, in a small panel, a reload of the config and a pause or resume.
    pub show_message_panel: bool,
    /// Commands run once UDSpace has started.
    pub after_startup_command: Chain,
    /// Layout of a new workspace.
    pub default_root_container_layout: Layout,
    /// Orientation of a new workspace.
    pub default_root_container_orientation: RootOrientation,
    /// How far the neighbours peek out in the accordion layout, in pixels.
    pub accordion_padding: u32,
    /// Remove containers that hold a single child.
    pub flatten_containers: bool,
    /// Give a nested container the opposite orientation of its parent.
    pub opposite_orientation_for_nested_containers: bool,
    /// Workspaces that exist even when empty, in the order written.
    pub persistent_workspaces: Vec<String>,
    /// Undo the system "hide application" action immediately.
    pub automatically_unhide_macos_hidden_apps: bool,
    /// Commands run when focus moves to another monitor.
    pub on_focused_monitor_changed: Chain,
    /// Commands run when the binding mode changes.
    pub on_mode_changed: Chain,
    /// Keyboard layout that key names refer to.
    pub key_mapping: KeyPreset,
    /// Space between windows and around them.
    pub gaps: Gaps,
    /// Binding modes, sorted by name, then the modes only the platform table adds. The
    /// [`MAIN_MODE`] mode is always present.
    pub modes: Vec<Mode>,
    /// Rules applied to a window when it is first seen, in the order written.
    pub window_rules: Vec<WindowRule>,
    /// Workspaces pinned to monitors, sorted by workspace name, then the pins only the platform
    /// table adds.
    pub workspace_monitors: Vec<WorkspaceMonitors>,
}

/// A system UDSpace runs on, as named by a `[platform.<name>]` table of the config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// macOS: `[platform.macos]`.
    MacOs,
    /// Linux: `[platform.linux]`.
    Linux,
}

impl Platform {
    /// Every platform, in the order they are documented.
    pub const ALL: [Self; 2] = [Self::MacOs, Self::Linux];

    /// The platform this build runs on. A build for a system other than Linux reads the macOS
    /// table, because macOS is the only other system UDSpace runs on.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::MacOs
        }
    }

    /// The name of the platform in the config, as in `[platform.linux]`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::MacOs => "macos",
            Self::Linux => "linux",
        }
    }
}

/// How a container arranges its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Side by side.
    Tiles,
    /// Stacked, with the neighbours peeking out.
    Accordion,
}

/// Orientation of a new workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootOrientation {
    /// Children are placed left to right.
    Horizontal,
    /// Children are placed top to bottom.
    Vertical,
    /// Horizontal on wide monitors, vertical on tall ones.
    Auto,
}

/// Keyboard layout that key names in bindings refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPreset {
    /// The QWERTY layout.
    Qwerty,
}

/// Space between windows and around them, in pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gaps {
    /// Between windows that sit side by side.
    pub inner_horizontal: Gap,
    /// Between windows that sit one above the other.
    pub inner_vertical: Gap,
    /// Between windows and the left edge of the monitor.
    pub outer_left: Gap,
    /// Between windows and the bottom edge of the monitor.
    pub outer_bottom: Gap,
    /// Between windows and the top edge of the monitor.
    pub outer_top: Gap,
    /// Between windows and the right edge of the monitor.
    pub outer_right: Gap,
}

/// One gap: a default size and sizes for particular monitors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gap {
    /// Sizes for particular monitors. The first matching monitor wins.
    pub per_monitor: Vec<(MonitorPattern, u32)>,
    /// Size on every other monitor.
    pub default: u32,
}

impl Gap {
    /// A gap that has the same size on every monitor.
    #[must_use]
    pub fn uniform(size: u32) -> Self {
        Self {
            per_monitor: Vec::new(),
            default: size,
        }
    }
}

/// A description that selects a monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorPattern {
    /// The main monitor.
    Main,
    /// The monitor that is not the main one, when there are exactly two.
    Secondary,
    /// The display built into the computer.
    BuiltIn,
    /// A monitor by position, counted from 1, left to right.
    Index(u32),
    /// A regular expression matched against the monitor name, as written in the config.
    Name(String),
}

impl MonitorPattern {
    /// Reads a monitor description. Returns `None` for an empty description.
    #[must_use]
    pub fn from_description(description: &str) -> Option<Self> {
        match description {
            "" => None,
            "main" => Some(Self::Main),
            "secondary" => Some(Self::Secondary),
            "built-in" => Some(Self::BuiltIn),
            other => Some(match other.parse::<u32>() {
                Ok(index) if index >= 1 => Self::Index(index),
                _ => Self::Name(other.to_owned()),
            }),
        }
    }
}

/// A binding mode: a named set of key bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mode {
    /// Name of the mode.
    pub name: String,
    /// Bindings, sorted by key as written, then the bindings only the platform table adds. A
    /// key combination appears once.
    pub bindings: Vec<Binding>,
}

/// One key binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The key combination as written, such as `alt-shift-h`.
    pub key: String,
    /// The key combination, read.
    pub combo: KeyCombo,
    /// Commands run when the key is pressed. A list in the config is joined with `;`.
    pub commands: Chain,
}

/// A rule applied to a window when it is first seen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowRule {
    /// Matches when the application identifier equals this value.
    pub app_id: Option<String>,
    /// Matches when the application name contains a match of this regular expression.
    pub app_name_regex: Option<String>,
    /// Matches when the window title contains a match of this regular expression.
    pub window_title_regex: Option<String>,
    /// Matches when the window appeared on this workspace.
    pub workspace: Option<String>,
    /// Matches only while UDSpace starts (`true`) or only afterwards (`false`).
    pub during_startup: Option<bool>,
    /// Keep checking later rules after this one matched.
    pub check_further_callbacks: bool,
    /// Commands run when the rule matches. A list in the config is joined with `;`.
    pub run: Chain,
}

/// A workspace pinned to monitors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMonitors {
    /// Name of the workspace.
    pub workspace: String,
    /// Monitors tried in order; the first one that is connected gets the workspace.
    pub monitors: Vec<MonitorPattern>,
}

impl Default for Config {
    /// The value of every setting that a config file leaves out, with an empty main mode.
    fn default() -> Self {
        Self {
            start_at_login: false,
            focus_follows_mouse: false,
            show_message_panel: true,
            after_startup_command: Chain::default(),
            default_root_container_layout: Layout::Tiles,
            default_root_container_orientation: RootOrientation::Auto,
            accordion_padding: 30,
            flatten_containers: true,
            opposite_orientation_for_nested_containers: true,
            persistent_workspaces: Vec::new(),
            automatically_unhide_macos_hidden_apps: false,
            on_focused_monitor_changed: Chain::default(),
            on_mode_changed: Chain::default(),
            key_mapping: KeyPreset::Qwerty,
            gaps: Gaps::default(),
            modes: vec![Mode {
                name: MAIN_MODE.to_owned(),
                bindings: Vec::new(),
            }],
            window_rules: Vec::new(),
            workspace_monitors: Vec::new(),
        }
    }
}

impl Config {
    /// Reads a config from the text of a config file.
    ///
    /// # Errors
    ///
    /// Returns every problem found, in the order they appear in the file. When the file is not
    /// valid TOML only the syntax problems are returned, because nothing else can be trusted.
    pub fn parse(text: &str) -> Result<Self, Vec<ConfigError>> {
        Self::parse_for(text, Platform::current())
    }

    /// Reads a config as it applies on `platform`: the `[platform.<name>]` table of that platform
    /// is laid over the shared settings. The tables of other platforms are checked too, but not
    /// applied.
    ///
    /// # Errors
    ///
    /// As [`Config::parse`].
    pub fn parse_for(text: &str, platform: Platform) -> Result<Self, Vec<ConfigError>> {
        parse::parse(text, platform)
    }

    /// The config used when no config file exists.
    #[must_use]
    pub fn built_in() -> Self {
        // The built-in text is checked by a test, so a failure here cannot reach a release. If it
        // ever did, the defaults without bindings are still a working config.
        Self::parse(DEFAULT_CONFIG).unwrap_or_default()
    }

    /// The text of the config used when no config file exists.
    #[must_use]
    pub fn built_in_text() -> &'static str {
        DEFAULT_CONFIG
    }

    /// Replaces this config with the one in `text`.
    ///
    /// # Errors
    ///
    /// Returns every problem found. The config is then left exactly as it was.
    pub fn reload(&mut self, text: &str) -> Result<(), Vec<ConfigError>> {
        *self = Self::parse(text)?;
        Ok(())
    }

    /// The mode with this name.
    #[must_use]
    pub fn mode(&self, name: &str) -> Option<&Mode> {
        self.modes.iter().find(|mode| mode.name == name)
    }
}

impl Mode {
    /// The commands bound to a key combination.
    #[must_use]
    pub fn commands(&self, combo: KeyCombo) -> Option<&Chain> {
        self.bindings
            .iter()
            .find(|binding| binding.combo == combo)
            .map(|binding| &binding.commands)
    }
}
