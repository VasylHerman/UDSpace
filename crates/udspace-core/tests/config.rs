//! Behaviour of the config parser, written as "when the config says X, then Y".

use udspace_core::command::{Chain, Command, Direction};
use udspace_core::config::{
    Config, ConfigError, ErrorKind, Gap, KeyPreset, Layout, MAIN_MODE, MonitorPattern,
    RootOrientation,
};

use udspace_core::keys::KeyCombo;

const REFERENCE: &str = include_str!("fixtures/reference.toml");

/// Parses a config that must be rejected and returns its problems.
fn errors(text: &str) -> Vec<ConfigError> {
    Config::parse(text).expect_err("the config must be rejected")
}

/// Parses a config that must be rejected for exactly one reason.
fn error(text: &str) -> ConfigError {
    let mut errors = errors(text);
    assert_eq!(errors.len(), 1, "expected one problem, found {errors:#?}");
    errors.remove(0)
}

/// The text of each command, for comparing with what the config said.
fn texts(chain: &Chain) -> Vec<String> {
    chain.commands().map(ToString::to_string).collect()
}

fn combo(text: &str) -> KeyCombo {
    KeyCombo::parse(text).expect("a valid key combination")
}

fn config(text: &str) -> Config {
    Config::parse(text).unwrap_or_else(|errors| panic!("the config must load: {errors:#?}"))
}

// A config that loads.

#[test]
fn when_the_file_is_empty_then_every_setting_has_its_default() {
    assert_eq!(config(""), Config::default());
}

#[test]
fn when_the_file_is_empty_then_the_main_mode_still_exists() {
    let config = config("");
    assert_eq!(config.modes.len(), 1);
    assert!(
        config
            .mode(MAIN_MODE)
            .is_some_and(|mode| mode.bindings.is_empty())
    );
}

#[test]
fn when_the_reference_config_is_loaded_then_there_are_no_errors() {
    let config = config(REFERENCE);

    assert_eq!(config.persistent_workspaces.len(), 31);
    assert_eq!(config.modes.len(), 2);
    assert_eq!(config.window_rules.len(), 15);
}

#[test]
fn when_the_reference_config_is_loaded_then_its_settings_are_read() {
    let config = config(REFERENCE);

    assert!(config.start_at_login);
    assert_eq!(config.accordion_padding, 15);
    assert_eq!(config.default_root_container_layout, Layout::Accordion);
    assert_eq!(
        config.default_root_container_orientation,
        RootOrientation::Auto
    );
    assert_eq!(config.key_mapping, KeyPreset::Qwerty);
    assert_eq!(
        texts(&config.on_focused_monitor_changed),
        ["move-mouse monitor-lazy-center"]
    );
    assert_eq!(config.gaps.inner_horizontal, Gap::uniform(3));
    assert_eq!(
        config.window_rules[0].app_id.as_deref(),
        Some("com.apple.mail")
    );
    assert_eq!(
        config.window_rules[0].run,
        Chain::from(Command::MoveNodeToWorkspace("A".to_owned()))
    );
}

#[test]
fn when_a_binding_has_one_command_or_a_list_then_the_list_runs_like_a_semicolon() {
    let config = config(REFERENCE);
    let main = config.mode(MAIN_MODE).expect("main mode");
    let service = config.mode("service").expect("service mode");

    let focus_left = Chain::from(Command::Focus(Direction::Left));
    let reload = Chain::parse("reload-config ; mode main").expect("a chain");
    assert_eq!(main.commands(combo("alt-h")), Some(&focus_left));
    assert_eq!(service.commands(combo("esc")), Some(&reload));
    assert_eq!(main.commands(combo("alt-f20")), None);
}

#[test]
fn when_the_reference_config_is_loaded_then_every_binding_has_a_key_and_commands() {
    let config = config(REFERENCE);

    for mode in &config.modes {
        for binding in &mode.bindings {
            assert_eq!(combo(&binding.key), binding.combo);
            assert_ne!(binding.commands.links().len(), 0, "{}", binding.key);
        }
    }
}

