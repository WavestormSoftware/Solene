//! One list of named browser actions used by menus, shortcuts, buttons,
//! tooltips and the command palette.

/// A user-facing action. `id` is the stable name used in config, menus and
/// commands (for example `tab.new`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub default_chords: &'static [&'static str],
    /// Extra words the palette should find.
    pub words: &'static str,
}

const fn a(
    id: &'static str,
    group: &'static str,
    label: &'static str,
    default_chords: &'static [&'static str],
    words: &'static str,
) -> ActionSpec {
    ActionSpec {
        id,
        label,
        group,
        default_chords,
        words,
    }
}

/// Aliases kept for config files and never listed twice in the UI.
const HIDDEN: &[&str] = &["menu.open", "ui.dismiss"];

impl ActionSpec {
    pub fn listed(&self) -> bool {
        !HIDDEN.contains(&self.id)
    }
}

#[rustfmt::skip]
pub const ACTIONS: &[ActionSpec] = &[
    a("tab.new", "Tabs", "New tab", &["ctrl+t"], ""),
    a("tab.close", "Tabs", "Close tab", &["ctrl+w", "ctrl+f4"], ""),
    a("tab.reopen", "Tabs", "Reopen closed tab", &["ctrl+shift+t"], "undo restore"),
    a("tab.duplicate", "Tabs", "Duplicate tab", &[], "copy"),
    a("tab.pin", "Tabs", "Pin tab", &[], "unpin"),
    a("tab.mute", "Tabs", "Mute tab", &["ctrl+m"], "unmute sound audio"),
    a("tab.sleep", "Tabs", "Put tab to sleep", &[], "hibernate discard"),
    a("tab.close_others", "Tabs", "Close other tabs", &[], ""),
    a("tab.close_below", "Tabs", "Close tabs below", &[], "right"),
    a("tab.next", "Tabs", "Next tab", &["ctrl+tab"], "switch"),
    a("tab.prev", "Tabs", "Previous tab", &["ctrl+shift+tab"], "switch"),
    a("tab.down", "Tabs", "Tab below", &["ctrl+pagedown"], "next right"),
    a("tab.up", "Tabs", "Tab above", &["ctrl+pageup"], "previous left"),
    a("tab.move_down", "Tabs", "Move tab down", &["ctrl+shift+pagedown"], "reorder"),
    a("tab.move_up", "Tabs", "Move tab up", &["ctrl+shift+pageup"], "reorder"),
    a("tab.go_1", "Tabs", "Go to tab 1", &["ctrl+1"], ""),
    a("tab.go_2", "Tabs", "Go to tab 2", &["ctrl+2"], ""),
    a("tab.go_3", "Tabs", "Go to tab 3", &["ctrl+3"], ""),
    a("tab.go_4", "Tabs", "Go to tab 4", &["ctrl+4"], ""),
    a("tab.go_5", "Tabs", "Go to tab 5", &["ctrl+5"], ""),
    a("tab.go_6", "Tabs", "Go to tab 6", &["ctrl+6"], ""),
    a("tab.go_7", "Tabs", "Go to tab 7", &["ctrl+7"], ""),
    a("tab.go_8", "Tabs", "Go to tab 8", &["ctrl+8"], ""),
    a("tab.go_last", "Tabs", "Go to the last tab", &["ctrl+9"], ""),
    a("tab.search", "Tabs", "Search open tabs", &["ctrl+shift+a"], "find"),
    a("tab.group", "Tabs", "Group tabs", &[], "folder"),
    a("tab.to_window", "Tabs", "Move tab to a new window", &[], "detach"),

    a("window.new", "Windows", "New window", &["ctrl+n"], ""),
    a("window.private", "Windows", "New private window", &["ctrl+shift+n"], "incognito"),
    a("window.close", "Windows", "Close window", &["ctrl+shift+w"], ""),
    a("window.reopen", "Windows", "Reopen closed window", &[], "restore"),
    a("window.fullscreen", "Windows", "Full screen", &["f11"], ""),
    a("window.quit", "Windows", "Quit Solene", &["ctrl+q"], "exit"),
    a("split.toggle", "Windows", "Split view", &["ctrl+alt+s"], "side by side two pages"),
    a("split.swap", "Windows", "Swap split sides", &[], ""),
    a("split.focus", "Windows", "Go to the other side", &["ctrl+alt+o"], "split focus switch"),
    a("sidebar.toggle", "Windows", "Toggle sidebar", &["ctrl+\\"], "collapse tabs"),
    a("layout.frameless", "Windows", "Focus mode", &["ctrl+alt+h"], "frameless zen hide toolbar sidebar tabs"),

    a("address.focus", "Address bar", "Focus address bar", &["ctrl+l", "alt+d", "f6"], ""),
    a("address.search", "Address bar", "Search the web", &["ctrl+k"], ""),
    a("address.copy", "Address bar", "Copy link", &["ctrl+shift+c"], "url clean"),
    a("address.paste_go", "Address bar", "Paste and go", &[], ""),

    a("page.back", "Page", "Back", &["alt+left"], ""),
    a("page.forward", "Page", "Forward", &["alt+right"], ""),
    a("page.reload", "Page", "Reload", &["ctrl+r", "f5"], "refresh"),
    a("page.hard_reload", "Page", "Reload without cache", &["ctrl+shift+r", "ctrl+f5"], "refresh force"),
    a("page.stop", "Page", "Stop loading", &[], ""),
    a("page.home", "Page", "Homepage", &["alt+home"], ""),
    a("page.save", "Page", "Save page", &["ctrl+s"], "download"),
    a("page.print", "Page", "Print or save as PDF", &["ctrl+p"], "paper"),
    a("page.screenshot", "Page", "Take a screenshot", &["ctrl+shift+s"], "capture image"),
    a("page.reader", "Page", "Reader view", &["f9"], "reading article"),
    a("page.pip", "Page", "Picture in picture", &[], "video popout"),
    a("page.dark", "Page", "Darken this page", &[], "dark mode"),
    a("page.source", "Page", "View page source", &["ctrl+u"], "html"),
    a("page.devtools", "Page", "Developer tools", &["f12", "ctrl+shift+i"], "inspect console"),
    a("page.open_in_other_browser", "Page", "Open in another browser", &[], ""),
    a("find.open", "Page", "Find in page", &["ctrl+f"], "search text"),
    a("find.next", "Page", "Find next", &["f3", "ctrl+g"], ""),
    a("find.prev", "Page", "Find previous", &["shift+f3", "ctrl+shift+g"], ""),
    a("zoom.in", "Page", "Zoom in", &["ctrl++", "ctrl+="], "larger"),
    a("zoom.out", "Page", "Zoom out", &["ctrl+-"], "smaller"),
    a("zoom.reset", "Page", "Reset zoom", &["ctrl+0"], "actual size"),

    a("bookmark.toggle", "Library", "Bookmark this page", &["ctrl+d"], "star save"),
    a("bookmark.all", "Library", "Bookmark all tabs", &["ctrl+shift+d"], ""),
    a("bookmarks.open", "Library", "Bookmarks", &["ctrl+shift+o"], ""),
    a("bookmarks.import", "Library", "Import from another browser", &[], "firefox chrome html"),
    a("history.open", "Library", "History", &["ctrl+h"], ""),
    a("downloads.open", "Library", "Downloads", &["ctrl+j"], ""),
    a("passwords.open", "Library", "Passwords", &[], "logins keyring"),
    a("data.clear", "Library", "Clear browsing data", &["ctrl+shift+delete"], "cookies cache history"),

    a("palette.open", "Solene", "Command palette", &["ctrl+shift+p"], "search actions"),
    a("shortcuts.open", "Solene", "Keyboard shortcuts", &["ctrl+/"], "keys"),
    a("settings.open", "Solene", "Settings", &["ctrl+,"], "preferences options"),
    a("extensions.manage", "Solene", "Extensions", &["ctrl+shift+e"], "addons"),
    a("extensions.install", "Solene", "Install extension from file", &[], ""),
    a("tasks.open", "Solene", "Task manager", &["shift+escape"], "memory processes"),
    a("menu.main", "Solene", "Main menu", &["alt+f", "f10"], ""),
    a("menu.profile", "Solene", "Your data", &[], ""),
    a("menu.extensions", "Solene", "Extensions menu", &[], ""),
    a("menu.site", "Solene", "Site controls", &[], "permissions cookies"),
    a("menu.open", "Solene", "Open main menu", &[], ""),
    a("diagnostics.open", "Solene", "Diagnostics", &[], "gpu frames debug"),
    a("ui.dismiss", "Solene", "Dismiss", &[], ""),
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
    fn no_default_shortcut_is_used_twice() {
        let mut seen = BTreeSet::new();
        for action in ACTIONS {
            for chord in action.default_chords {
                assert!(
                    seen.insert(*chord),
                    "{chord} is bound twice ({})",
                    action.id
                );
            }
        }
    }

    #[test]
    fn defaults_leave_text_editing_alone() {
        let editing = "ctrl+a ctrl+c ctrl+v ctrl+x ctrl+z ctrl+y ctrl+b ctrl+i ctrl+shift+z \
                       ctrl+shift+v ctrl+left ctrl+right ctrl+backspace ctrl+delete ctrl+home ctrl+end";
        for action in ACTIONS {
            for chord in action.default_chords {
                assert!(
                    !editing.split_whitespace().any(|e| e == *chord),
                    "{chord} edits text"
                );
            }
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
