//! Commands: what a key binding, a window rule or the command line asks UDSpace to do.
//!
//! [`COMMANDS`] is the single definition of every command. The parser, the help text and the
//! commands page of the docs all come from it.
//!
//! A command text may join several commands into a [`Chain`] with `&&`, `||` and `;`.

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
    /// When the command fails, which decides what `&&` and `||` run after it; `Never.` for a
    /// command that always succeeds.
    pub fails: &'static str,
    /// Section of the commands page.
    pub group: Group,
}

impl CommandSpec {
    /// The help text shown for `<command> --help`.
    #[must_use]
    pub fn help(&self) -> String {
        format!(
            "USAGE: {}\n\n{}\n\nFails: {}",
            self.usage, self.summary, self.fails
        )
    }
}

const fn spec(
    group: Group,
    name: &'static str,
    usage: &'static str,
    summary: &'static str,
    fails: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        usage,
        summary,
        fails,
        group,
    }
}

/// Every command of v1, in the order shown in the docs.
pub const COMMANDS: &[CommandSpec] = &[
    spec(
        Group::FocusAndMovement,
        "focus",
        "focus (left|down|up|right)",
        "Focus the nearest window in that direction. Floating windows count too: for the move, \
         each stands beside the tiled window under its centre, or the nearest one when the \
         centre is in a gap or off the tiles, in the direction pressed: to its right when the \
         centre is in its right half, to its left otherwise; below it when the centre is in its \
         lower half, above it otherwise. Along an accordion it stands at the accordion's start \
         or end instead.",
        "The focused window is in the fullscreen of the system, or no window or monitor is in \
         that direction.",
    ),
    spec(
        Group::FocusAndMovement,
        "move",
        "move (left|down|up|right)",
        "Move the focused window in that direction.",
        "No window is focused, the focused window floats, or it is at the edge of its workspace.",
    ),
    spec(
        Group::FocusAndMovement,
        "swap",
        "swap (left|down|up|right)",
        "Swap the focused window with its neighbour.",
        "No window is focused, the focused window floats, or no window is in that direction.",
    ),
    spec(
        Group::FocusAndMovement,
        "join-with",
        "join-with (left|down|up|right)",
        "Put the focused window and its neighbour in a new container.",
        "No window is focused, the focused window floats, or no window is in that direction.",
    ),
    spec(
        Group::FocusAndMovement,
        "split",
        "split (horizontal|vertical|opposite)",
        "Wrap the focused window in a new container with that orientation.",
        "No window is focused, the focused window floats, or `enable-normalization-flatten-containers` is true.",
    ),
    spec(
        Group::FocusAndMovement,
        "focus-monitor",
        "focus-monitor (left|down|up|right|next|prev)",
        "Focus another monitor.",
        "No monitor shows the focused workspace, or no monitor is there.",
    ),
    spec(
        Group::FocusAndMovement,
        "move-mouse",
        "move-mouse (monitor-lazy-center|monitor-force-center|window-lazy-center|window-force-center)",
        "Move the mouse pointer to the centre of the focused monitor or window. The lazy forms do nothing when the pointer is already inside it.",
        "No monitor shows the focused workspace, or a window form is used and no window is focused.",
    ),
    spec(
        Group::SizeAndLayout,
        "resize",
        "resize (smart|width|height) (+N|-N|N)",
        "Grow, shrink or set the size of the focused window, in pixels.",
        "No window is focused, the focused window floats, no monitor shows the focused workspace, or no neighbour can give or take space in that direction.",
    ),
    spec(
        Group::SizeAndLayout,
        "balance-sizes",
        "balance-sizes",
        "Give all windows in the workspace equal size.",
        "Never.",
    ),
    spec(
        Group::SizeAndLayout,
        "layout",
        "layout (tiles|accordion|horizontal|vertical|floating|tiling)...",
        "Set the layout. With several names, switch to the one after the current.",
        "No window is focused, a container layout is asked for a floating window on a \
         workspace with no tiled window, or the orientation of a nested container is fixed by \
         the config.",
    ),
    spec(
        Group::SizeAndLayout,
        "fullscreen",
        "fullscreen",
        "Toggle fullscreen for the focused window inside its workspace.",
        "No window is focused.",
    ),
    spec(
        Group::SizeAndLayout,
        "flatten-workspace-tree",
        "flatten-workspace-tree",
        "Reset the workspace to a single flat container.",
        "Never.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "workspace",
        "workspace <name>",
        "Switch to a workspace. On the focused workspace, switch between its windows in the full \
         screen of macOS and its other windows.",
        "Never.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "workspace-back-and-forth",
        "workspace-back-and-forth",
        "Switch to the previously focused workspace.",
        "No other workspace was focused before.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "move-node-to-workspace",
        "move-node-to-workspace <name>",
        "Send the focused window to a workspace.",
        "No window is focused.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "move-node-to-monitor",
        "move-node-to-monitor [--wrap-around] (left|down|up|right|next|prev)",
        "Send the focused window to another monitor.",
        "No window is focused, no monitor shows the focused workspace, or no monitor is there.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "move-workspace-to-monitor",
        "move-workspace-to-monitor [--wrap-around] (next|prev)",
        "Move the focused workspace to another monitor.",
        "No monitor shows the focused workspace, no monitor is there, or the config pins the workspace to another monitor.",
    ),
    spec(
        Group::WorkspacesAndMonitors,
        "summon-workspace",
        "summon-workspace <name>",
        "Bring a workspace to the focused monitor.",
        "No monitor shows the focused workspace, or the config pins the workspace to another monitor.",
    ),
    spec(
        Group::Windows,
        "close",
        "close",
        "Close the focused window, the way its close button does: the application may still ask about unsaved work.",
        "No window is focused.",
    ),
    spec(
        Group::Windows,
        "close-all-windows-but-current",
        "close-all-windows-but-current",
        "Close every other window in the workspace.",
        "No window is focused.",
    ),
    spec(
        Group::Itself,
        "mode",
        "mode <name>",
        "Activate a binding mode.",
        "The config has no mode with that name.",
    ),
    spec(
        Group::Itself,
        "reload-config",
        "reload-config",
        "Reload the config file. A file with problems is not loaded and the running config stays.",
        "Never: the file is read after the whole command text has run, and a file with problems is reported on its own.",
    ),
    spec(
        Group::Itself,
        "run-callback",
        "run-callback [--for-every-window] on-window-detected",
        "Run the window rules again, for the focused window or for every window, and say how many \
         windows a rule changed.",
        "Without `--for-every-window`, no window is focused.",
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
    /// `&&`, `||` or `;` has no command on one of its sides.
    MissingCommand,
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

/// How a command of a [`Chain`] depends on the result of the text before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Connector {
    /// The first command, or one after `;`: it runs whatever happened before.
    Always,
    /// After `&&`: it runs only when the text before it succeeded.
    IfSucceeded,
    /// After `||`: it runs only when the text before it failed.
    IfFailed,
}

impl Connector {
    /// The operator as written, `;` for [`Connector::Always`].
    #[must_use]
    pub fn operator(self) -> &'static str {
        match self {
            Self::Always => ";",
            Self::IfSucceeded => "&&",
            Self::IfFailed => "||",
        }
    }
}