#[test]
fn when_a_key_is_bound_twice_in_a_mode_then_the_file_is_rejected() {
    let error = error("[mode.main.binding]\nalt-h = 'focus left'\nalt-h = 'focus right'\n");

    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!(error.line, 3);
}

#[test]
fn when_a_gap_is_a_per_monitor_list_then_the_last_number_is_the_default() {
    let top = config(REFERENCE).gaps.outer_top;

    assert_eq!(
        top.per_monitor,
        [
            (MonitorPattern::BuiltIn, 3),
            (MonitorPattern::Name("^DELL".to_owned()), 8)
        ]
    );
    assert_eq!(top.default, 12);
}

#[test]
fn when_workspaces_are_pinned_then_each_keeps_its_monitors_in_order() {
    let pinned = config(REFERENCE).workspace_monitors;

    assert_eq!(pinned[0].workspace, "1");
    assert_eq!(pinned[0].monitors, [MonitorPattern::Main]);
    assert_eq!(pinned[1].monitors, [MonitorPattern::Secondary]);
    assert_eq!(pinned[2].monitors, [MonitorPattern::Index(2)]);
    assert_eq!(
        pinned[3].monitors,
        [
            MonitorPattern::BuiltIn,
            MonitorPattern::Name("^DELL".to_owned()),
            MonitorPattern::Main
        ]
    );
}

#[test]
fn when_a_window_rule_uses_every_condition_then_all_are_read() {
    let config = config(
        "[[on-window-detected]]\n\
         if.app-id = 'org.example.app'\n\
         if.app-name-regex-substring = 'exa'\n\
         if.window-title-regex-substring = 'Settings'\n\
         if.workspace = 'A'\n\
         if.during-startup = false\n\
         check-further-callbacks = true\n\
         run = ['layout floating', 'move-node-to-workspace B']\n",
    );
    let rule = &config.window_rules[0];

    assert_eq!(rule.app_id.as_deref(), Some("org.example.app"));
    assert_eq!(rule.app_name_regex.as_deref(), Some("exa"));
    assert_eq!(rule.window_title_regex.as_deref(), Some("Settings"));
    assert_eq!(rule.workspace.as_deref(), Some("A"));
    assert_eq!(rule.during_startup, Some(false));
    assert!(rule.check_further_callbacks);
    assert_eq!(
        texts(&rule.run),
        ["layout floating", "move-node-to-workspace B"]
    );
}

// The built-in config.

#[test]
fn when_no_file_exists_then_the_built_in_config_loads_without_errors() {
    let built_in = config(Config::built_in_text());

    assert_eq!(built_in, Config::built_in());
    assert!(
        built_in
            .mode(MAIN_MODE)
            .is_some_and(|mode| !mode.bindings.is_empty())
    );
    assert!(built_in.mode("service").is_some());
}

// Each kind of problem, with its message and place.

#[test]
fn when_the_file_is_not_toml_then_the_syntax_error_is_located() {
    let error = error("start-at-login = true\naccordion-padding = \n");

    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!((error.line, error.column), (2, 21));
    assert_ne!(error.message, "");
}

#[test]
fn when_a_key_is_unknown_then_it_is_named_and_located() {
    let error = error("start-at-login = true\nstart-at-logn = true\n");

    assert_eq!(error.kind, ErrorKind::UnknownKey);
    assert_eq!(error.message, "unknown key `start-at-logn`");
    assert_eq!((error.line, error.column), (2, 1));
    assert_eq!(
        error.to_string(),
        "line 2, column 1: unknown key `start-at-logn`"
    );
}

#[test]
fn when_a_nested_key_is_unknown_then_its_full_path_is_named() {
    let error = error("[gaps]\n    inner.diagonal = 3\n");

    assert_eq!(error.kind, ErrorKind::UnknownKey);
    assert_eq!(error.message, "unknown key `gaps.inner.diagonal`");
    assert_eq!((error.line, error.column), (2, 11));
}

#[test]
fn when_a_value_has_the_wrong_type_then_both_types_are_named() {
    let error = error("accordion-padding = 'wide'\n");

    assert_eq!(error.kind, ErrorKind::WrongType);
    assert_eq!(
        error.message,
        "`accordion-padding` must be an integer, found a string"
    );
    assert_eq!((error.line, error.column), (1, 21));
}

