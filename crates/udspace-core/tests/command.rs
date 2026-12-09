//! Behaviour of the command parser, written as "when the command says X, then Y".

use udspace_core::command::{
    COMMANDS, Command, CommandErrorKind, Cycle, Direction, LayoutName, MonitorTarget, MouseTarget,
    ResizeAmount, ResizeDimension, SplitOrientation, spec_of,
};

fn command(text: &str) -> Command {
    Command::parse(text).unwrap_or_else(|error| panic!("`{text}` must parse: {error}"))
}

fn error(text: &str) -> (CommandErrorKind, String) {
    let error = Command::parse(text).expect_err("the command must be rejected");
    (error.kind, error.message)
}

/// One valid example of every command, with the value it must parse to.
fn examples() -> Vec<(&'static str, Command)> {
    vec![
        ("focus left", Command::Focus(Direction::Left)),
        ("move down", Command::Move(Direction::Down)),
        ("swap up", Command::Swap(Direction::Up)),
        ("join-with right", Command::JoinWith(Direction::Right)),
        ("split opposite", Command::Split(SplitOrientation::Opposite)),
        (
            "focus-monitor next",
            Command::FocusMonitor(MonitorTarget::Cycle(Cycle::Next)),
        ),
        (
            "move-mouse monitor-lazy-center",
            Command::MoveMouse(MouseTarget::MonitorLazyCenter),
        ),
        (
            "resize smart -50",
            Command::Resize(ResizeDimension::Smart, ResizeAmount::Subtract(50)),
        ),
        ("balance-sizes", Command::BalanceSizes),
        (
            "layout tiles horizontal vertical",
            Command::Layout(vec![
                LayoutName::Tiles,
                LayoutName::Horizontal,
                LayoutName::Vertical,
            ]),
        ),
        ("fullscreen", Command::Fullscreen),
        ("flatten-workspace-tree", Command::FlattenWorkspaceTree),
        ("workspace 3", Command::Workspace("3".to_owned())),
        ("workspace-back-and-forth", Command::WorkspaceBackAndForth),
        (
            "move-node-to-workspace M",
            Command::MoveNodeToWorkspace("M".to_owned()),
        ),
        (
            "move-node-to-monitor --wrap-around left",
            Command::MoveNodeToMonitor {
                wrap_around: true,
                target: MonitorTarget::Direction(Direction::Left),
            },
        ),
        (
            "move-workspace-to-monitor --wrap-around next",
            Command::MoveWorkspaceToMonitor {
                wrap_around: true,
                target: Cycle::Next,
            },
        ),
        (
            "summon-workspace A",
            Command::SummonWorkspace("A".to_owned()),
        ),
        ("close", Command::Close),
        (
            "close-all-windows-but-current",
            Command::CloseAllWindowsButCurrent,
        ),
        ("mode service", Command::Mode("service".to_owned())),
        ("reload-config", Command::ReloadConfig),
        (
            "run-callback --for-every-window on-window-detected",
            Command::RunWindowRules {
                for_every_window: true,
            },
        ),
    ]
}

#[test]
fn when_a_command_is_valid_then_it_parses_to_its_typed_form() {
    for (text, expected) in examples() {
        assert_eq!(command(text), expected, "{text}");
    }
}

#[test]
fn every_defined_command_has_an_example_that_parses() {
    let examples = examples();
    for spec in COMMANDS {
        assert!(
            examples
                .iter()
                .any(|(_, parsed)| parsed.name() == spec.name),
            "`{}` has no example",
            spec.name
        );
    }
    assert_eq!(examples.len(), COMMANDS.len());
}

#[test]
fn when_a_command_is_written_back_then_it_reads_the_same() {
    for (text, parsed) in examples() {
        assert_eq!(parsed.to_string(), text);
        assert_eq!(command(&parsed.to_string()), parsed);
    }
}

#[test]
fn when_words_are_separated_by_extra_spaces_then_the_command_is_the_same() {
    assert_eq!(command("  focus   left "), Command::Focus(Direction::Left));
}