/// One command of a [`Chain`] with the operator written before it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link {
    /// When the command runs.
    pub connector: Connector,
    /// The command.
    pub command: Command,
}

/// Commands joined with `&&`, `||` and `;`, such as `focus right || focus-monitor right`.
///
/// `&&` and `||` have the same precedence and are read left to right; `;` binds weaker than both.
/// That is the order of a shell: each command looks only at the result of the text before it,
/// and a command that is skipped leaves that result as it was. The result of the whole chain is
/// the result of the last command that ran. A chain with no command succeeds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Chain {
    links: Vec<Link>,
}

impl From<Command> for Chain {
    fn from(command: Command) -> Self {
        Self {
            links: vec![Link {
                connector: Connector::Always,
                command,
            }],
        }
    }
}

impl Chain {
    /// Reads a command text such as `focus right || focus-monitor right`.
    ///
    /// # Errors
    ///
    /// Returns the first problem: a command that cannot be read, or an operator with no command
    /// before or after it.
    pub fn parse(text: &str) -> Result<Self, CommandError> {
        let mut links = Vec::new();
        let mut connector = Connector::Always;
        let mut operator: Option<&str> = None;
        let mut rest = text;
        loop {
            let next = [
                ("&&", Connector::IfSucceeded),
                ("||", Connector::IfFailed),
                (";", Connector::Always),
            ]
            .into_iter()
            .filter_map(|(written, after)| rest.find(written).map(|at| (at, written, after)))
            .min_by_key(|(at, ..)| *at);
            let piece = next.map_or(rest, |(at, ..)| &rest[..at]);
            if piece.trim().is_empty() {
                let message = match (operator, next) {
                    (_, Some((_, written, _))) => format!("`{written}` needs a command before it"),
                    (Some(written), None) => format!("`{written}` needs a command after it"),
                    (None, None) => "a command is missing".to_owned(),
                };
                let kind = if operator.is_none() && next.is_none() {
                    CommandErrorKind::Empty
                } else {
                    CommandErrorKind::MissingCommand
                };
                return error(kind, message);
            }
            links.push(Link {
                connector,
                command: Command::parse(piece)?,
            });
            let Some((at, written, after)) = next else {
                return Ok(Self { links });
            };
            rest = &rest[at + written.len()..];
            operator = Some(written);
            connector = after;
        }
    }

