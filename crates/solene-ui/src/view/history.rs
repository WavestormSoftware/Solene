//! History and bookmarks pages. Owned by the session/history/bookmarks builder.

use rune::{Align, Color, El, Key, KeyEvent, ScrollSpec, Tx, col, row, text, text_input};
use solene_core::{Bookmark, Density, TabState};
use solene_engine::HistoryEntry;

use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, input_font, primary_button, ui_font, ui_label, ui_text};

fn page_padding(density: Density, spacing: f32) -> f32 {
    (match density {
        Density::Compact => 18.0,
        Density::Normal => 28.0,
        Density::Roomy => 38.0,
    }) * spacing
}

fn page_root(key: &'static str, label: &'static str, s: &State, t: &ThemeTokens) -> El {
    col()
        .key(key)
        .role("region")
        .label(label)
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(page_padding(s.config.appearance.density, t.spacing))
        .gap(14.0)
}

fn page_heading(key: &'static str, title: &'static str, t: &ThemeTokens) -> El {
    ui_text(title, t, 24.0, 650.0, t.text)
        .key(key)
        .role("heading")
        .label(title)
        .grow(1.0)
}

fn status_card(
    key: &'static str,
    title: impl Into<String>,
    detail: Option<String>,
    t: &ThemeTokens,
) -> El {
    let title = title.into();
    let mut card = col()
        .key(key)
        .role("status")
        .label(title.clone())
        .w_full()
        .py(34.0)
        .gap(6.0)
        .items_center()
        .child(
            ui_text(title, t, 15.5, 600.0, t.text_secondary)
                .align(Align::Center)
                .a11y_hidden(),
        );
    if let Some(detail) = detail {
        card = card.child(
            ui_text(detail, t, 12.5, 400.0, t.text_muted)
                .align(Align::Center)
                .a11y_hidden(),
        );
    }
    card
}

fn loading_card(key: &'static str, label: &str, t: &ThemeTokens) -> El {
    col()
        .key(key)
        .role("status")
        .label(label.to_string())
        .w_full()
        .py(28.0)
        .items_center()
        .child(ui_text(label.to_string(), t, 13.0, 450.0, t.text_secondary).a11y_hidden())
}

fn notice_banner(
    key: &'static str,
    text_value: impl Into<String>,
    is_error: bool,
    t: &ThemeTokens,
) -> El {
    let message = text_value.into();
    let color = if is_error { t.danger } else { t.text_secondary };
    let fill = if is_error {
        t.accent_soft
    } else {
        t.control_hover
    };
    col()
        .key(key)
        .role(if is_error { "alert" } else { "status" })
        .label(message.clone())
        .w_full()
        .padding(10.0)
        .radius(t.radius_button)
        .fill(fill)
        .child(
            text(message)
                .font(ui_font(t, 12.5, 500.0))
                .color(color)
                .wrap()
                .a11y_hidden(),
        )
}

fn format_visit_count(visit_count: i64) -> String {
    let count = visit_count.max(0);
    if count == 1 {
        "1 visit".to_string()
    } else {
        format!("{count} visits")
    }
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day)
}

