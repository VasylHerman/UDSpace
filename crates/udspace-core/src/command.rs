//! Commands: what a key binding, a window rule or the command line asks UDSpace to do.
//!
//! [`COMMANDS`] is the single definition of every command. The parser, the help text and the
//! commands page of the docs all come from it.

use std::fmt;

/// Section of the commands page that a command belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Moving focus and windows.
    FocusAndMovement,
    /// Sizes and layouts.
    SizeAndLayout,
    /// Workspaces and monitors.
    WorkspacesAndMonitors,
    /// Closing windows.
    Windows,
    /// Modes, config and rules.
    Itself,
}

/// The definition of one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    /// First word of the command.
    pub name: &'static str,
    /// The command with its arguments, as shown in help and docs.
    pub usage: &'static str,
    /// One sentence saying what the command does.
    pub summary: &'static str,
    /// Section of the commands page.
    pub group: Group,
}

impl CommandSpec {
    /// The help text shown for `<command> --help`.
    #[must_use]
    pub fn help(&self) -> String {
        format!("USAGE: {}\n\n{}", self.usage, self.summary)
    }
}

const fn spec(
    group: Group,
    name: &'static str,
    usage: &'static str,
    summary: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        usage,
        summary,
        group,
    }
}

/// Every command of v1, in the order shown in the docs.
pub const COMMANDS: &[CommandSpec] = &[
    spec(
        Group::FocusAndMovement,
        "focus",
        "focus (left|down|up|right)",
        "Focus the nearest window in that direction.",
    ),
    spec(
        Group::FocusAndMovement,
        "move",
        "move (left|down|up|right)",
        "Move the focused window in that direction.",
    ),
    spec(
        Group::FocusAndMovement,
        "swap",
        "swap (left|down|up|right)",
        "Swap the focused window with its neighbour.",
    ),
    spec(
        Group::FocusAndMovement,
        "join-with",
        "join-with (left|down|up|right)",
        "Put the focused window and its neighbour in a new container.",
    ),
    spec(
        Group::FocusAndMovement,
        "split",
        "split (horizontal|vertical|opposite)",
        "Wrap the focused window in a new container with that orientation.",
    ),
    spec(
        Group::FocusAndMovement,
        "focus-monitor",
        "focus-monitor (left|down|up|right|next|prev)",
        "Focus another monitor.",
    ),
    spec(
        Group::FocusAndMovement,
        "move-mouse",
        "move-mouse (monitor-lazy-center|monitor-force-center|window-lazy-center|window-force-center)",
        "Move the mouse pointer to the centre of the focused monitor or window. The lazy forms do nothing when the pointer is already inside it.",
    ),
    spec(
        Group::SizeAndLayout,
        "resize",
        "resize (smart|width|height) (+N|-N|N)",
        "Grow, shrink or set the size of the focused window, in pixels.",
    ),
    spec(
        Group::SizeAndLayout,
        "balance-sizes",
        "balance-sizes",
        "Give all windows in the workspace equal size.",
    ),
    spec(
        Group::SizeAndLayout,
        "layout",
        "layout (tiles|accordion|horizontal|vertical|floating|tiling)...",
        "Set the layout. With several names, switch to the one after the current.",
    ),
    spec(
        Group::SizeAndLayout,
        "fullscreen",
        "fullscreen",
        "Toggle fullscreen for the focused window inside its workspace.",
    ),
    spec(
        Group::SizeAndLayout,
        "flatten-workspace-tree",
        "flatten-workspace-tree",
        "Reset the workspace to a single flat container.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "workspace",
        "workspace <name>",
        "Switch to a workspace.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "workspace-back-and-forth",
        "workspace-back-and-forth",
        "Switch to the previously focused workspace.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "move-node-to-workspace",
        "move-node-to-workspace <name>",
        "Send the focused window to a workspace.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "move-node-to-monitor",
        "move-node-to-monitor [--wrap-around] (left|down|up|right|next|prev)",
        "Send the focused window to another monitor.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "move-workspace-to-monitor",
        "move-workspace-to-monitor [--wrap-around] (next|prev)",
        "Move the focused workspace to another monitor.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "summon-workspace",
        "summon-workspace <name>",
        "Bring a workspace to the focused monitor.",
    ),
    spec(
        Group::Windows,
        "close",
        "close",
        "Close the focused window, the way its close button does: the application may still ask about unsaved work.",
    ),
    spec(
        Group::Windows,
        "close-all-windows-but-current",
        "close-all-windows-but-current",
        "Close every other window in the workspace.",
    ),
    spec(
        Group::Itself,
        "mode",
        "mode <name>",
        "Activate a binding mode.",
    ),
    spec(
        Group::Itself,
        "reload-config",
        "reload-config",
        "Reload the config file. A file with problems is not loaded and the running config stays.",
    ),
    spec(
        Group::Itself,
        "run-callback",
        "run-callback [--for-every-window] on-window-detected",
        "Run the window rules again, for the focused window or for every window, and say how many \
         windows a rule changed.",
    ),
];

