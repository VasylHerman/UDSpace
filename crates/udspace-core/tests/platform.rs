//! One config file for a Mac and a Linux machine: `[platform.macos]` and `[platform.linux]`.

use udspace_core::config::{Config, ConfigError, Gap, MAIN_MODE, Platform};
use udspace_core::keys::KeyCombo;
use udspace_core::query::{self, Query};
use udspace_core::sim::Sim;

/// A file with rules and bindings for both platforms.
const SHARED: &str = "\
accordion-padding = 30

[gaps]
inner.horizontal = 10
inner.vertical = 10

[mode.main.binding]
alt-h = 'focus left'
alt-l = 'focus right'
alt-r = 'mode resize'

[mode.resize.binding]
esc = 'mode main'

[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace M'

[[on-window-detected]]
if.app-id = 'org.gnome.Evolution'
run = 'move-node-to-workspace M'

[platform.macos]
accordion-padding = 20

[platform.linux]
accordion-padding = 40
gaps.inner.horizontal = 4

[platform.linux.mode.main.binding]
alt-h = 'focus up'
alt-t = 'mode tools'

[platform.linux.mode.tools.binding]
esc = 'mode main'

[[platform.linux.on-window-detected]]
if.app-id = 'org.gnome.Nautilus'
run = 'layout floating'
";

fn config(text: &str, platform: Platform) -> Config {
    Config::parse_for(text, platform)
        .unwrap_or_else(|errors| panic!("the config must load on {platform:?}: {errors:#?}"))
}

fn errors(text: &str, platform: Platform) -> Vec<ConfigError> {
    Config::parse_for(text, platform).expect_err("the config must be rejected")
}

fn bound(config: &Config, mode: &str, key: &str) -> Option<String> {
    let combo = KeyCombo::parse(key).expect("a valid key combination");
    config.mode(mode)?.commands(combo).map(ToString::to_string)
}

#[test]
fn when_a_file_has_rules_for_both_platforms_then_it_loads_on_each() {
    for platform in Platform::ALL {
        let config = config(SHARED, platform);
        assert!(config.window_rules.len() >= 2, "{platform:?}");
    }
}

#[test]
fn when_a_binding_is_overridden_for_linux_then_only_linux_has_the_new_one() {
    let linux = config(SHARED, Platform::Linux);
    let macos = config(SHARED, Platform::MacOs);

    assert_eq!(
        bound(&linux, MAIN_MODE, "alt-h").as_deref(),
        Some("focus up")
    );
    assert_eq!(
        bound(&macos, MAIN_MODE, "alt-h").as_deref(),
        Some("focus left")
    );
    // The bindings the platform table does not name stay.
    assert_eq!(
        bound(&linux, MAIN_MODE, "alt-l").as_deref(),
        Some("focus right")
    );
    assert_eq!(
        bound(&linux, MAIN_MODE, "alt-t").as_deref(),
        Some("mode tools")
    );
    assert_eq!(bound(&macos, MAIN_MODE, "alt-t"), None);
}

#[test]
fn when_a_binding_is_overridden_with_another_spelling_then_it_still_replaces_the_shared_one() {
    let text = "[mode.main.binding]\nalt-shift-h = 'focus left'\n\
                [platform.linux.mode.main.binding]\nshift-alt-h = 'focus up'\n";
    let linux = config(text, Platform::Linux);
    let main = linux.mode(MAIN_MODE).expect("the main mode");
    assert_eq!(main.bindings.len(), 1);
    assert_eq!(main.bindings[0].commands.to_string(), "focus up");
}

#[test]
fn when_a_platform_table_sets_a_setting_then_it_replaces_the_shared_value_on_that_platform() {
    assert_eq!(config(SHARED, Platform::Linux).accordion_padding, 40);
    assert_eq!(config(SHARED, Platform::MacOs).accordion_padding, 20);
    assert_eq!(
        config("accordion-padding = 7\n[platform.linux]\n", Platform::Linux).accordion_padding,
        7
    );
}

#[test]
fn when_a_platform_table_sets_one_gap_then_the_other_gaps_stay() {
    let linux = config(SHARED, Platform::Linux);
    assert_eq!(linux.gaps.inner_horizontal, Gap::uniform(4));
    assert_eq!(linux.gaps.inner_vertical, Gap::uniform(10));
    assert_eq!(
        config(SHARED, Platform::MacOs).gaps.inner_horizontal,
        Gap::uniform(10)
    );
}

#[test]
fn when_a_platform_table_has_rules_then_they_are_checked_after_the_shared_ones() {
    let linux = config(SHARED, Platform::Linux);
    let ids: Vec<&str> = linux
        .window_rules
        .iter()
        .filter_map(|rule| rule.app_id.as_deref())
        .collect();
    assert_eq!(
        ids,
        [
            "com.apple.mail",
            "org.gnome.Evolution",
            "org.gnome.Nautilus"
        ]
    );
    assert_eq!(config(SHARED, Platform::MacOs).window_rules.len(), 2);
}

#[test]
fn when_a_pin_is_set_for_one_platform_then_it_replaces_only_that_workspace() {
    let text = "[workspace-to-monitor-force-assignment]\n1 = 'main'\n2 = 'secondary'\n\
                [platform.linux.workspace-to-monitor-force-assignment]\n2 = 1\n";
    let linux = config(text, Platform::Linux);
    assert_eq!(linux.workspace_monitors.len(), 2);
    assert_eq!(linux.workspace_monitors[0].workspace, "1");
    assert_eq!(linux.workspace_monitors[1].workspace, "2");
    assert_eq!(
        linux.workspace_monitors[1].monitors,
        [udspace_core::config::MonitorPattern::Index(1)]
    );
}

#[test]
fn when_the_table_of_another_platform_has_a_mistake_then_it_is_reported_here_too() {
    let text = "[platform.linux]\naccordion-padding = 'wide'\n";
    let problems = errors(text, Platform::MacOs);
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0]
            .message
            .contains("platform.linux.accordion-padding"),
        "{}",
        problems[0].message
    );
}

