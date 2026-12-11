//! What the UDSpace process and the shell extension say to each other.
//!
//! They talk over a Unix socket in the runtime directory of the user, in lines of JSON: one
//! message per line, and every message is one JSON object with one key that names it. The
//! extension connects and sends a [`FromShell::Hello`] first; UDSpace answers with its own
//! [`ToShell::Hello`], or with [`ToShell::Refuse`] and closes the connection when it does not
//! know the protocol number. The page `design.md` of the docs lists every message.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use udspace_core::layout::Rect;

/// The version of the protocol this build speaks.
pub const PROTOCOL: u32 = 4;

/// The longest line either side sends. A snapshot of hundreds of windows is far below it.
pub const LONGEST_LINE: usize = 4 << 20;

/// Where the socket of the extension is: `udspace/shell.sock` in the runtime directory of the
/// user, the value of `XDG_RUNTIME_DIR`. `None` without an absolute runtime directory.
#[must_use]
pub fn shell_socket_path(runtime_dir: Option<&str>) -> Option<PathBuf> {
    let dir = PathBuf::from(runtime_dir?);
    dir.is_absolute()
        .then(|| dir.join("udspace").join("shell.sock"))
}

/// A rectangle in logical pixels of the shell, with the origin at the top-left corner of the
/// whole desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

impl From<Rect> for Frame {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<Frame> for Rect {
    fn from(frame: Frame) -> Self {
        Rect::new(frame.x, frame.y, frame.width, frame.height)
    }
}

/// A monitor as the shell reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShellMonitor {
    /// The name of the connector, such as `DP-1`. It stays the same when the monitor is
    /// unplugged and plugged in again.
    pub id: String,
    /// The name shown to the user, such as the maker and model.
    pub name: String,
    /// The whole monitor.
    pub frame: Frame,
    /// The part windows may use: the frame without the top bar.
    pub usable: Frame,
    /// How many pixels of the monitor make one logical pixel, such as 2 on a display of high
    /// density.
    #[serde(default = "one")]
    pub scale: f64,
    /// Whether the shell treats it as the primary monitor.
    pub primary: bool,
    /// Whether it is the display built into the computer.
    pub built_in: bool,
}

/// The scale of a monitor that does not say.
fn one() -> f64 {
    1.0
}

/// What the user or the system did to a window. A window the extension minimized itself to
/// hide its workspace is reported as `normal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Shown, or hidden by the extension.
    #[default]
    Normal,
    /// Minimized by the user or by its application.
    Minimized,
    /// Maximized by the user or by its application.
    Maximized,
    /// In full screen.
    Fullscreen,
}

/// A window as the shell reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellWindow {
    /// The number the shell gives the window, written as a string. It stays the same while
    /// the window exists.
    pub id: String,
    /// The application identifier, such as `org.gnome.Nautilus`. Windows of X11 applications
    /// may have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    /// The window class of a window of an X11 application.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wm_class: Option<String>,
    /// The name of the application shown to the user.
    #[serde(default)]
    pub app_name: String,
    /// The title.
    #[serde(default)]
    pub title: String,
    /// The kind the shell gives the window, in lower case with underscores: `normal`,
    /// `dialog`, `modal_dialog`, `utility`, `popup_menu` and the others of the shell.
    pub kind: String,
    /// The window this one belongs to, such as the main window of a dialog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transient_for: Option<String>,
    /// Where the window is.
    pub frame: Frame,
    /// What the user or the system did to it.
    #[serde(default)]
    pub state: State,
}