/// The definition of the command with this name.
#[must_use]
pub fn spec_of(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.name == name)
}

/// One of the four directions on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Towards the left edge.
    Left,
    /// Towards the bottom edge.
    Down,
    /// Towards the top edge.
    Up,
    /// Towards the right edge.
    Right,
}

/// Orientation asked for by `split`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SplitOrientation {
    /// Children left to right.
    Horizontal,
    /// Children top to bottom.
    Vertical,
    /// The opposite of the parent container.
    Opposite,
}

/// The next or previous item of a cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cycle {
    /// The next one.
    Next,
    /// The previous one.
    Prev,
}

/// Which monitor a command refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MonitorTarget {
    /// The nearest monitor in a direction.
    Direction(Direction),
    /// The next or previous monitor in order.
    Cycle(Cycle),
}

/// Where `move-mouse` puts the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseTarget {
    /// Centre of the focused monitor, unless the pointer is already on it.
    MonitorLazyCenter,
    /// Centre of the focused monitor.
    MonitorForceCenter,
    /// Centre of the focused window, unless the pointer is already over it.
    WindowLazyCenter,
    /// Centre of the focused window.
    WindowForceCenter,
}

/// Which size `resize` changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResizeDimension {
    /// The size along the orientation of the parent container.
    Smart,
    /// The width.
    Width,
    /// The height.
    Height,
}

/// How `resize` changes a size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResizeAmount {
    /// Grow by this much.
    Add(u32),
    /// Shrink by this much.
    Subtract(u32),
    /// Set to exactly this.
    Set(u32),
}

/// A name accepted by `layout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayoutName {
    /// Side by side.
    Tiles,
    /// Stacked, with the neighbours peeking out.
    Accordion,
    /// Children left to right.
    Horizontal,
    /// Children top to bottom.
    Vertical,
    /// The window floats above the tiled ones.
    Floating,
    /// The window is tiled.
    Tiling,
}

/// A parsed command.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Command {
    /// `focus`
    Focus(Direction),
    /// `move`
    Move(Direction),
    /// `swap`
    Swap(Direction),
    /// `join-with`
    JoinWith(Direction),
    /// `split`
    Split(SplitOrientation),
    /// `focus-monitor`
    FocusMonitor(MonitorTarget),
    /// `move-mouse`
    MoveMouse(MouseTarget),
    /// `resize`
    Resize(ResizeDimension, ResizeAmount),
    /// `balance-sizes`
    BalanceSizes,
    /// `layout`, with at least one name
    Layout(Vec<LayoutName>),
    /// `fullscreen`
    Fullscreen,
    /// `flatten-workspace-tree`
    FlattenWorkspaceTree,
    /// `workspace`
    Workspace(String),
    /// `workspace-back-and-forth`
    WorkspaceBackAndForth,
    /// `move-node-to-workspace`
    MoveNodeToWorkspace(String),
    /// `move-node-to-monitor`
    MoveNodeToMonitor {
        /// Continue from the last monitor to the first.
        wrap_around: bool,
        /// The monitor that receives the window.
        target: MonitorTarget,
    },
    /// `move-workspace-to-monitor`
    MoveWorkspaceToMonitor {
        /// Continue from the last monitor to the first.
        wrap_around: bool,
        /// The monitor that receives the workspace.
        target: Cycle,
    },
    /// `summon-workspace`
    SummonWorkspace(String),
    /// `close`
    Close,
    /// `close-all-windows-but-current`
    CloseAllWindowsButCurrent,
    /// `mode`
    Mode(String),
    /// `reload-config`
    ReloadConfig,
    /// `run-callback on-window-detected`
    RunWindowRules {
        /// Apply the rules to every window, not only the focused one.
        for_every_window: bool,
    },
}

/// What is wrong with a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandErrorKind {
    /// The text holds no command.
    Empty,
    /// The first word is not a command.
    UnknownCommand,
    /// A `--flag` the command does not have.
    UnknownFlag,
    /// An argument the command needs is not there.
    MissingArgument,
    /// An argument has a value the command does not accept.
    InvalidArgument,
    /// More arguments than the command takes.
    UnexpectedArgument,
}

