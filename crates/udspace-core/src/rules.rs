//! Window rules: the commands to run when a window is first seen.

use std::collections::BTreeSet;

use crate::command::Chain;
use crate::config::WindowRule;
use crate::pattern::Pattern;
use crate::tree::{Tree, WindowId};

/// What is known about a window when rules are checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowFacts<'a> {
    /// Identifier of the application (on macOS, the bundle identifier).
    pub app_id: &'a str,
    /// Name of the application.
    pub app_name: &'a str,
    /// Title of the window.
    pub title: &'a str,
    /// Name of the workspace the window is on.
    pub workspace: &'a str,
    /// Whether UDSpace is still starting and the window was open before it.
    pub during_startup: bool,
}

impl WindowRule {
    /// Whether every condition of the rule holds for a window. A rule without conditions
    /// matches every window.
    #[must_use]
    pub fn matches(&self, facts: &WindowFacts<'_>) -> bool {
        let equals = |wanted: &Option<String>, actual: &str| {
            wanted.as_deref().is_none_or(|wanted| wanted == actual)
        };
        let contains = |pattern: &Option<String>, text: &str| {
            pattern
                .as_deref()
                .is_none_or(|pattern| Pattern::is_match(pattern, text))
        };
        equals(&self.app_id, facts.app_id)
            && equals(&self.workspace, facts.workspace)
            && contains(&self.app_name_regex, facts.app_name)
            && contains(&self.window_title_regex, facts.title)
            && self
                .during_startup
                .is_none_or(|wanted| wanted == facts.during_startup)
    }
}

/// The commands the rules give for a window, in order.
///
/// Rules are checked in the order of the config. Checking stops at the first rule that matches,
/// unless that rule sets `check-further-callbacks`.
#[must_use]
pub fn commands_for(rules: &[WindowRule], facts: &WindowFacts<'_>) -> Chain {
    let mut chains = Vec::new();
    for rule in rules.iter().filter(|rule| rule.matches(facts)) {
        chains.push(rule.run.clone());
        if !rule.check_further_callbacks {
            break;
        }
    }
    Chain::sequence(chains)
}

/// Remembers which windows the rules have run for, so each window gets them once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    seen: BTreeSet<WindowId>,
}

impl Rules {
    /// No window has been seen.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The commands for a window that was detected. A window detected before gets none.
    pub fn detect(
        &mut self,
        rules: &[WindowRule],
        window: &WindowId,
        facts: &WindowFacts<'_>,
    ) -> Chain {
        if self.seen.insert(window.clone()) {
            commands_for(rules, facts)
        } else {
            Chain::default()
        }
    }

    /// The commands for a window when `run-callback on-window-detected` asks for them again.
    pub fn rerun(
        &mut self,
        rules: &[WindowRule],
        window: &WindowId,
        facts: &WindowFacts<'_>,
    ) -> Chain {
        self.seen.insert(window.clone());
        commands_for(rules, facts)
    }

    /// Whether the rules have already run for a window.
    #[must_use]
    pub fn has_seen(&self, window: &WindowId) -> bool {
        self.seen.contains(window)
    }

    /// Forgets windows that are no longer in the tree.
    pub fn forget_closed_windows(&mut self, tree: &Tree) {
        self.seen.retain(|window| tree.node_of(window).is_some());
    }
}