#[test]
fn when_a_flag_follows_the_argument_then_it_still_counts() {
    assert_eq!(
        command("move-workspace-to-monitor prev --wrap-around"),
        Command::MoveWorkspaceToMonitor {
            wrap_around: true,
            target: Cycle::Prev,
        }
    );
}

#[test]
fn when_a_flag_is_left_out_then_it_is_off() {
    assert_eq!(
        command("run-callback on-window-detected"),
        Command::RunWindowRules {
            for_every_window: false,
        }
    );
}

#[test]
fn when_resize_has_a_sign_or_none_then_it_grows_shrinks_or_sets() {
    let amount = |text| match command(text) {
        Command::Resize(_, amount) => amount,
        other => panic!("not a resize: {other:?}"),
    };

    assert_eq!(amount("resize width +50"), ResizeAmount::Add(50));
    assert_eq!(amount("resize height -20"), ResizeAmount::Subtract(20));
    assert_eq!(amount("resize smart 800"), ResizeAmount::Set(800));
}

// Each kind of problem and its message.

#[test]
fn when_the_text_is_empty_then_a_command_is_missing() {
    assert_eq!(
        error("   "),
        (CommandErrorKind::Empty, "a command is missing".to_owned())
    );
}

#[test]
fn when_the_command_is_unknown_then_it_is_named() {
    assert_eq!(
        error("focsu left"),
        (
            CommandErrorKind::UnknownCommand,
            "unknown command `focsu`".to_owned()
        )
    );
}

#[test]
fn when_a_flag_is_unknown_then_the_usage_is_shown() {
    assert_eq!(
        error("focus --fast left"),
        (
            CommandErrorKind::UnknownFlag,
            "`focus`: unknown flag `--fast`: focus (left|down|up|right)".to_owned()
        )
    );
}

#[test]
fn when_an_argument_is_missing_then_the_usage_is_shown() {
    assert_eq!(
        error("focus"),
        (
            CommandErrorKind::MissingArgument,
            "`focus` needs a direction: focus (left|down|up|right)".to_owned()
        )
    );
    assert_eq!(
        error("workspace"),
        (
            CommandErrorKind::MissingArgument,
            "`workspace` needs a workspace name: workspace <name>".to_owned()
        )
    );
    assert_eq!(error("resize smart").0, CommandErrorKind::MissingArgument);
    assert_eq!(error("layout").0, CommandErrorKind::MissingArgument);
}

#[test]
fn when_an_argument_is_not_accepted_then_the_usage_is_shown() {
    assert_eq!(
        error("focus leftt"),
        (
            CommandErrorKind::InvalidArgument,
            "`focus`: `leftt` is not a direction: focus (left|down|up|right)".to_owned()
        )
    );
    assert_eq!(
        error("resize smart 5px"),
        (
            CommandErrorKind::InvalidArgument,
            "`resize`: `5px` is not a number of pixels: resize (smart|width|height) (+N|-N|N)"
                .to_owned()
        )
    );
    assert_eq!(
        error("layout tiles grid").0,
        CommandErrorKind::InvalidArgument
    );
    assert_eq!(
        error("run-callback on-window-closed").0,
        CommandErrorKind::InvalidArgument
    );
    assert_eq!(
        error("move-workspace-to-monitor left").0,
        CommandErrorKind::InvalidArgument
    );
}

#[test]
fn when_there_are_too_many_arguments_then_the_extra_one_is_named() {
    assert_eq!(
        error("close now"),
        (
            CommandErrorKind::UnexpectedArgument,
            "`close`: unexpected argument `now`: close".to_owned()
        )
    );
    assert_eq!(
        error("workspace my work").0,
        CommandErrorKind::UnexpectedArgument
    );
}

// Help.

#[test]
fn when_help_is_asked_for_a_command_then_usage_and_summary_are_shown() {
    let help = spec_of("resize").expect("resize is defined").help();

    assert_eq!(
        help,
        "USAGE: resize (smart|width|height) (+N|-N|N)\n\n\
         Grow, shrink or set the size of the focused window, in pixels."
    );
}

#[test]
fn every_usage_starts_with_the_command_name() {
    for spec in COMMANDS {
        let first = spec.usage.split(' ').next();
        assert_eq!(first, Some(spec.name));
    }
}