/// Why a command could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    /// What is wrong.
    pub kind: CommandErrorKind,
    /// The explanation shown to the user.
    pub message: String,
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

fn error<T>(kind: CommandErrorKind, message: String) -> Result<T, CommandError> {
    Err(CommandError { kind, message })
}

/// The words of a command after its name, split into flags and arguments.
struct Words<'a> {
    spec: &'static CommandSpec,
    flags: Vec<&'a str>,
    arguments: std::vec::IntoIter<&'a str>,
}

impl<'a> Words<'a> {
    /// Takes a flag, saying whether it was written.
    fn flag(&mut self, flag: &str) -> bool {
        let before = self.flags.len();
        self.flags.retain(|written| *written != flag);
        self.flags.len() != before
    }

    /// Takes the next argument, which the usage calls `what`.
    fn next(&mut self, what: &str) -> Result<&'a str, CommandError> {
        if let Some(argument) = self.arguments.next() {
            Ok(argument)
        } else {
            let CommandSpec { name, usage, .. } = self.spec;
            error(
                CommandErrorKind::MissingArgument,
                format!("`{name}` needs {what}: {usage}"),
            )
        }
    }

    /// Takes the next argument, which must be one of the words in `choices`.
    fn choice<T: Copy>(&mut self, what: &str, choices: &[(&str, T)]) -> Result<T, CommandError> {
        let argument = self.next(what)?;
        self.pick(argument, what, choices)
    }

    fn pick<T: Copy>(
        &self,
        argument: &str,
        what: &str,
        choices: &[(&str, T)],
    ) -> Result<T, CommandError> {
        if let Some((_, value)) = choices.iter().find(|(word, _)| *word == argument) {
            return Ok(*value);
        }
        let CommandSpec { name, usage, .. } = self.spec;
        error(
            CommandErrorKind::InvalidArgument,
            format!("`{name}`: `{argument}` is not {what}: {usage}"),
        )
    }

    /// Checks that nothing is left over.
    fn finish(mut self) -> Result<(), CommandError> {
        let name = self.spec.name;
        if let Some(flag) = self.flags.first() {
            return error(
                CommandErrorKind::UnknownFlag,
                format!("`{name}`: unknown flag `{flag}`: {}", self.spec.usage),
            );
        }
        if let Some(argument) = self.arguments.next() {
            return error(
                CommandErrorKind::UnexpectedArgument,
                format!(
                    "`{name}`: unexpected argument `{argument}`: {}",
                    self.spec.usage
                ),
            );
        }
        Ok(())
    }
}

const DIRECTION_CHOICES: [(&str, Direction); 4] = [
    ("left", Direction::Left),
    ("down", Direction::Down),
    ("up", Direction::Up),
    ("right", Direction::Right),
];

const CYCLE_CHOICES: [(&str, Cycle); 2] = [("next", Cycle::Next), ("prev", Cycle::Prev)];

const MONITOR_CHOICES: [(&str, MonitorTarget); 6] = [
    ("left", MonitorTarget::Direction(Direction::Left)),
    ("down", MonitorTarget::Direction(Direction::Down)),
    ("up", MonitorTarget::Direction(Direction::Up)),
    ("right", MonitorTarget::Direction(Direction::Right)),
    ("next", MonitorTarget::Cycle(Cycle::Next)),
    ("prev", MonitorTarget::Cycle(Cycle::Prev)),
];

const SPLIT_CHOICES: [(&str, SplitOrientation); 3] = [
    ("horizontal", SplitOrientation::Horizontal),
    ("vertical", SplitOrientation::Vertical),
    ("opposite", SplitOrientation::Opposite),
];

const MOUSE_CHOICES: [(&str, MouseTarget); 4] = [
    ("monitor-lazy-center", MouseTarget::MonitorLazyCenter),
    ("monitor-force-center", MouseTarget::MonitorForceCenter),
    ("window-lazy-center", MouseTarget::WindowLazyCenter),
    ("window-force-center", MouseTarget::WindowForceCenter),
];

const DIMENSION_CHOICES: [(&str, ResizeDimension); 3] = [
    ("smart", ResizeDimension::Smart),
    ("width", ResizeDimension::Width),
    ("height", ResizeDimension::Height),
];

const LAYOUT_CHOICES: [(&str, LayoutName); 6] = [
    ("tiles", LayoutName::Tiles),
    ("accordion", LayoutName::Accordion),
    ("horizontal", LayoutName::Horizontal),
    ("vertical", LayoutName::Vertical),
    ("floating", LayoutName::Floating),
    ("tiling", LayoutName::Tiling),
];