/// A message from the extension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromShell {
    /// The first line of a connection.
    Hello {
        /// The protocol version of the extension.
        protocol: u32,
        /// The version of GNOME Shell.
        #[serde(default)]
        shell: String,
        /// The version of the extension.
        #[serde(default)]
        extension: String,
    },
    /// Everything the shell shows now: the answer to [`ToShell::SendSnapshot`].
    Snapshot {
        /// Every monitor.
        monitors: Vec<ShellMonitor>,
        /// Every window, of every kind.
        windows: Vec<ShellWindow>,
        /// The window with keyboard focus.
        #[serde(default)]
        focused: Option<String>,
    },
    /// A window opened.
    WindowOpened {
        /// The window.
        window: ShellWindow,
    },
    /// What the shell says about a window changed: its title, application or kind. The frame
    /// and the state are the ones reported last.
    WindowChanged {
        /// The window as it is now.
        window: ShellWindow,
    },
    /// A window closed.
    WindowClosed {
        /// Its number.
        window: String,
    },
    /// A window has a new frame and stopped changing: the frame it really took.
    WindowFrame {
        /// Its number.
        window: String,
        /// Where it is now.
        frame: Frame,
    },
    /// The user or the system changed what is true about a window.
    WindowState {
        /// Its number.
        window: String,
        /// What is true now.
        state: State,
    },
    /// A window got keyboard focus.
    WindowFocused {
        /// Its number.
        window: String,
    },
    /// Monitors were connected, disconnected or rearranged.
    MonitorsChanged {
        /// Every monitor now.
        monitors: Vec<ShellMonitor>,
    },
    /// A key combination of [`ToShell::BindKeys`] was pressed.
    KeyPressed {
        /// The combination, written as in [`ToShell::BindKeys`].
        keys: String,
    },
    /// The user took a window with the pointer, to move it or to pull one of its edges. Until
    /// [`FromShell::WindowReleased`] the window stays where the user puts it.
    WindowGrabbed {
        /// Its number.
        window: String,
    },
    /// The user let go of a window taken with the pointer.
    WindowReleased {
        /// Its number.
        window: String,
        /// Where the window is when it was let go.
        frame: Frame,
        /// Where the pointer was when it was let go: x.
        x: i32,
        /// Where the pointer was when it was let go: y.
        y: i32,
    },
    /// The pointer moved and came to rest, with no button held and nothing of the shell, such
    /// as a menu of the top bar or the overview, in front. Sent only while
    /// [`ToShell::FollowPointer`] asks for it.
    PointerRested {
        /// Where the pointer is: x.
        x: i32,
        /// Where the pointer is: y.
        y: i32,
        /// The topmost window shown at that place, of any kind, or none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<String>,
    },
    /// The user opened the menu of the top-bar icon: the messages in it are read.
    MenuOpened {},
    /// The user chose a line of the menu of the top-bar icon.
    MenuChosen {
        /// The action of the line, as [`ToShell::Status`] gave it.
        action: MenuAction,
    },
}

/// Something the user can choose in the menu of the top-bar icon. The extension sends it back
/// as it was given, without reading it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuAction {
    /// Show this workspace.
    Workspace {
        /// Its name.
        name: String,
    },
    /// Focus a window, showing its workspace.
    FocusWindow {
        /// Its number.
        window: String,
    },
    /// Resume (`true`) or pause (`false`) arranging windows.
    SetEnabled {
        /// Whether UDSpace arranges windows afterwards.
        enabled: bool,
    },
    /// Read the config file again.
    ReloadConfig {},
    /// Open the config file in a text editor.
    OpenConfig {},
    /// Open the documentation in a browser.
    OpenDocs {},
    /// Open the release notes of the running version in a browser.
    OpenReleaseNotes {},
    /// Open a new issue in a browser, filled in with what is needed to reproduce a problem.
    ReportProblem {},
    /// End UDSpace.
    Quit {},
}

/// A line of the menu of the top-bar icon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuEntry {
    /// A line between groups.
    Separator {},
    /// A line of text that cannot be chosen.
    Text {
        /// What it says.
        text: String,
    },
    /// A line that can be chosen.
    Item {
        /// What it says.
        title: String,
        /// What choosing it does.
        action: MenuAction,
        /// Whether it has a check mark.
        checked: bool,
    },
    /// A line that opens a menu of its own.
    Submenu {
        /// What it says.
        title: String,
        /// What choosing the line itself does, where the shell lets it be chosen.
        action: MenuAction,
        /// Whether it has a check mark.
        checked: bool,
        /// The lines of the menu it opens.
        entries: Vec<MenuEntry>,
    },
}