pub(crate) fn format_visit_time(unix: i64) -> String {
    if unix <= 0 {
        return String::new();
    }
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn history_entry_row(s: &State, t: &ThemeTokens, index: usize, entry: &HistoryEntry) -> El {
    let title = if entry.title.trim().is_empty() {
        let host = host_of_url(&entry.url);
        if host.is_empty() {
            entry.url.clone()
        } else {
            host
        }
    } else {
        entry.title.clone()
    };
    let host = host_of_url(&entry.url);
    let detail = if host.is_empty() || host == entry.url {
        entry.url.clone()
    } else {
        format!("{host} — {}", entry.url)
    };
    let when = format_visit_time(entry.last_visited_unix);
    let visits = format_visit_count(entry.visit_count);
    let meta = if when.is_empty() {
        visits
    } else {
        format!("{visits} · Last visited {when}")
    };

    let open_key = format!("history-entry-{index}");
    let open_focused = s.focused_key.as_deref() == Some(open_key.as_str());
    let open_url = entry.url.clone();
    let mut open = col()
        .key(open_key)
        .role("button")
        .label(format!("Open {title} — {}", entry.url))
        .description(meta.clone())
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .px(10.0)
        .py(8.0)
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(t.control_hover)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
            s.navigate_active(&open_url)
        }))
        .child(
            ui_text(title.clone(), t, 13.5, 560.0, t.text)
                .truncate_fade()
                .a11y_hidden(),
        )
        .child(
            text(ui_label(detail, t))
                .font(ui_font(t, 11.5, 400.0))
                .color(t.text_secondary)
                .truncate()
                .a11y_hidden(),
        )
        .child(
            text(ui_label(meta, t))
                .font(ui_font(t, 11.0, 400.0))
                .color(t.text_muted)
                .truncate()
                .a11y_hidden(),
        );
    open = focus_border(open, t, open_focused, None);

    let remove_key = format!("history-remove-{index}");
    let remove_focused = s.focused_key.as_deref() == Some(remove_key.as_str());
    let remove_url = entry.url.clone();
    let remove = row()
        .key(remove_key)
        .role("button")
        .label(format!("Remove {title} from history"))
        .description(format!("Remove {}", entry.url))
        .h(28.0)
        .px(10.0)
        .center_y()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(t.control_hover)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
            let _ = s.remove_history_entry(&remove_url);
        }))
        .child(ui_text("Remove", t, 11.5, 500.0, t.text_secondary).a11y_hidden());
    let remove = focus_border(remove, t, remove_focused, None);

    row()
        .key(format!("history-item-{index}"))
        .role("listitem")
        .w_full()
        .gap(4.0)
        .center_y()
        .child(open)
        .child(remove)
}

pub(crate) fn history_page(s: &State, t: &ThemeTokens, _tab: &TabState) -> El {
    let mut page = page_root("history-page", "History", s, t).child(
        row()
            .key("history-header")
            .w_full()
            .center_y()
            .child(page_heading("history-heading", "History", t)),
    );

    let search_focused = s.focused_key.as_deref() == Some("history-search");
    let search = text_input(
        &s.session.history_query_edit,
        input_font(t, 13.0, 400.0).lh(24.0),
    )
    .key("history-search")
    .role("textbox")
    .label("Search history")
    .single_line()
    .w_full()
    .h(36.0)
    .px(10.0)
    .radius(t.radius_button)
    .fill(t.address_bg)
    .color(t.address_text)
    .placeholder(ui_label("Search history", t), t.address_placeholder)
    .on_edit(crate::shell::edit(|s: &mut State| {
        &mut s.session.history_query_edit
    }))
    .on_input_change(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
        let _ = s.history_query_changed();
    }))
    .on_input_key(crate::shell::on_key(
        |s: &mut State, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
            Key::Escape => {
                if s.session.history_query_edit.text.is_empty() {
                    false
                } else {
                    s.session.history_query_edit.text.clear();
                    let _ = s.history_query_changed();
                    true
                }
            }
            _ => false,
        },
    ))
    .on_submit(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
        let _ = s.submit_history_query();
    }));
    page = page.child(focus_border(
        search,
        t,
        search_focused,
        Some(t.address_border),
    ));

    if s.session.history_loading() {
        page = page.child(loading_card("history-loading", "Loading history…", t));
    } else if s.session.history_entries.is_empty() {
        let (label, detail) = if s.session.history_query.trim().is_empty() {
            ("No history yet", "Pages you visit appear here.".to_string())
        } else {
            (
                "No history matches your search",
                "Try a different search.".to_string(),
            )
        };
        page = page.child(status_card("history-empty", label, Some(detail), t));
    } else {
        let mut list = col()
            .key("history-list")
            .role("list")
            .label("History entries")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(4.0)
            .scroll(ScrollSpec::default());
        for (index, entry) in s.session.history_entries.iter().enumerate() {
            list = list.child(history_entry_row(s, t, index, entry));
        }
        page = page.child(list);
    }
    page
}