fn word_of<T: Copy + PartialEq>(choices: &[(&'static str, T)], value: T) -> &'static str {
    choices
        .iter()
        .find(|(_, known)| *known == value)
        .map_or("", |(word, _)| word)
}

impl Command {
    /// Reads a command from text such as `move-node-to-workspace 3`.
    ///
    /// # Errors
    ///
    /// Returns what is wrong, with the usage of the command when the command itself is known.
    pub fn parse(text: &str) -> Result<Self, CommandError> {
        let mut words = text.split_whitespace();
        let Some(name) = words.next() else {
            return error(CommandErrorKind::Empty, "a command is missing".to_owned());
        };
        let Some(spec) = spec_of(name) else {
            return error(
                CommandErrorKind::UnknownCommand,
                format!("unknown command `{name}`"),
            );
        };
        let (flags, arguments): (Vec<&str>, Vec<&str>) =
            words.partition(|word| word.starts_with("--"));
        let mut words = Words {
            spec,
            flags,
            arguments: arguments.into_iter(),
        };
        let command = Self::read(name, &mut words)?;
        words.finish()?;
        Ok(command)
    }

    fn read(name: &str, words: &mut Words<'_>) -> Result<Self, CommandError> {
        let direction = "a direction";
        Ok(match name {
            "focus" => Self::Focus(words.choice(direction, &DIRECTION_CHOICES)?),
            "move" => Self::Move(words.choice(direction, &DIRECTION_CHOICES)?),
            "swap" => Self::Swap(words.choice(direction, &DIRECTION_CHOICES)?),
            "join-with" => Self::JoinWith(words.choice(direction, &DIRECTION_CHOICES)?),
            "split" => Self::Split(words.choice("an orientation", &SPLIT_CHOICES)?),
            "focus-monitor" => Self::FocusMonitor(words.choice("a monitor", &MONITOR_CHOICES)?),
            "move-mouse" => Self::MoveMouse(words.choice("a target", &MOUSE_CHOICES)?),
            "resize" => {
                let dimension = words.choice("a dimension", &DIMENSION_CHOICES)?;
                Self::Resize(dimension, resize_amount(words)?)
            }
            "balance-sizes" => Self::BalanceSizes,
            "layout" => {
                let what = "a layout name";
                let mut names = vec![words.choice(what, &LAYOUT_CHOICES)?];
                while let Some(argument) = words.arguments.next() {
                    names.push(words.pick(argument, what, &LAYOUT_CHOICES)?);
                }
                Self::Layout(names)
            }
            "fullscreen" => Self::Fullscreen,
            "flatten-workspace-tree" => Self::FlattenWorkspaceTree,
            "workspace" => Self::Workspace(words.next("a workspace name")?.to_owned()),
            "workspace-back-and-forth" => Self::WorkspaceBackAndForth,
            "move-node-to-workspace" => {
                Self::MoveNodeToWorkspace(words.next("a workspace name")?.to_owned())
            }
            "move-node-to-monitor" => Self::MoveNodeToMonitor {
                wrap_around: words.flag("--wrap-around"),
                target: words.choice("a monitor", &MONITOR_CHOICES)?,
            },
            "move-workspace-to-monitor" => Self::MoveWorkspaceToMonitor {
                wrap_around: words.flag("--wrap-around"),
                target: words.choice("next or prev", &CYCLE_CHOICES)?,
            },
            "summon-workspace" => Self::SummonWorkspace(words.next("a workspace name")?.to_owned()),
            "close" => Self::Close,
            "close-all-windows-but-current" => Self::CloseAllWindowsButCurrent,
            "mode" => Self::Mode(words.next("a mode name")?.to_owned()),
            "reload-config" => Self::ReloadConfig,
            "run-callback" => {
                let for_every_window = words.flag("--for-every-window");
                words.choice("a callback", &[("on-window-detected", ())])?;
                Self::RunWindowRules { for_every_window }
            }
            // `spec_of` accepted the name, so every command of `COMMANDS` must be read above.
            // A test checks that; this arm keeps a missed one from becoming a panic.
            _ => {
                return error(
                    CommandErrorKind::UnknownCommand,
                    format!("unknown command `{name}`"),
                );
            }
        })
    }

    /// The first word of this command.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Focus(_) => "focus",
            Self::Move(_) => "move",
            Self::Swap(_) => "swap",
            Self::JoinWith(_) => "join-with",
            Self::Split(_) => "split",
            Self::FocusMonitor(_) => "focus-monitor",
            Self::MoveMouse(_) => "move-mouse",
            Self::Resize(..) => "resize",
            Self::BalanceSizes => "balance-sizes",
            Self::Layout(_) => "layout",
            Self::Fullscreen => "fullscreen",
            Self::FlattenWorkspaceTree => "flatten-workspace-tree",
            Self::Workspace(_) => "workspace",
            Self::WorkspaceBackAndForth => "workspace-back-and-forth",
            Self::MoveNodeToWorkspace(_) => "move-node-to-workspace",
            Self::MoveNodeToMonitor { .. } => "move-node-to-monitor",
            Self::MoveWorkspaceToMonitor { .. } => "move-workspace-to-monitor",
            Self::SummonWorkspace(_) => "summon-workspace",
            Self::Close => "close",
            Self::CloseAllWindowsButCurrent => "close-all-windows-but-current",
            Self::Mode(_) => "mode",
            Self::ReloadConfig => "reload-config",
            Self::RunWindowRules { .. } => "run-callback",
        }
    }
}

fn resize_amount(words: &mut Words<'_>) -> Result<ResizeAmount, CommandError> {
    let what = "a number of pixels";
    let argument = words.next(what)?;
    let (digits, make): (&str, fn(u32) -> ResizeAmount) =
        if let Some(digits) = argument.strip_prefix('+') {
            (digits, ResizeAmount::Add)
        } else if let Some(digits) = argument.strip_prefix('-') {
            (digits, ResizeAmount::Subtract)
        } else {
            (argument, ResizeAmount::Set)
        };
    if digits.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(pixels) = digits.parse()
    {
        return Ok(make(pixels));
    }
    let CommandSpec { name, usage, .. } = words.spec;
    error(
        CommandErrorKind::InvalidArgument,
        format!("`{name}`: `{argument}` is not {what}: {usage}"),
    )
}

fn monitor_word(target: MonitorTarget) -> &'static str {
    word_of(&MONITOR_CHOICES, target)
}