#[test]
fn when_a_platform_is_unknown_then_it_is_a_problem() {
    let problems = errors(
        "[platform.windows]\naccordion-padding = 1\n",
        Platform::MacOs,
    );
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].message, "unknown key `platform.windows`");
}

#[test]
fn when_a_platform_table_has_a_key_that_belongs_only_at_the_top_then_it_is_a_problem() {
    let problems = errors("[platform.linux]\nconfig-version = 2\n", Platform::Linux);
    assert_eq!(problems.len(), 1);
    assert_eq!(
        problems[0].message,
        "unknown key `platform.linux.config-version`"
    );
}

#[test]
fn when_a_shared_mode_switch_names_a_mode_of_one_platform_only_then_both_platforms_reject_it() {
    // A file that passes `--check-config` on one machine must load on the other.
    for (defined, missing) in [("macos", "linux"), ("linux", "macos")] {
        let text = format!(
            "[mode.main.binding]\nalt-t = 'mode tools'\n\
             [platform.{defined}.mode.tools.binding]\nesc = 'mode main'\n"
        );
        for platform in Platform::ALL {
            let problems = errors(&text, platform);
            assert_eq!(problems.len(), 1, "{platform:?}: {problems:#?}");
            assert!(
                problems[0]
                    .message
                    .contains(&format!("no mode `tools` on {missing}")),
                "{}",
                problems[0].message
            );
            assert_eq!(problems[0].line, 2);
        }
    }
}

#[test]
fn when_a_platform_table_switches_to_its_own_mode_then_it_loads_on_both() {
    let text = "[platform.macos.mode.main.binding]\nalt-t = 'mode tools'\n\
                [platform.macos.mode.tools.binding]\nesc = 'mode main'\n";
    for platform in Platform::ALL {
        assert!(Config::parse_for(text, platform).is_ok(), "{platform:?}");
    }
}

#[test]
fn when_a_shared_mode_switch_names_a_mode_missing_everywhere_then_it_is_reported_once() {
    let problems = errors(
        "[mode.main.binding]\nalt-t = 'mode tools'\n[platform.linux]\n",
        Platform::Linux,
    );
    assert_eq!(problems.len(), 1);
    assert_eq!(
        problems[0].message,
        "there is no mode `tools`: the modes are main"
    );
}

#[test]
fn when_a_platform_table_is_laid_over_then_the_shared_order_stays_and_new_entries_come_last() {
    let text = "[mode.main.binding]\nalt-1 = 'workspace 1'\nalt-2 = 'workspace 2'\n\
                alt-3 = 'workspace 3'\n\
                [mode.service.binding]\nesc = 'mode main'\n\
                [workspace-to-monitor-force-assignment]\nb = 1\nc = 1\n\
                [platform.linux.mode.main.binding]\nalt-0 = 'workspace 0'\n\
                alt-2 = 'workspace two'\n\
                [platform.linux.mode.apps.binding]\nesc = 'mode main'\n\
                [platform.linux.workspace-to-monitor-force-assignment]\na = 2\nb = 2\n";
    let linux = config(text, Platform::Linux);
    let main = linux.mode(MAIN_MODE).expect("the main mode");
    let keys: Vec<&str> = main.bindings.iter().map(|b| b.key.as_str()).collect();
    assert_eq!(keys, ["alt-1", "alt-2", "alt-3", "alt-0"]);
    assert_eq!(main.bindings[1].commands.to_string(), "workspace two");
    let modes: Vec<&str> = linux.modes.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(modes, ["main", "service", "apps"]);
    let pins: Vec<&str> = linux
        .workspace_monitors
        .iter()
        .map(|pin| pin.workspace.as_str())
        .collect();
    assert_eq!(pins, ["b", "c", "a"]);
    assert_eq!(
        linux.workspace_monitors[0].monitors,
        [udspace_core::config::MonitorPattern::Index(2)]
    );
}

#[test]
fn when_a_rule_names_an_application_of_the_other_platform_then_it_never_matches() {
    let mut sim = Sim::single(
        "[[on-window-detected]]\nif.app-id = 'com.apple.mail'\nrun = 'move-node-to-workspace M'\n",
    );
    sim.open("org.gnome.Evolution");
    let windows = query::answer(&sim.engine, Query::Windows, true);
    assert!(windows.contains("\"workspace\": \"1\""), "{windows}");
}