fn bookmark_entry_row(s: &State, t: &ThemeTokens, index: usize, bookmark: &Bookmark) -> El {
    let title = if bookmark.title.trim().is_empty() {
        let host = host_of_url(&bookmark.url);
        if host.is_empty() {
            bookmark.url.clone()
        } else {
            host
        }
    } else {
        bookmark.title.clone()
    };
    let host = host_of_url(&bookmark.url);
    let detail = if host.is_empty() || host == bookmark.url {
        bookmark.url.clone()
    } else {
        format!("{host} — {}", bookmark.url)
    };

    let open_key = format!("bookmarks-entry-{index}");
    let open_focused = s.focused_key.as_deref() == Some(open_key.as_str());
    let open_url = bookmark.url.clone();
    let mut open = col()
        .key(open_key)
        .role("button")
        .label(format!("Open {title} — {}", bookmark.url))
        .description(detail.clone())
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .px(10.0)
        .py(8.0)
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(t.control_hover)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
            s.navigate_active(&open_url)
        }))
        .child(
            ui_text(title.clone(), t, 13.5, 560.0, t.text)
                .truncate_fade()
                .a11y_hidden(),
        )
        .child(
            text(ui_label(detail, t))
                .font(ui_font(t, 11.5, 400.0))
                .color(t.text_secondary)
                .truncate()
                .a11y_hidden(),
        );
    open = focus_border(open, t, open_focused, None);

    let remove_key = format!("bookmarks-remove-{index}");
    let remove_focused = s.focused_key.as_deref() == Some(remove_key.as_str());
    let remove_url = bookmark.url.clone();
    let remove = row()
        .key(remove_key)
        .role("button")
        .label(format!("Remove {title} from bookmarks"))
        .description(format!("Remove {}", bookmark.url))
        .h(28.0)
        .px(10.0)
        .center_y()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(t.control_hover)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
            let _ = s.remove_bookmark(&remove_url);
        }))
        .child(ui_text("Remove", t, 11.5, 500.0, t.text_secondary).a11y_hidden());
    let remove = focus_border(remove, t, remove_focused, None);

    row()
        .key(format!("bookmarks-item-{index}"))
        .role("listitem")
        .w_full()
        .gap(4.0)
        .center_y()
        .child(open)
        .child(remove)
}

fn bookmarks_import_panel(s: &State, t: &ThemeTokens) -> El {
    let path_focused = s.focused_key.as_deref() == Some("bookmarks-import-path");
    let input = text_input(
        &s.session.bookmarks_import_edit,
        input_font(t, 13.0, 400.0).lh(24.0),
    )
    .key("bookmarks-import-path")
    .role("textbox")
    .label("Bookmarks HTML file path")
    .single_line()
    .select_all_on_focus(true)
    .w_full()
    .h(34.0)
    .px(10.0)
    .radius(t.radius_button)
    .fill(t.page_card_bg)
    .color(t.address_text)
    .placeholder(ui_label("~/bookmarks.html", t), t.address_placeholder)
    .on_edit(crate::shell::edit(|s: &mut State| {
        &mut s.session.bookmarks_import_edit
    }))
    .on_input_key(crate::shell::on_key(
        |s: &mut State, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.cancel_bookmarks_import();
                true
            }
            _ => false,
        },
    ))
    .on_submit(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
        let _ = s.import_bookmarks_from_path();
    }));
    let input = focus_border(input, t, path_focused, Some(t.address_border));

    let cancel_focused = s.focused_key.as_deref() == Some("bookmarks-import-cancel");
    let confirm_focused = s.focused_key.as_deref() == Some("bookmarks-import-confirm");
    let actions = row()
        .key("bookmarks-import-actions")
        .w_full()
        .gap(8.0)
        .justify_end()
        .center_y()
        .child(primary_button(
            "bookmarks-import-cancel",
            "Cancel",
            None,
            t,
            cancel_focused,
            |s: &mut State, _tx: &mut Tx| s.cancel_bookmarks_import(),
        ))
        .child(primary_button(
            "bookmarks-import-confirm",
            "Import",
            None,
            t,
            confirm_focused,
            |s: &mut State, _tx: &mut Tx| {
                let _ = s.import_bookmarks_from_path();
            },
        ));

    col()
        .key("bookmarks-import-panel")
        .role("group")
        .label("Import bookmarks from HTML file")
        .w_full()
        .gap(10.0)
        .padding(14.0)
        .radius(t.radius_card)
        .fill(t.sidebar_bg)
        .border(1.0, t.divider)
        .child(
            ui_text("Import bookmarks from HTML file", t, 14.0, 600.0, t.text)
                .role("heading")
                .label("Import bookmarks from HTML file"),
        )
        .child(
            ui_text(
                "Enter the path to a Netscape bookmarks HTML export.",
                t,
                12.0,
                400.0,
                t.text_secondary,
            )
            .wrap(),
        )
        .child(input)
        .child(actions)
}

