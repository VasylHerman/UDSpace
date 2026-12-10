//! Behaviour of window rules.

use udspace_core::command::Command;
use udspace_core::config::{Config, ErrorKind, Layout};
use udspace_core::focus::Focus;
use udspace_core::monitors::Monitors;
use udspace_core::rules::{Rules, WindowFacts, commands_for};
use udspace_core::tree::{Orientation, Target, Tree, WindowId};
use udspace_core::workspaces::Workspaces;

const REFERENCE: &str = include_str!("fixtures/reference.toml");

fn facts<'a>(app_id: &'a str, app_name: &'a str, title: &'a str) -> WindowFacts<'a> {
    WindowFacts {
        app_id,
        app_name,
        title,
        workspace: "1",
        during_startup: false,
    }
}

fn config(text: &str) -> Config {
    Config::parse(text).expect("a valid config")
}

/// The commands the rules give, as text.
fn run(config: &Config, facts: &WindowFacts<'_>) -> Vec<String> {
    commands_for(&config.window_rules, facts)
        .commands()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn when_the_app_id_matches_then_the_rule_runs() {
    let config = config(
        "[[on-window-detected]]\nif.app-id = 'com.apple.mail'\nrun = 'move-node-to-workspace M'\n",
    );

    assert_eq!(
        run(&config, &facts("com.apple.mail", "Mail", "Inbox")),
        ["move-node-to-workspace M"]
    );
    assert_eq!(
        run(&config, &facts("com.apple.Mail", "Mail", "Inbox")),
        [""; 0]
    );
    assert_eq!(
        run(&config, &facts("com.apple.mail2", "Mail", "Inbox")),
        [""; 0]
    );
}

#[test]
fn when_a_rule_has_several_conditions_then_all_must_hold() {
    let config = config(
        "[[on-window-detected]]\n\
         if.app-id = 'org.example.browser'\n\
         if.app-name-regex-substring = 'brow'\n\
         if.window-title-regex-substring = '^picture.in.picture$'\n\
         if.workspace = '1'\n\
         if.during-startup = false\n\
         run = ['layout floating', 'move-node-to-workspace V']\n",
    );
    let matching = facts("org.example.browser", "Browser", "Picture in Picture");

    assert_eq!(
        run(&config, &matching),
        ["layout floating", "move-node-to-workspace V"]
    );
    let none: [&str; 0] = [];
    let other_title = WindowFacts {
        title: "Picture in Picture - Browser",
        ..matching
    };
    assert_eq!(run(&config, &other_title), none);
    let other_name = WindowFacts {
        app_name: "Navigator",
        ..matching
    };
    assert_eq!(run(&config, &other_name), none);
    let other_workspace = WindowFacts {
        workspace: "2",
        ..matching
    };
    assert_eq!(run(&config, &other_workspace), none);
    let at_startup = WindowFacts {
        during_startup: true,
        ..matching
    };
    assert_eq!(run(&config, &at_startup), none);
}

#[test]
fn when_a_rule_has_no_condition_then_it_matches_every_window() {
    let config = config("[[on-window-detected]]\nrun = 'layout floating'\n");

    assert_eq!(run(&config, &facts("any", "Any", "")), ["layout floating"]);
}

#[test]
fn when_a_rule_matches_then_later_rules_are_skipped_unless_it_says_otherwise() {
    let rules = "[[on-window-detected]]\n\
                 if.app-id = 'a'\n\
                 CHECK\
                 run = 'layout floating'\n\
                 [[on-window-detected]]\n\
                 if.app-name-regex-substring = 'app'\n\
                 run = 'move-node-to-workspace 2'\n\
                 [[on-window-detected]]\n\
                 run = 'move-node-to-workspace 3'\n";
    let window = facts("a", "App", "");

    let stops = config(&rules.replace("CHECK", ""));
    assert_eq!(run(&stops, &window), ["layout floating"]);

    let goes_on = config(&rules.replace("CHECK", "check-further-callbacks = true\n"));
    assert_eq!(
        run(&goes_on, &window),
        ["layout floating", "move-node-to-workspace 2"],
        "the second rule matched and stopped the search"
    );
    assert_eq!(
        run(&stops, &facts("b", "Tool", "")),
        ["move-node-to-workspace 3"]
    );
}

#[test]
fn when_a_window_is_detected_again_then_rules_do_not_run_twice() {
    let config = config("[[on-window-detected]]\nrun = 'layout floating'\n");
    let window = WindowId::new("w1");
    let facts = facts("a", "A", "");
    let mut rules = Rules::new();

    assert_eq!(
        rules
            .detect(&config.window_rules, &window, &facts)
            .links()
            .len(),
        1
    );
    assert!(rules.has_seen(&window));
    assert_eq!(
        rules
            .detect(&config.window_rules, &window, &facts)
            .links()
            .len(),
        0
    );
    assert_eq!(
        rules
            .rerun(&config.window_rules, &window, &facts)
            .links()
            .len(),
        1,
        "run-callback runs them again"
    );
    let other = WindowId::new("w2");
    assert_eq!(
        rules
            .detect(&config.window_rules, &other, &facts)
            .links()
            .len(),
        1
    );
}

#[test]
fn when_a_window_closes_then_it_is_forgotten() {
    let config = config("[[on-window-detected]]\nrun = 'layout floating'\n");
    let mut tree = Tree::new();
    let workspace = tree.add_workspace("1", Layout::Tiles, Orientation::Horizontal);
    let root = tree.root(workspace).expect("root");
    let window = WindowId::new("w1");
    tree.insert_window(window.clone(), Target::end_of(root))
        .expect("a new window");
    let mut rules = Rules::new();
    rules.detect(&config.window_rules, &window, &facts("a", "A", ""));

    rules.forget_closed_windows(&tree);
    assert!(rules.has_seen(&window));
    tree.remove_window(&window).expect("in the tree");
    rules.forget_closed_windows(&tree);

    assert!(!rules.has_seen(&window));
}

#[test]
fn when_a_regular_expression_is_not_valid_then_the_config_says_where() {
    let errors = Config::parse(
        "[[on-window-detected]]\nif.window-title-regex-substring = '(oops'\nrun = 'close'\n\
         [workspace-to-monitor-force-assignment]\n1 = '[bad'\n",
    )
    .expect_err("two bad expressions");

    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors.iter().all(|e| e.kind == ErrorKind::InvalidValue));
    assert_eq!((errors[0].line, errors[1].line), (2, 5));
    assert!(
        errors[0]
            .message
            .contains("is not a valid regular expression")
    );
}