#[test]
fn when_the_message_panel_is_switched_off_then_the_config_says_so() {
    assert!(config("").show_message_panel, "the panel is on by default");
    assert!(Config::built_in().show_message_panel);
    assert!(!config("show-message-panel = false\n").show_message_panel);
}

#[test]
fn when_a_flag_is_not_a_boolean_then_it_is_rejected() {
    let error = error("start-at-login = 'yes'\n");

    assert_eq!(error.kind, ErrorKind::WrongType);
    assert_eq!(
        error.message,
        "`start-at-login` must be true or false, found a string"
    );
}

#[test]
fn when_a_word_is_not_one_of_the_choices_then_the_choices_are_listed() {
    let error = error("default-root-container-layout = 'grid'\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(
        error.message,
        "`default-root-container-layout` must be 'tiles' or 'accordion', found 'grid'"
    );
    assert_eq!((error.line, error.column), (1, 33));
}

#[test]
fn when_a_size_is_negative_then_it_is_rejected() {
    let error = error("[gaps]\ninner.horizontal = -3\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(
        error.message,
        "`gaps.inner.horizontal` must be between 0 and 4294967295, found -3"
    );
    assert_eq!((error.line, error.column), (2, 20));
}

#[test]
fn when_the_config_version_is_not_supported_then_it_is_rejected() {
    let error = error("config-version = 1\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(error.message, "`config-version` must be 2, found 1");
}

#[test]
fn when_the_key_mapping_preset_is_unknown_then_it_is_rejected() {
    let error = error("[key-mapping]\npreset = 'azerty'\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(
        error.message,
        "`key-mapping.preset` must be 'qwerty', found 'azerty'"
    );
}

#[test]
fn when_a_binding_is_not_a_command_then_it_is_rejected() {
    let error = error("[mode.main.binding]\nalt-h = 5\n");

    assert_eq!(error.kind, ErrorKind::WrongType);
    assert_eq!(
        error.message,
        "`mode.main.binding.alt-h` must be a command or a list of commands, found an integer"
    );
    assert_eq!((error.line, error.column), (2, 9));
}

#[test]
fn when_a_command_list_holds_a_number_then_the_item_is_located() {
    let error = error("after-startup-command = ['mode main', 7]\n");

    assert_eq!(error.kind, ErrorKind::WrongType);
    assert_eq!(
        error.message,
        "`after-startup-command[]` must be a string, found an integer"
    );
    assert_eq!((error.line, error.column), (1, 39));
}

#[test]
fn when_modes_exist_without_main_then_main_is_required() {
    let error = error("[mode.service.binding]\nesc = 'close'\n");

    assert_eq!(error.kind, ErrorKind::MissingKey);
    assert_eq!(
        error.message,
        "the `main` mode is required: add a [mode.main.binding] table"
    );
    assert_eq!(error.line, 1);
}

#[test]
fn when_a_mode_has_an_unknown_table_then_it_is_rejected() {
    let error = error("[mode.main.binding]\n[mode.main.bindings]\nalt-h = 'focus left'\n");

    assert_eq!(error.kind, ErrorKind::UnknownKey);
    assert_eq!(error.message, "unknown key `mode.main.bindings`");
}

#[test]
fn when_a_window_rule_has_no_run_then_it_is_rejected() {
    let error = error("[[on-window-detected]]\nif.app-id = 'org.example.app'\n");

    assert_eq!(error.kind, ErrorKind::MissingKey);
    assert_eq!(
        error.message,
        "an `on-window-detected` rule needs a `run` key with the commands to run"
    );
}

#[test]
fn when_a_window_rule_has_an_unknown_condition_then_it_is_rejected() {
    let error = error("[[on-window-detected]]\nif.app-identifier = 'x'\nrun = 'close'\n");

    assert_eq!(error.kind, ErrorKind::UnknownKey);
    assert_eq!(
        error.message,
        "unknown key `on-window-detected.if.app-identifier`"
    );
    assert_eq!((error.line, error.column), (2, 4));
}

#[test]
fn when_a_gap_list_does_not_end_with_a_number_then_it_is_rejected() {
    let error = error("[gaps]\nouter.top = [{ monitor.main = 3 }]\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(
        error.message,
        "the last item of `gaps.outer.top` must be an integer: the gap for every other monitor"
    );
}

#[test]
fn when_a_gap_list_item_is_not_a_monitor_table_then_it_is_rejected() {
    let error = error("[gaps]\nouter.top = [{ display.main = 3 }, 5]\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(
        error.message,
        "each item of `gaps.outer.top` but the last must be { monitor.<name> = N }"
    );
    assert_eq!((error.line, error.column), (2, 14));
}

#[test]
fn when_a_gap_list_is_empty_then_it_is_rejected() {
    let error = error("[gaps]\nouter.top = []\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(error.message, "`gaps.outer.top` must not be an empty list");
}

#[test]
fn when_a_pinned_monitor_position_is_zero_then_it_is_rejected() {
    let error = error("[workspace-to-monitor-force-assignment]\n1 = 0\n");

    assert_eq!(error.kind, ErrorKind::InvalidValue);
    assert_eq!(
        error.message,
        "`workspace-to-monitor-force-assignment.1`: monitor positions are counted from 1"
    );
}

#[test]
fn when_a_pinned_monitor_is_not_a_description_then_it_is_rejected() {
    let error = error("[workspace-to-monitor-force-assignment]\n1 = true\n");

    assert_eq!(error.kind, ErrorKind::WrongType);
    assert_eq!(
        error.message,
        "`workspace-to-monitor-force-assignment.1` must be a monitor description or a list of \
         them, found a boolean"
    );
}

// Keys and commands inside the config.

#[test]
fn when_a_binding_key_is_not_a_key_combination_then_the_key_is_located() {
    let error = error("[mode.main.binding]\nalt-semicolan = 'focus left'\n");

    assert_eq!(error.kind, ErrorKind::InvalidKey);
    assert_eq!(
        error.message,
        "`alt-semicolan` is not a key combination: unknown key `semicolan`"
    );
    assert_eq!((error.line, error.column), (2, 1));
}

#[test]
fn when_one_combination_is_bound_twice_in_a_mode_then_the_second_is_rejected() {
    let error =
        error("[mode.main.binding]\nalt-shift-h = 'move left'\nshift-alt-h = 'focus left'\n");

    assert_eq!(error.kind, ErrorKind::DuplicateBinding);
    assert_eq!(
        error.message,
        "`shift-alt-h` is bound twice in this mode: it is the same key combination as \
         `alt-shift-h`"
    );
    assert_eq!((error.line, error.column), (3, 1));
}

#[test]
fn when_one_combination_is_bound_in_two_modes_then_it_is_fine() {
    let config = config(
        "[mode.main.binding]\nalt-h = 'mode other'\n[mode.other.binding]\nalt-h = 'mode main'\n",
    );

    assert_eq!(config.modes.len(), 2);
}

#[test]
fn when_a_command_is_wrong_then_the_command_is_located() {
    let error = error("[mode.main.binding]\nalt-h = ['focus left', 'focsu right']\n");

    assert_eq!(error.kind, ErrorKind::InvalidCommand);
    assert_eq!(
        error.message,
        "`mode.main.binding.alt-h`: unknown command `focsu`"
    );
    assert_eq!((error.line, error.column), (2, 24));
}

#[test]
fn when_a_window_rule_command_is_wrong_then_it_is_rejected() {
    let error = error("[[on-window-detected]]\nrun = 'move-node-to-workspace'\n");

    assert_eq!(error.kind, ErrorKind::InvalidCommand);
    assert_eq!(
        error.message,
        "`on-window-detected.run`: `move-node-to-workspace` needs a workspace name: \
         move-node-to-workspace <name>"
    );
}

#[test]
fn when_a_command_switches_to_an_undefined_mode_then_it_is_rejected() {
    let error = error("[mode.main.binding]\nalt-s = 'mode servce'\n[mode.service.binding]\n");

    assert_eq!(error.kind, ErrorKind::UnknownMode);
    assert_eq!(
        error.message,
        "there is no mode `servce`: the modes are main, service"
    );
    assert_eq!((error.line, error.column), (2, 9));
}

#[test]
fn when_commands_are_chained_then_the_binding_and_the_rule_keep_the_chain() {
    let config = config(
        "[mode.main.binding]\nalt-l = 'focus right || focus-monitor right'\n\
         [[on-window-detected]]\nrun = ['layout floating && move-mouse window-force-center', 'fullscreen']\n",
    );
    let main = config.mode(MAIN_MODE).expect("main mode");

    assert_eq!(
        main.commands(combo("alt-l")).map(ToString::to_string),
        Some("focus right || focus-monitor right".to_owned())
    );
    assert_eq!(
        config.window_rules[0].run.to_string(),
        "layout floating && move-mouse window-force-center ; fullscreen"
    );
}

#[test]
fn when_an_operator_has_no_command_then_the_text_is_located_and_the_rest_still_checked() {
    let errors = errors(
        "[mode.main.binding]\nalt-h = 'focus left ||'\nalt-j = 'focus down'\nalt-k = 'focsu up'\n",
    );

    let found: Vec<(ErrorKind, &str, usize)> = errors
        .iter()
        .map(|error| (error.kind, error.message.as_str(), error.line))
        .collect();
    assert_eq!(
        found,
        [
            (
                ErrorKind::InvalidCommand,
                "`mode.main.binding.alt-h`: `||` needs a command after it",
                2
            ),
            (
                ErrorKind::InvalidCommand,
                "`mode.main.binding.alt-k`: unknown command `focsu`",
                4
            ),
        ]
    );
}

#[test]
fn when_a_chained_command_switches_to_an_undefined_mode_then_it_is_rejected() {
    let error = error("[mode.main.binding]\nalt-s = 'focus left && mode servce'\n");

    assert_eq!(error.kind, ErrorKind::UnknownMode);
    assert_eq!(error.line, 2);
}

// All problems at once.

#[test]
fn when_a_config_has_several_problems_then_all_are_reported_in_file_order() {
    let errors = errors(
        "start-at-logn = true\n\
         accordion-padding = 'wide'\n\
         [gaps]\n\
         inner.horizontal = -1\n\
         [[on-window-detected]]\n\
         if.app-id = 'org.example.app'\n",
    );

    let found: Vec<(ErrorKind, usize)> = errors.iter().map(|e| (e.kind, e.line)).collect();
    assert_eq!(
        found,
        [
            (ErrorKind::UnknownKey, 1),
            (ErrorKind::WrongType, 2),
            (ErrorKind::InvalidValue, 4),
            (ErrorKind::MissingKey, 5),
        ]
    );
}

// Reloading.

#[test]
fn when_a_reloaded_config_has_errors_then_the_previous_config_stays_active() {
    let mut active = config(REFERENCE);
    let before = active.clone();

    let result = active.reload("accordion-padding = 'wide'\n");

    assert!(result.is_err());
    assert_eq!(active, before);
}

#[test]
fn when_a_reloaded_config_is_valid_then_it_replaces_the_previous_one() {
    let mut active = config(REFERENCE);

    let result = active.reload("accordion-padding = 40\n");

    assert!(result.is_ok());
    assert_eq!(active.accordion_padding, 40);
    assert_eq!(active.window_rules.len(), 0);
}

#[test]
fn when_focus_follows_mouse_is_enabled_then_the_setting_is_read() {
    assert!(!config("").focus_follows_mouse);
    assert!(config("[focus-follows-mouse]\nenabled = true\n").focus_follows_mouse);
    assert!(!config("[focus-follows-mouse]\nenabled = false\n").focus_follows_mouse);
}

#[test]
fn when_focus_follows_mouse_has_an_unknown_key_then_it_is_a_problem() {
    let error = error("[focus-follows-mouse]\nenabld = true\n");
    assert!(
        error.message.contains("focus-follows-mouse"),
        "{}",
        error.message
    );
}
