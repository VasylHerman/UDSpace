//! Decides how a window is treated from what its application says about it.
//!
//! Applications describe their windows with a handful of attributes. From those, a window is
//! tiled, floated, or left alone. The decision is pure, so it is tested against attributes
//! recorded from real applications; `udspace dump-windows` prints them in the same form.

use serde::{Deserialize, Serialize};

/// What an application says about one of its windows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
// Each flag is a separate fact the application states; they are not states of one thing.
#[allow(clippy::struct_excessive_bools)]
pub struct Attributes {
    /// Identifier of the application.
    pub app_id: String,
    /// What kind of element this is; `AXWindow` for windows.
    pub role: String,
    /// What kind of window, such as `AXStandardWindow` or `AXDialog`. Empty when not said.
    pub subrole: String,
    /// Title of the window.
    pub title: String,
    /// The window blocks the rest of its application until it is answered.
    pub modal: bool,
    /// The window has a close button.
    pub close_button: bool,
    /// The window has a button for fullscreen.
    pub fullscreen_button: bool,
    /// The window has a minimize button.
    pub minimize_button: bool,
    /// The window has a zoom button.
    pub zoom_button: bool,
    /// The size of the window can be set.
    pub resizable: bool,
    /// The position of the window can be set.
    pub movable: bool,
    /// Width in points.
    pub width: i32,
    /// Height in points.
    pub height: i32,
    /// The application has no icon in the Dock: a menu-bar app or a helper.
    pub no_dock_icon: bool,
}

/// How UDSpace treats a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// An ordinary window: part of the layout.
    Tile,
    /// A dialog or a window that cannot be laid out: it floats above the layout.
    Float,
    /// Not a window to the user, such as a popup list or a tooltip: left alone.
    Ignore,
}

/// Decides how a window is treated.
#[must_use]
pub fn classify(window: &Attributes) -> Class {
    if window.role != "AXWindow" {
        return Class::Ignore;
    }
    let has_title_bar_button = window.close_button
        || window.minimize_button
        || window.zoom_button
        || window.fullscreen_button;
    if window.no_dock_icon {
        // An app without a Dock icon shows mostly popups and panels from the menu bar. Only a
        // real window, with title bar buttons, is managed, and it floats.
        return if window.subrole == "AXStandardWindow" && has_title_bar_button {
            Class::Float
        } else {
            Class::Ignore
        };
    }
    if is_picture_in_picture(window) {
        return Class::Float;
    }
    match window.subrole.as_str() {
        // An ordinary window is laid out when it can be: a window of a fixed size cannot take
        // the size of its place, and one without title bar buttons is a panel, such as the
        // one for opening a file.
        "AXStandardWindow" if window.resizable && has_title_bar_button => Class::Tile,
        "AXStandardWindow"
        | "AXDialog"
        | "AXSystemDialog"
        | "AXFloatingWindow"
        | "AXSystemFloatingWindow" => Class::Float,
        // A window that says nothing about its kind and has no title bar buttons is drawn by
        // the application for a list of suggestions, a tooltip or a menu.
        _ if has_title_bar_button => Class::Float,
        _ => Class::Ignore,
    }
}

/// Browsers built on the same engine, by the start of their identifier. Only the first was
/// recorded; the others draw the same window.
const BROWSERS: [&str; 6] = [
    "com.google.Chrome",
    "org.chromium.Chromium",
    "com.brave.Browser",
    "com.microsoft.edgemac",
    "com.vivaldi.Vivaldi",
    "company.thebrowser.Browser",
];

/// Whether this is the small window a browser opens for a call or a video when its tab is not
/// in front. It says it is an ordinary window; what gives it away is that every other window of
/// these browsers has a button for fullscreen. Other applications have main windows without
/// that button, so this holds for the browsers only.
fn is_picture_in_picture(window: &Attributes) -> bool {
    window.subrole == "AXStandardWindow"
        && !window.fullscreen_button
        && BROWSERS
            .iter()
            .any(|browser| window.app_id.starts_with(browser))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window recorded from a real application with `udspace dump-windows`.
    #[derive(Deserialize)]
    struct Recorded {
        name: String,
        expect: Class,
        attributes: Attributes,
    }

    fn recorded() -> Vec<Recorded> {
        serde_json::from_str(include_str!("../tests/fixtures/windows.json")).unwrap()
    }

    #[test]
    fn when_a_recorded_window_is_classified_then_it_is_treated_as_expected() {
        let wrong: Vec<String> = recorded()
            .iter()
            .filter(|window| classify(&window.attributes) != window.expect)
            .map(|window| {
                format!(
                    "{}: {:?}, expected {:?}",
                    window.name,
                    classify(&window.attributes),
                    window.expect
                )
            })
            .collect();
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_windows_are_recorded_then_every_class_is_covered() {
        let windows = recorded();
        for class in [Class::Tile, Class::Float, Class::Ignore] {
            let count = windows
                .iter()
                .filter(|window| window.expect == class)
                .count();
            assert!(count >= 3, "{class:?} has {count} recorded windows");
        }
    }

    fn standard() -> Attributes {
        Attributes {
            role: "AXWindow".to_owned(),
            subrole: "AXStandardWindow".to_owned(),
            close_button: true,
            resizable: true,
            ..Attributes::default()
        }
    }

    #[test]
    fn when_an_app_without_a_dock_icon_shows_an_ordinary_window_then_it_floats() {
        let window = Attributes {
            no_dock_icon: true,
            ..standard()
        };
        assert_eq!(classify(&window), Class::Float);
    }

    #[test]
    fn when_an_app_without_a_dock_icon_shows_a_panel_or_a_popup_then_it_is_left_alone() {
        let panel = Attributes {
            no_dock_icon: true,
            close_button: false,
            ..standard()
        };
        assert_eq!(classify(&panel), Class::Ignore);
        let floating = Attributes {
            no_dock_icon: true,
            subrole: "AXFloatingWindow".to_owned(),
            ..standard()
        };
        assert_eq!(classify(&floating), Class::Ignore);
        let dialog = Attributes {
            no_dock_icon: true,
            subrole: "AXDialog".to_owned(),
            ..standard()
        };
        assert_eq!(classify(&dialog), Class::Ignore);
    }

    #[test]
    fn when_an_ordinary_window_can_be_resized_then_it_is_tiled() {
        assert_eq!(classify(&standard()), Class::Tile);
    }

    #[test]
    fn when_an_ordinary_window_has_a_fixed_size_then_it_floats() {
        let window = Attributes {
            resizable: false,
            ..standard()
        };
        assert_eq!(classify(&window), Class::Float);
    }

    #[test]
    fn when_a_window_of_unknown_kind_has_a_close_button_then_it_floats() {
        let window = Attributes {
            subrole: "AXUnknown".to_owned(),
            ..standard()
        };
        assert_eq!(classify(&window), Class::Float);
    }

    #[test]
    fn when_a_window_of_unknown_kind_has_no_title_bar_buttons_then_it_is_ignored() {
        let window = Attributes {
            subrole: String::new(),
            close_button: false,
            ..standard()
        };
        assert_eq!(classify(&window), Class::Ignore);
    }

    #[test]
    fn when_the_element_is_not_a_window_then_it_is_ignored() {
        let element = Attributes {
            role: "AXScrollArea".to_owned(),
            ..standard()
        };
        assert_eq!(classify(&element), Class::Ignore);
    }
}