#[test]
fn when_the_reference_config_meets_its_applications_then_each_goes_to_its_workspace() {
    let config = config(REFERENCE);
    assert_eq!(config.window_rules.len(), 15);
    let expected = [
        ("com.apple.mail", "A"),
        ("com.apple.Safari", "B"),
        ("com.apple.Terminal", "C"),
        ("com.apple.finder", "D"),
        ("com.apple.iCal", "E"),
        ("com.apple.Notes", "F"),
        ("com.apple.Music", "G"),
        ("com.apple.Preview", "I"),
        ("com.apple.TextEdit", "M"),
        ("com.apple.reminders", "N"),
        ("com.apple.Maps", "O"),
        ("com.apple.Photos", "P"),
        ("com.apple.podcasts", "Q"),
        ("com.apple.calculator", "R"),
        ("com.apple.systempreferences", "S"),
        ("org.example.unknown", "1"),
    ];
    let mut tree = Tree::new();
    let start = tree.add_workspace("1", Layout::Tiles, Orientation::Horizontal);
    let mut focus = Focus::new(start);
    let mut monitors = Monitors::new();
    let mut rules = Rules::new();

    for (app_id, _) in expected {
        let window = WindowId::new(app_id);
        let root = tree.root(start).expect("root");
        tree.insert_window(window.clone(), Target::end_of(root))
            .expect("a new window");
        let facts = facts(app_id, "", "");
        let chain = rules.detect(&config.window_rules, &window, &facts);
        for command in chain.commands() {
            let Command::MoveNodeToWorkspace(name) = command else {
                panic!("the reference rules only move windows, found '{command}'");
            };
            Workspaces {
                tree: &mut tree,
                focus: &mut focus,
                monitors: &mut monitors,
                config: &config,
            }
            .send_to_workspace(&window, name)
            .expect("a window in the tree");
        }
    }

    for (app_id, workspace) in expected {
        let node = tree.node_of(&WindowId::new(app_id)).expect("a window");
        let on = tree.workspace_of(node).expect("a workspace");
        assert_eq!(tree.workspace_name(on), Some(workspace), "{app_id}");
    }
    assert_eq!(focus.workspace(), start, "rules do not move focus");
    assert_eq!(tree.check(), []);
}