    /// Runs the chains one after the other, as if they were joined with `;`. This is what a list
    /// of commands in the config means.
    #[must_use]
    pub fn sequence(chains: impl IntoIterator<Item = Self>) -> Self {
        let mut links = Vec::new();
        for chain in chains {
            let start = links.len();
            links.extend(chain.links);
            if let Some(first) = links.get_mut(start) {
                first.connector = Connector::Always;
            }
        }
        Self { links }
    }

    /// The commands with the operators before them, in the order written.
    #[must_use]
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The commands, in the order written, whether they would run or not.
    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.links.iter().map(|link| &link.command)
    }

    /// Whether the chain holds no command.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// The command, when the chain is exactly one command.
    #[must_use]
    pub fn single(&self) -> Option<&Command> {
        match self.links.as_slice() {
            [link] => Some(&link.command),
            _ => None,
        }
    }

    /// Runs the chain: calls `run` for each command that the results so far let run, and
    /// returns the result of the whole chain.
    ///
    /// `run` is also told whether a failure of that command would be handled, because a later
    /// `||` before the next `;` runs on it. A failure that is not handled is the one to tell the
    /// user about.
    ///
    /// # Errors
    ///
    /// Returns the failure of the last command that ran, when it failed.
    pub fn run<E>(&self, mut run: impl FnMut(&Command, bool) -> Result<(), E>) -> Result<(), E> {
        let mut result = Ok(());
        for (index, link) in self.links.iter().enumerate() {
            let runs = match link.connector {
                Connector::Always => true,
                Connector::IfSucceeded => result.is_ok(),
                Connector::IfFailed => result.is_err(),
            };
            if !runs {
                continue;
            }
            let handled = self.links[index + 1..]
                .iter()
                .take_while(|later| later.connector != Connector::Always)
                .any(|later| later.connector == Connector::IfFailed);
            result = run(&link.command, handled);
        }
        result
    }
}

impl fmt::Display for Chain {
    /// Writes the chain as text that [`Chain::parse`] reads back to the same chain.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, link) in self.links.iter().enumerate() {
            if index > 0 {
                write!(f, " {} ", link.connector.operator())?;
            }
            write!(f, "{}", link.command)?;
        }
        Ok(())
    }
}