impl fmt::Display for Command {
    /// Writes the command as text that [`Command::parse`] reads back to the same command.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.name();
        match self {
            Self::Focus(direction)
            | Self::Move(direction)
            | Self::Swap(direction)
            | Self::JoinWith(direction) => {
                write!(f, "{name} {}", word_of(&DIRECTION_CHOICES, *direction))
            }
            Self::Split(orientation) => {
                write!(f, "{name} {}", word_of(&SPLIT_CHOICES, *orientation))
            }
            Self::FocusMonitor(target) => write!(f, "{name} {}", monitor_word(*target)),
            Self::MoveMouse(target) => write!(f, "{name} {}", word_of(&MOUSE_CHOICES, *target)),
            Self::Resize(dimension, amount) => {
                write!(f, "{name} {} ", word_of(&DIMENSION_CHOICES, *dimension))?;
                match amount {
                    ResizeAmount::Add(pixels) => write!(f, "+{pixels}"),
                    ResizeAmount::Subtract(pixels) => write!(f, "-{pixels}"),
                    ResizeAmount::Set(pixels) => write!(f, "{pixels}"),
                }
            }
            Self::Layout(names) => {
                f.write_str(name)?;
                names
                    .iter()
                    .try_for_each(|layout| write!(f, " {}", word_of(&LAYOUT_CHOICES, *layout)))
            }
            Self::Workspace(text)
            | Self::MoveNodeToWorkspace(text)
            | Self::SummonWorkspace(text)
            | Self::Mode(text) => write!(f, "{name} {text}"),
            Self::MoveNodeToMonitor {
                wrap_around,
                target,
            } => {
                let flag = if *wrap_around { " --wrap-around" } else { "" };
                write!(f, "{name}{flag} {}", monitor_word(*target))
            }
            Self::MoveWorkspaceToMonitor {
                wrap_around,
                target,
            } => {
                let flag = if *wrap_around { " --wrap-around" } else { "" };
                write!(f, "{name}{flag} {}", word_of(&CYCLE_CHOICES, *target))
            }
            Self::RunWindowRules { for_every_window } => {
                let flag = if *for_every_window {
                    " --for-every-window"
                } else {
                    ""
                };
                write!(f, "{name}{flag} on-window-detected")
            }
            Self::BalanceSizes
            | Self::Fullscreen
            | Self::FlattenWorkspaceTree
            | Self::WorkspaceBackAndForth
            | Self::Close
            | Self::CloseAllWindowsButCurrent
            | Self::ReloadConfig => f.write_str(name),
        }
    }
}