/// A message to the extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToShell {
    /// The answer to a hello whose protocol UDSpace knows.
    Hello {
        /// The protocol version of UDSpace.
        protocol: u32,
        /// The version of UDSpace.
        udspace: String,
    },
    /// The answer to a hello UDSpace cannot accept. The connection ends after it.
    Refuse {
        /// A sentence for the user, which the extension shows.
        reason: String,
    },
    /// Send a [`FromShell::Snapshot`]. Reports sent before the snapshot are not used.
    SendSnapshot {},
    /// The orders of one step of the core, carried out together: frames and shows first, then
    /// the focus asked for, then the hides. Focus the shell moves because of a hide is not
    /// reported. Each order is one of [`ToShell::is_order`].
    Orders {
        /// The orders, in the order the core gave them.
        orders: Vec<ToShell>,
    },
    /// Put a window at this frame: ask for the position and the size, then for the position
    /// alone, which a window that refuses the size ignores in the first call.
    SetFrame {
        /// Its number.
        window: String,
        /// Where it goes.
        frame: Frame,
    },
    /// Give a window keyboard focus.
    Focus {
        /// Its number.
        window: String,
    },
    /// Minimize a window without animation: its workspace is not shown.
    Hide {
        /// Its number.
        window: String,
    },
    /// Show a window that [`ToShell::Hide`] minimized.
    Show {
        /// Its number.
        window: String,
    },
    /// Ask a window to close.
    Close {
        /// Its number.
        window: String,
    },
    /// Move the pointer.
    MovePointer {
        /// Target x.
        x: i32,
        /// Target y.
        y: i32,
        /// Leave the pointer alone when it is already inside this frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unless_within: Option<Frame>,
    },
    /// Take exactly these key combinations and give back every other.
    BindKeys {
        /// Each combination as modifiers and a key joined by dashes, such as `alt-shift-h`.
        /// The modifiers are `ctrl`, `alt`, `shift` and `cmd`, which is the Super key.
        keys: Vec<String>,
    },
    /// Have a window in full screen on the monitor this frame belongs to.
    MoveFullscreen {
        /// Its number.
        window: String,
        /// The usable part of the monitor.
        to: Frame,
    },
    /// Report where the pointer comes to rest with [`FromShell::PointerRested`], or stop: the
    /// setting `focus-follows-mouse` is on or off.
    FollowPointer {
        /// Whether to report.
        enabled: bool,
    },
    /// Tell the user something.
    Message {
        /// One line for the user.
        text: String,
    },
    /// What the top-bar icon shows, sent whenever it changes. The extension draws it as it is.
    Status {
        /// The text next to the icon: the active workspace, or the workspace of each monitor,
        /// the mode and a mark for an unread message.
        text: String,
        /// Whether UDSpace is paused: the icon shows the pause symbol before the text.
        paused: bool,
        /// The lines of the menu, top to bottom.
        menu: Vec<MenuEntry>,
    },
    /// Open a file in the application the desktop opens it with.
    OpenFile {
        /// The absolute path of the file.
        path: String,
    },
    /// Open an address in the browser.
    OpenUrl {
        /// The address.
        url: String,
    },
}

/// What the first line of a connection says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Greeting {
    /// A hello with this protocol number.
    Hello(u32),
    /// Anything else.
    NotHello,
}

/// Reads the first line of a connection. Only the protocol number of a hello is read, so a
/// hello of another protocol version is still recognized.
#[must_use]
pub fn greeting(line: &str) -> Greeting {
    let number = serde_json::from_str::<serde_json::Value>(line)
        .ok()
        .and_then(|value| value.get("hello")?.get("protocol")?.as_u64());
    match number.and_then(|number| u32::try_from(number).ok()) {
        Some(number) => Greeting::Hello(number),
        None => Greeting::NotHello,
    }
}

impl FromShell {
    /// Reads a message from one line.
    ///
    /// # Errors
    ///
    /// Returns why the line is not a message of this protocol.
    pub fn decode(line: &str) -> Result<Self, String> {
        serde_json::from_str(line).map_err(|error| error.to_string())
    }

    /// The message as one line, without the line break.
    #[must_use]
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

impl ToShell {
    /// Whether the message acts on windows or the pointer, and so goes in [`ToShell::Orders`].
    #[must_use]
    pub fn is_order(&self) -> bool {
        matches!(
            self,
            Self::SetFrame { .. }
                | Self::Focus { .. }
                | Self::Hide { .. }
                | Self::Show { .. }
                | Self::Close { .. }
                | Self::MovePointer { .. }
                | Self::MoveFullscreen { .. }
        )
    }

    /// Reads a message from one line.
    ///
    /// # Errors
    ///
    /// Returns why the line is not a message of this protocol.
    pub fn decode(line: &str) -> Result<Self, String> {
        serde_json::from_str(line).map_err(|error| error.to_string())
    }

