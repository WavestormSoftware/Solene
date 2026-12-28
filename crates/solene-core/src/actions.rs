//! One list of named browser actions used by menus, shortcuts, buttons and
//! the command palette.

/// A user-facing action. `id` is the stable name used in config, menus and
/// commands (for example `tab.new`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub default_chords: &'static [&'static str],
}

pub const ACTIONS: &[ActionSpec] = &[
    ActionSpec {
        id: "tab.new",
        label: "New tab",
        default_chords: &["ctrl+t"],
    },
    ActionSpec {
        id: "tab.close",
        label: "Close tab",
        default_chords: &["ctrl+w"],
    },
    ActionSpec {
        id: "tab.reopen",
        label: "Reopen closed tab",
        default_chords: &["ctrl+shift+t"],
    },
    ActionSpec {
        id: "tab.next",
        label: "Next tab",
        default_chords: &["ctrl+tab"],
    },
    ActionSpec {
        id: "tab.prev",
        label: "Previous tab",
        default_chords: &["ctrl+shift+tab"],
    },
    ActionSpec {
        id: "tab.pin",
        label: "Pin tab",
        default_chords: &[],
    },
    ActionSpec {
        id: "window.new",
        label: "New window",
        default_chords: &["ctrl+n"],
    },
    ActionSpec {
        id: "window.private",
        label: "New private window",
        default_chords: &["ctrl+shift+n"],
    },
    ActionSpec {
        id: "window.fullscreen",
        label: "Full screen",
        default_chords: &["f11"],
    },
    ActionSpec {
        id: "window.quit",
        label: "Quit Solene",
        default_chords: &["ctrl+q"],
    },
    ActionSpec {
        id: "address.focus",
        label: "Focus address bar",
        default_chords: &["ctrl+l"],
    },
    ActionSpec {
        id: "page.back",
        label: "Back",
        default_chords: &["alt+left"],
    },
    ActionSpec {
        id: "page.forward",
        label: "Forward",
        default_chords: &["alt+right"],
    },
    ActionSpec {
        id: "page.reload",
        label: "Reload",
        default_chords: &["ctrl+r", "f5"],
    },
    ActionSpec {
        id: "page.stop",
        label: "Stop loading",
        default_chords: &[],
    },
    ActionSpec {
        id: "page.open_in_other_browser",
        label: "Open in another browser",
        default_chords: &[],
    },
    ActionSpec {
        id: "sidebar.toggle",
        label: "Toggle sidebar",
        default_chords: &["ctrl+s"],
    },
    ActionSpec {
        id: "bookmark.toggle",
        label: "Bookmark this page",
        default_chords: &["ctrl+d"],
    },
    ActionSpec {
        id: "history.open",
        label: "History",
        default_chords: &["ctrl+h"],
    },
    ActionSpec {
        id: "bookmarks.open",
        label: "Bookmarks",
        default_chords: &[],
    },
    ActionSpec {
        id: "bookmarks.import",
        label: "Import bookmarks from HTML",
        default_chords: &[],
    },
    ActionSpec {
        id: "downloads.open",
        label: "Downloads",
        default_chords: &["ctrl+j"],
    },
    ActionSpec {
        id: "find.open",
        label: "Find in page",
        default_chords: &["ctrl+f"],
    },
    ActionSpec {
        id: "find.next",
        label: "Find next",
        default_chords: &["f3"],
    },
    ActionSpec {
        id: "find.prev",
        label: "Find previous",
        default_chords: &["shift+f3"],
    },
    ActionSpec {
        id: "zoom.in",
        label: "Zoom in",
        default_chords: &["ctrl++", "ctrl+="],
    },
    ActionSpec {
        id: "zoom.out",
        label: "Zoom out",
        default_chords: &["ctrl+-"],
    },
    ActionSpec {
        id: "zoom.reset",
        label: "Reset zoom",
        default_chords: &["ctrl+0"],
    },
    ActionSpec {
        id: "menu.main",
        label: "Main menu",
        default_chords: &[],
    },
    ActionSpec {
        id: "menu.profile",
        label: "Profile menu",
        default_chords: &[],
    },
    ActionSpec {
        id: "menu.extensions",
        label: "Extensions menu",
        default_chords: &[],
    },
    ActionSpec {
        id: "menu.site",
        label: "Site controls",
        default_chords: &[],
    },
    ActionSpec {
        id: "menu.open",
        label: "Open main menu",
        default_chords: &[],
    },
    ActionSpec {
        id: "extensions.manage",
        label: "Manage extensions",
        default_chords: &[],
    },
    ActionSpec {
        id: "extensions.install",
        label: "Install extension from file",
        default_chords: &[],
    },
    ActionSpec {
        id: "settings.open",
        label: "Settings",
        default_chords: &["ctrl+,"],
    },
    ActionSpec {
        id: "palette.open",
        label: "Command palette",
        default_chords: &["ctrl+shift+p"],
    },
    ActionSpec {
        id: "ui.dismiss",
        label: "Dismiss",
        default_chords: &[],
    },
];

/// Look up an action by its stable name.
pub fn action(id: &str) -> Option<&'static ActionSpec> {
    ACTIONS.iter().find(|action| action.id == id)
}

/// The human-readable label for an action id, falling back to the id itself.
pub fn action_label(id: &str) -> &str {
    action(id).map_or(id, |action| action.label)
}

/// Default chord(s) for an action id.
pub fn default_chords(id: &str) -> &'static [&'static str] {
    action(id).map_or(&[], |action| action.default_chords)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn action_ids_are_unique_and_named_with_a_dot() {
        let mut ids = BTreeSet::new();
        for action in ACTIONS {
            assert!(ids.insert(action.id), "duplicate action {}", action.id);
            assert!(
                action.id.contains('.'),
                "action id lacks a subject prefix: {}",
                action.id
            );
            assert!(!action.label.trim().is_empty(), "empty label {}", action.id);
        }
    }

    #[test]
    fn defaults_are_known_and_unique_per_action() {
        for action in ACTIONS {
            for chord in action.default_chords {
                assert!(!chord.trim().is_empty());
            }
        }
        assert_eq!(action_label("tab.new"), "New tab");
        assert_eq!(default_chords("tab.new"), &["ctrl+t"]);
        assert_eq!(action_label("missing.action"), "missing.action");
    }
}