pub(crate) fn bookmarks_page(s: &State, t: &ThemeTokens, _tab: &TabState) -> El {
    let import_focused = s.focused_key.as_deref() == Some("bookmarks-import-button");
    let mut page = page_root("bookmarks-page", "Bookmarks", s, t).child(
        row()
            .key("bookmarks-header")
            .w_full()
            .gap(12.0)
            .center_y()
            .child(page_heading("bookmarks-heading", "Bookmarks", t))
            .child(primary_button(
                "bookmarks-import-button",
                "Import bookmarks from HTML file…",
                None,
                t,
                import_focused,
                |s: &mut State, _tx: &mut Tx| s.open_bookmarks_import_panel(),
            )),
    );

    if let Some(error) = &s.session.import_error {
        page = page.child(notice_banner(
            "bookmarks-import-error",
            error.clone(),
            true,
            t,
        ));
    }
    if let Some(status) = &s.session.import_status {
        page = page.child(notice_banner(
            "bookmarks-import-status",
            status.clone(),
            false,
            t,
        ));
    }
    if s.session.bookmarks_import_open {
        page = page.child(bookmarks_import_panel(s, t));
    }

    let bookmarks = s.bookmarks.bookmarks();
    if bookmarks.is_empty() {
        page = page.child(status_card(
            "bookmarks-empty",
            "No bookmarks yet",
            Some("Use the star in the toolbar to save pages here.".to_string()),
            t,
        ));
    } else {
        let mut list = col()
            .key("bookmarks-list")
            .role("list")
            .label("Bookmarks")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(4.0)
            .scroll(ScrollSpec::default());
        for (index, bookmark) in bookmarks.iter().enumerate() {
            list = list.child(bookmark_entry_row(s, t, index, bookmark));
        }
        page = page.child(list);
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;
    use crate::state::State;
    use rune::{Env, Runtime};
    use solene_core::ConfigStore;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct FakeEngine {
        commands: CommandLog,
        events: EventQueue,
    }

    impl FakeEngine {
        fn new() -> (Self, CommandLog, EventQueue) {
            let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
            let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
            (
                Self {
                    commands: Arc::clone(&commands),
                    events: Arc::clone(&events),
                },
                commands,
                events,
            )
        }
    }

    impl Engine for FakeEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            self.events.lock().unwrap().pop_front()
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn queue(events: &EventQueue, event: EngineEvent) {
        events.lock().unwrap().push_back(event);
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "solene-history-view-test-{}-{name}-{}",
                std::process::id(),
                crate::state::next_test_id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn state_in(dir: &Path) -> (State, CommandLog, EventQueue) {
        let (engine, commands, events) = FakeEngine::new();
        let state = State::new_with_data_dir(
            Box::new(engine),
            ConfigStore::new(dir.join("config.toml")),
            Some(dir.to_path_buf()),
        );
        (state, commands, events)
    }

    fn runtime(state: State) -> Runtime<Shell> {
        let mut rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt
    }

    #[test]
    fn history_page_renders_loading_entries_and_updates_from_history_result() {
        let dir = TempDir::new("history-page");
        let (mut state, commands, events) = state_in(dir.path());
        state.open_history_page();
        let request_id = match take_commands(&commands).as_slice() {
            [EngineCommand::HistoryList { request_id, .. }] => *request_id,
            other => panic!("expected HistoryList, got {other:?}"),
        };
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("history-page").is_some());
        assert!(rt.find("history-heading").is_some());
        assert!(rt.find("history-search").is_some());
        assert!(rt.find("history-loading").is_some());
        assert!(rt.find("history-list").is_none());

        let entries = vec![
            HistoryEntry {
                url: "https://example.com/".to_string(),
                title: "Example Domain".to_string(),
                visit_count: 3,
                last_visited_unix: 1_700_000_000,
            },
            HistoryEntry {
                url: "https://rust-lang.org/".to_string(),
                title: "Rust".to_string(),
                visit_count: 1,
                last_visited_unix: 1_700_100_000,
            },
        ];
        queue(
            &events,
            EngineEvent::HistoryListResult {
                request_id,
                entries,
            },
        );
        rt.frame(0.0);
        assert!(rt.find("history-loading").is_none());
        assert!(rt.find("history-list").is_some());
        assert!(rt.find("history-entry-0").is_some());
        assert!(rt.find("history-remove-0").is_some());
        assert!(rt.find("history-entry-1").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("history-heading") && node.label() == Some("History")
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("history-entry-0")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Example Domain"))
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("history-search") && node.label() == Some("Search history")
        }));

        // Remove the first entry through the UI button.
        rt.click("history-remove-0");
        rt.frame(0.0);
        assert_eq!(rt.state.session.history_entries.len(), 1);
        assert_eq!(
            rt.state.session.history_entries[0].url,
            "https://rust-lang.org/"
        );
        let sent = take_commands(&commands);
        assert!(
            sent.iter().any(|command| matches!(
                command,
                EngineCommand::HistoryRemove { url, .. } if url == "https://example.com/"
            )),
            "remove should send HistoryRemove: {sent:?}"
        );

        // Clicking an entry navigates the active tab to its URL.
        rt.click("history-entry-0");
        rt.frame(0.0);
        assert_eq!(
            rt.state.browser.active_tab().unwrap().url,
            "https://rust-lang.org/"
        );
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::CreateView { options, .. } if options.url == "https://rust-lang.org/"
        )));
    }

    #[test]
    fn history_search_typing_requests_filtered_list() {
        let dir = TempDir::new("history-search");
        let (mut state, commands, _events) = state_in(dir.path());
        state.open_history_page();
        let _ = take_commands(&commands);
        let mut rt = runtime(state);
        rt.frame(0.0);
        rt.click("history-search");
        rt.frame(0.0);
        rt.key(rune::KeyEvent {
            key: Key::Text("rust".to_string()),
            mods: rune::Mods::default(),
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(
            sent.iter().any(|command| matches!(
                command,
                EngineCommand::HistoryList { query, .. } if query == "rust"
            )),
            "typing should request filtered history: {sent:?}"
        );
    }

    #[test]
    fn history_empty_state_is_shown_when_no_entries_exist() {
        let dir = TempDir::new("history-empty");
        let (mut state, commands, events) = state_in(dir.path());
        state.open_history_page();
        let request_id = match take_commands(&commands).as_slice() {
            [EngineCommand::HistoryList { request_id, .. }] => *request_id,
            other => panic!("expected HistoryList, got {other:?}"),
        };
        queue(
            &events,
            EngineEvent::HistoryListResult {
                request_id,
                entries: Vec::new(),
            },
        );
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("history-empty").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("history-empty") && node.label() == Some("No history yet")
        }));
    }

    #[test]
    fn bookmarks_page_lists_entries_and_imports_html_from_temp_file() {
        let dir = TempDir::new("bookmarks-page");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let html_path = dir.path().join("bookmarks.html");
        std::fs::write(
            &html_path,
            r#"<DL>
                <DT><A HREF="https://example.com/">Example &amp; Co</A>
                <DT><A HREF="https://rust-lang.org/">Rust</A>
            </DL>"#,
        )
        .unwrap();
        let (mut state, commands, _events) = state_in(&data_dir);
        assert!(state.import_bookmarks_from_file(&html_path));
        state.open_bookmarks_page();
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("bookmarks-page").is_some());
        assert!(rt.find("bookmarks-heading").is_some());
        assert!(rt.find("bookmarks-entry-0").is_some());
        assert!(rt.find("bookmarks-entry-1").is_some());
        assert!(rt.find("bookmarks-import-button").is_some());
        assert!(rt.find("bookmarks-empty").is_none());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("bookmarks-heading") && node.label() == Some("Bookmarks")
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("bookmarks-entry-0")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Example & Co"))
        }));

        rt.click("bookmarks-import-button");
        rt.frame(0.0);
        assert!(rt.find("bookmarks-import-panel").is_some());
        assert!(rt.find("bookmarks-import-path").is_some());
        assert!(rt.state.session.bookmarks_import_open);
        assert!(
            rt.state
                .session
                .bookmarks_import_edit
                .text
                .ends_with("bookmarks.html")
        );

        let second_html = dir.path().join("second.html");
        std::fs::write(
            &second_html,
            r#"<DL><DT><A HREF="https://third.example/">Third</A></DL>"#,
        )
        .unwrap();
        let second_text = second_html.to_string_lossy().into_owned();
        rt.update(|s, _tx| {
            s.session.bookmarks_import_edit.text = second_text;
            let len = s.session.bookmarks_import_edit.text.len();
            s.session.bookmarks_import_edit.set_caret(len);
        });
        rt.click("bookmarks-import-confirm");
        rt.frame(0.0);
        assert!(rt.state.bookmarks.contains("https://third.example/"));
        assert!(!rt.state.session.bookmarks_import_open);
        assert!(rt.find("bookmarks-import-panel").is_none());
        assert!(rt.find("bookmarks-import-status").is_some());
        assert!(rt.find("bookmarks-entry-2").is_some());
        let persisted = solene_core::BookmarkStore::new(data_dir.join("bookmarks.toml"));
        assert!(persisted.contains("https://third.example/"));
        assert!(persisted.contains("https://example.com/"));

        // Remove the first bookmark through the UI and verify disk persistence.
        rt.click("bookmarks-remove-0");
        rt.frame(0.0);
        assert!(!rt.state.bookmarks.contains("https://example.com/"));
        let persisted = solene_core::BookmarkStore::new(data_dir.join("bookmarks.toml"));
        assert!(!persisted.contains("https://example.com/"));
        let _ = take_commands(&commands);
    }

    #[test]
    fn history_and_bookmark_pages_render_in_each_theme() {
        for (theme, mode) in [
            ("neutral", solene_core::AppearanceMode::Light),
            ("neutral", solene_core::AppearanceMode::Dark),
            ("wavestorm", solene_core::AppearanceMode::Dark),
        ] {
            let dir = TempDir::new("themes");
            let (mut state, commands, events) = state_in(dir.path());
            state.config.appearance.theme = theme.to_string();
            state.config.appearance.mode = mode;
            state
                .bookmarks
                .add("https://example.com/", "Example Domain")
                .unwrap();
            state.open_history_page();
            let request_id = match take_commands(&commands).as_slice() {
                [EngineCommand::HistoryList { request_id, .. }] => *request_id,
                other => panic!("expected HistoryList, got {other:?}"),
            };
            queue(
                &events,
                EngineEvent::HistoryListResult {
                    request_id,
                    entries: vec![HistoryEntry {
                        url: "https://example.com/".to_string(),
                        title: "Example Domain".to_string(),
                        visit_count: 1,
                        last_visited_unix: 1_700_000_000,
                    }],
                },
            );
            let mut rt = runtime(state);
            rt.frame(0.0);
            assert!(rt.find("history-page").is_some(), "theme {theme}");
            assert!(rt.find("history-heading").is_some(), "theme {theme}");
            assert!(rt.find("history-search").is_some(), "theme {theme}");
            assert!(rt.find("history-entry-0").is_some(), "theme {theme}");
            let tree = rt.accessibility_tree();
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.author_id() == Some("history-heading") && node.label() == Some("History")
            }));

            rt.update(|s, _tx| s.open_bookmarks_page());
            rt.frame(0.0);
            assert!(rt.find("bookmarks-page").is_some(), "theme {theme}");
            assert!(rt.find("bookmarks-heading").is_some(), "theme {theme}");
            assert!(rt.find("bookmarks-entry-0").is_some(), "theme {theme}");
            assert!(
                rt.find("bookmarks-import-button").is_some(),
                "theme {theme}"
            );
        }
    }

    #[test]
    fn import_bookmarks_dialog_opens_page_panel_and_focuses_path() {
        let dir = TempDir::new("bookmarks-dialog");
        let (mut state, commands, _events) = state_in(dir.path());
        state.import_bookmarks_dialog();
        assert_eq!(
            state.browser.active_tab().unwrap().url,
            "solene://bookmarks"
        );
        assert!(state.session.bookmarks_page_open);
        assert!(state.session.bookmarks_import_open);
        assert_eq!(
            state.pending_focus.as_deref(),
            Some("bookmarks-import-path")
        );
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::CreateView { .. }))
        );
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("bookmarks-import-panel").is_some());
        assert!(rt.find("bookmarks-import-path").is_some());
        let focused = rt
            .elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key);
        assert_eq!(focused.as_deref(), Some("bookmarks-import-path"));
    }
}