    /// The message as one line, without the line break.
    #[must_use]
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_the_hello_lines_agreed_with_the_extension_are_read_then_they_decode() {
        let hello = r#"{"hello":{"protocol":4,"shell":"50.1","extension":"1"}}"#;
        assert_eq!(
            FromShell::decode(hello),
            Ok(FromShell::Hello {
                protocol: 4,
                shell: "50.1".to_owned(),
                extension: "1".to_owned()
            })
        );
        let answer = ToShell::Hello {
            protocol: 4,
            udspace: "1.0.1".to_owned(),
        };
        assert_eq!(
            answer.encode(),
            r#"{"hello":{"protocol":4,"udspace":"1.0.1"}}"#
        );
        let refuse = ToShell::Refuse {
            reason: "no".to_owned(),
        };
        assert_eq!(refuse.encode(), r#"{"refuse":{"reason":"no"}}"#);
    }

    #[test]
    fn when_orders_are_sent_together_then_each_is_a_message_of_its_own_in_a_list() {
        let orders = ToShell::Orders {
            orders: vec![
                ToShell::Hide {
                    window: "1".to_owned(),
                },
                ToShell::Focus {
                    window: "2".to_owned(),
                },
            ],
        };
        let line = orders.encode();
        assert_eq!(
            line,
            r#"{"orders":{"orders":[{"hide":{"window":"1"}},{"focus":{"window":"2"}}]}}"#
        );
        assert_eq!(ToShell::decode(&line), Ok(orders));
    }

    #[test]
    fn when_a_message_has_no_fields_then_it_is_still_an_object_with_one_key() {
        assert_eq!(ToShell::SendSnapshot {}.encode(), r#"{"send_snapshot":{}}"#);
    }

    #[test]
    fn when_a_hello_of_another_protocol_has_other_fields_then_its_number_is_still_read() {
        assert_eq!(
            greeting(r#"{"hello":{"protocol":7,"something":[1]}}"#),
            Greeting::Hello(7)
        );
        assert_eq!(
            greeting(r#"{"window_closed":{"window":"1"}}"#),
            Greeting::NotHello
        );
        assert_eq!(greeting("not json"), Greeting::NotHello);
        assert_eq!(greeting(r#"{"hello":{"protocol":-1}}"#), Greeting::NotHello);
    }

    #[test]
    fn when_a_window_has_no_optional_fields_then_it_decodes_with_defaults() {
        let line = r#"{"window_opened":{"window":{"id":"7","kind":"normal","frame":{"x":0,"y":0,"width":10,"height":10}}}}"#;
        let Ok(FromShell::WindowOpened { window }) = FromShell::decode(line) else {
            panic!("the line decodes");
        };
        assert_eq!(window.app_id, None);
        assert_eq!(window.state, State::Normal);
        assert_eq!(window.title, "");
    }

    #[test]
    fn when_the_pointer_messages_agreed_with_the_extension_are_read_then_they_decode() {
        let released = r#"{"window_released":{"window":"3","frame":{"x":1,"y":2,"width":3,"height":4},"x":5,"y":6}}"#;
        assert_eq!(
            FromShell::decode(released),
            Ok(FromShell::WindowReleased {
                window: "3".to_owned(),
                frame: Frame {
                    x: 1,
                    y: 2,
                    width: 3,
                    height: 4
                },
                x: 5,
                y: 6
            })
        );
        assert_eq!(
            FromShell::decode(r#"{"pointer_rested":{"x":5,"y":6}}"#),
            Ok(FromShell::PointerRested {
                x: 5,
                y: 6,
                window: None
            })
        );
        let follow = ToShell::FollowPointer { enabled: true };
        assert_eq!(follow.encode(), r#"{"follow_pointer":{"enabled":true}}"#);
        assert!(!follow.is_order());
    }

    #[test]
    fn when_the_menu_messages_agreed_with_the_extension_are_read_then_they_decode() {
        let status = ToShell::Status {
            text: "1 !".to_owned(),
            paused: false,
            menu: vec![
                MenuEntry::Text {
                    text: "UDSpace 1 · arranging".to_owned(),
                },
                MenuEntry::Separator {},
                MenuEntry::Submenu {
                    title: "1   Files".to_owned(),
                    action: MenuAction::Workspace {
                        name: "1".to_owned(),
                    },
                    checked: true,
                    entries: vec![MenuEntry::Item {
                        title: "Files — Home".to_owned(),
                        action: MenuAction::FocusWindow {
                            window: "7".to_owned(),
                        },
                        checked: false,
                    }],
                },
                MenuEntry::Item {
                    title: "Pause".to_owned(),
                    action: MenuAction::SetEnabled { enabled: false },
                    checked: false,
                },
            ],
        };
        assert_eq!(
            status.encode(),
            concat!(
                r#"{"status":{"text":"1 !","paused":false,"menu":["#,
                r#"{"text":{"text":"UDSpace 1 · arranging"}},{"separator":{}},"#,
                r#"{"submenu":{"title":"1   Files","action":{"workspace":{"name":"1"}},"#,
                r#""checked":true,"entries":[{"item":{"title":"Files — Home","#,
                r#""action":{"focus_window":{"window":"7"}},"checked":false}}]}},"#,
                r#"{"item":{"title":"Pause","action":{"set_enabled":{"enabled":false}},"#,
                r#""checked":false}}]}}"#
            )
        );
        assert!(!status.is_order());
        assert_eq!(
            FromShell::decode(r#"{"menu_chosen":{"action":{"open_config":{}}}}"#),
            Ok(FromShell::MenuChosen {
                action: MenuAction::OpenConfig {}
            })
        );
        assert_eq!(
            FromShell::decode(r#"{"menu_opened":{}}"#),
            Ok(FromShell::MenuOpened {})
        );
    }

    #[test]
    fn when_the_runtime_directory_is_known_then_the_socket_is_in_a_directory_of_its_own() {
        assert_eq!(
            shell_socket_path(Some("/run/user/1000")),
            Some(PathBuf::from("/run/user/1000/udspace/shell.sock"))
        );
        assert_eq!(shell_socket_path(Some("relative")), None);
        assert_eq!(shell_socket_path(None), None);
    }
}
