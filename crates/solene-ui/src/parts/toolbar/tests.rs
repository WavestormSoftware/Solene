//! What the bar does when it is pressed, typed in and squeezed.

use std::sync::{Arc, Mutex};

use rune::{Env, Key, KeyEvent, Mods, Runtime, TitlebarAction};
use solene_core::{LoadState, TabId, ViewId};
use solene_engine::{
    Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, HistoryStep, WakeCallback,
};
use solene_services::omnibox::SuggestionKind;
use solene_store::{ROOT_FOLDER, Transition};

use super::*;
use crate::shell::Shell;

type Log = Arc<Mutex<Vec<EngineCommand>>>;

struct Fake(Log);

impl Engine for Fake {
    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            cpu_frames: true,
            dmabuf_frames: false,
            popups: true,
            crash_events: true,
        }
    }
    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        self.0.lock().unwrap().push(command);
        Ok(())
    }
    fn poll_event(&self) -> Option<EngineEvent> {
        None
    }
    fn set_wake_callback(&self, _: Option<WakeCallback>) {}
    fn shutdown(&self) -> Result<(), EngineError> {
        Ok(())
    }
}

const PAGE: &str = "https://en.wikipedia.org/wiki/Web_browser";

struct Bar {
    rt: Runtime<Shell>,
    log: Log,
    now: f64,
}

impl Bar {
    fn at(width: f32, setup: impl FnOnce(&mut State)) -> Self {
        let log = Log::default();
        let mut state = State::for_test(Box::new(Fake(Arc::clone(&log))));
        let id = state.browser.active_tab_id().unwrap();
        state.browser.set_view(id, Some(ViewId::new(7)));
        let tab = state.browser.tab_mut(id).unwrap();
        tab.url = PAGE.to_string();
        tab.title = "Web browser".to_string();
        tab.navigation.load = LoadState::Loaded;
        state.sync_address_text_now();
        setup(&mut state);
        log.lock().unwrap().clear();
        let mut bar = Self {
            rt: Runtime::new(
                Shell::from(state),
                crate::shell::view,
                (width, 700.0),
                Env::new(true, 1.0),
            ),
            log,
            now: 0.0,
        };
        bar.rt.on_key = Some(crate::shell::key);
        bar.frame();
        bar
    }

    fn new(setup: impl FnOnce(&mut State)) -> Self {
        Self::at(1280.0, setup)
    }

    /// A frame, the clock, and a frame for what the clock changed.
    fn frame(&mut self) {
        for _ in 0..3 {
            self.now += 0.5;
            let now = self.now;
            self.rt.frame(now);
            self.rt.update(|s, tx| {
                s.finish_poll(now, tx);
            });
        }
        self.rt.frame(self.now);
    }

    fn click(&mut self, key: &str) {
        self.rt.click(key);
        self.frame();
    }

    fn key(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.frame();
    }

    fn press(&mut self, key: Key) {
        self.key(key, Mods::NONE);
    }

    fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            self.press(Key::Text(ch.to_string()));
        }
    }

    fn get<T>(&mut self, read: impl FnOnce(&State) -> T) -> T {
        let mut out = None;
        self.rt.update(|s, _| out = Some(read(s)));
        out.unwrap()
    }

    fn focus(&mut self) -> Option<String> {
        let mut key = None;
        self.rt
            .update(|_, tx| key = tx.focused().map(str::to_string));
        key
    }

    fn sent(&self) -> Vec<EngineCommand> {
        std::mem::take(&mut *self.log.lock().unwrap())
    }

    fn went_to(&self) -> Vec<String> {
        self.sent()
            .into_iter()
            .filter_map(|command| match command {
                EngineCommand::Navigate { url, .. } => Some(url),
                _ => None,
            })
            .collect()
    }

    fn field(&mut self) -> (String, String) {
        self.get(|s| {
            (
                s.address_edit.text.clone(),
                s.address_edit.selected().to_string(),
            )
        })
    }

    fn shows(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    fn node(&mut self, key: &str) -> (Option<String>, Option<String>) {
        let tree = self.rt.accessibility_tree();
        let node = tree
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some(key))
            .unwrap_or_else(|| panic!("no {key} for screen readers"));
        (
            node.1.label().map(str::to_string),
            node.1.description().map(str::to_string),
        )
    }
}

const CTRL: Mods = Mods {
    ctrl: true,
    ..Mods::NONE
};
const ALT: Mods = Mods {
    alt: true,
    ..Mods::NONE
};
const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};

fn known(s: &mut State) {
    let history = s.store.history();
    for _ in 0..5 {
        history.record_visit("https://github.com/", "GitHub", Transition::Typed);
    }
    history.record_visit(
        "https://en.wikipedia.org/wiki/Sunset",
        "Sunset",
        Transition::Link,
    );
    s.store
        .bookmarks()
        .add(ROOT_FOLDER, None, "Sunset times", "https://times.example/");
}

// ---------------------------------------------------------------- the frame

#[test]
fn empty_spots_move_the_window_and_controls_do_not() {
    let mut bar = Bar::new(|_| {});
    let (_, y) = bar.rt.find("tb-reload").unwrap();
    // Between the groups and the field, on both sides.
    for x in [230.0, 1000.0] {
        bar.rt.pointer_down(x, y);
        bar.rt.pointer_move(x + 12.0, y);
        let action = bar.rt.take_titlebar_action();
        assert!(
            matches!(action, Some(TitlebarAction::Drag)),
            "at {x}: {action:?}"
        );
        bar.rt.pointer_up(x + 12.0, y);
    }
    for key in [
        "tb-sidebar",
        "tb-reload",
        "tb-main-menu",
        "site-controls",
        "address-input",
        "tb-minimize",
    ] {
        let (x, y) = bar.rt.find(key).unwrap();
        bar.rt.pointer_down(x, y);
        bar.rt.pointer_move(x + 30.0, y + 5.0);
        assert!(bar.rt.take_titlebar_action().is_none(), "{key}");
        bar.rt.pointer_up(x + 30.0, y + 60.0);
    }
}

#[test]
fn a_small_window_keeps_the_field_and_moves_buttons_into_the_menu() {
    for width in [480.0, 560.0, 720.0, 1280.0] {
        let mut bar = Bar::at(width, |_| {});
        for key in ["address-input", "tb-main-menu", "tb-close", "tb-back"] {
            let (x, _) = bar
                .rt
                .find(key)
                .unwrap_or_else(|| panic!("{key} at {width}"));
            assert!(x > 0.0 && x < width, "{key} at {width}");
        }
        for key in ["tb-sidebar", "tb-forward", "tb-reload"] {
            if bar.shows(key) {
                continue;
            }
            let item = match key {
                "tb-sidebar" => "menu-sidebar.toggle",
                "tb-forward" => "menu-page.forward",
                _ => "menu-page.reload",
            };
            bar.rt.update(|s, tx| {
                s.menu = None;
                s.toggle_menu(MenuKind::Main, Some(tx));
            });
            bar.frame();
            assert!(bar.shows(item), "{item} at {width}");
            bar.press(Key::Escape);
        }
    }
}

#[test]
fn a_menu_opens_without_its_button() {
    let mut bar = Bar::new(|s| s.config.toolbar.right.clear());
    assert!(!bar.shows("tb-extensions"));
    bar.rt.update(|s, tx| {
        crate::state::run_action(s, "menu.extensions", None, tx);
    });
    bar.frame();
    assert!(bar.shows("menu-extensions"));
    bar.press(Key::Escape);
    assert!(!bar.shows("menu-extensions"));
}

#[test]
fn every_name_a_config_can_hold_is_known() {
    let old = [
        "sidebar",
        "back",
        "forward",
        "reload",
        "extensions",
        "profile",
        "menu",
    ];
    for name in old {
        assert!(BUTTONS.iter().any(|(id, _)| *id == name), "{name}");
    }
    let bar = Bar::new(|s| {
        s.config.toolbar.right = BUTTONS.iter().map(|(id, _)| id.to_string()).collect();
        s.config.toolbar.right.push("nonsense".to_string());
    });
    for key in [
        "tb-home",
        "tb-newtab",
        "tb-bookmarks",
        "tb-history",
        "tb-reader",
        "tb-screenshot",
        "tb-passwords",
    ] {
        assert!(bar.shows(key), "{key}");
    }
    assert!(!bar.shows("tb-nonsense"));
}

// ---------------------------------------------------------------- security

#[test]
fn an_address_never_makes_a_page_secure() {
    let mut bar = Bar::new(|_| {});
    let (name, note) = bar.node("site-controls");
    let said = format!("{name:?} {note:?}").to_lowercase();
    assert!(!said.contains("secure") && !said.contains("safe"), "{said}");
    assert!(!bar.shows("not-secure"));

    bar.rt.update(|s, _| {
        s.browser.active_tab_mut().unwrap().url = "http://example.org/".to_string();
    });
    bar.frame();
    assert!(bar.shows("not-secure"));
    let (_, note) = bar.node("site-controls");
    assert_eq!(note.as_deref(), Some("The connection is not secure"));
}

#[test]
fn a_name_that_imitates_another_gets_a_warning() {
    let mut bar = Bar::new(|s| {
        // The first letter is Cyrillic.
        s.browser.active_tab_mut().unwrap().url = "https://\u{430}pple.com/".to_string();
    });
    let (_, note) = bar.node("site-controls");
    assert_eq!(
        note.as_deref(),
        Some("This address may imitate another site")
    );
}

#[test]
fn script_addresses_become_searches() {
    let mut bar = Bar::new(|_| {});
    bar.click("address-input");
    bar.type_text("javascript:alert(1)");
    bar.press(Key::Enter);
    let went = bar.went_to();
    assert_eq!(went.len(), 1);
    assert!(
        went[0].starts_with("https://duckduckgo.com/?q="),
        "{went:?}"
    );
}

// ------------------------------------------------------------------ typing

#[test]
fn focus_shows_the_whole_address_selected() {
    let mut bar = Bar::new(|_| {});
    bar.click("address-input");
    assert_eq!(bar.field(), (PAGE.to_string(), PAGE.to_string()));
    bar.press(Key::Text("x".to_string()));
    assert_eq!(bar.field().0, "x");
}

#[test]
fn completion_fills_in_the_rest_but_not_after_removing() {
    let mut bar = Bar::new(known);
    bar.click("address-input");
    bar.type_text("gith");
    assert_eq!(bar.field(), ("github.com/".into(), "ub.com/".into()));
    bar.type_text("u");
    assert_eq!(bar.field(), ("github.com/".into(), "b.com/".into()));
    // The first press takes away the completed part, and it stays away.
    bar.press(Key::Backspace);
    assert_eq!(bar.field().0, "githu");
    bar.press(Key::Backspace);
    assert_eq!(bar.field().0, "gith");
    bar.type_text("ub");
    assert_eq!(bar.field().0, "github.com/");
    bar.press(Key::Enter);
    assert_eq!(bar.went_to(), ["https://github.com/"]);
}

#[test]
fn completion_can_be_turned_off() {
    let mut bar = Bar::new(|s| {
        known(s);
        s.config.set("address.inline_completion", false);
    });
    bar.click("address-input");
    bar.type_text("gith");
    assert_eq!(bar.field().0, "gith");
}

#[test]
fn arrows_choose_a_row_and_escape_goes_back_step_by_step() {
    let mut bar = Bar::new(known);
    bar.click("address-input");
    bar.type_text("sunset");
    assert!(bar.shows("suggestions-0"));
    bar.press(Key::Down);
    let (text, _) = bar.field();
    assert!(text.starts_with("https://"), "{text}");
    bar.press(Key::Up);
    assert_eq!(bar.field().0, "sunset");
    bar.press(Key::Up);
    assert_ne!(bar.field().0, "sunset");

    bar.press(Key::Escape);
    assert!(!bar.shows("suggestions-0"));
    assert_eq!(bar.field().0, "sunset");
    bar.press(Key::Escape);
    assert_eq!(bar.field(), (PAGE.to_string(), PAGE.to_string()));
    assert!(bar.went_to().is_empty());
    bar.press(Key::Escape);
    assert!(!bar.get(|s| s.address_focused));
}

#[test]
fn enter_goes_where_its_modifiers_say() {
    let mut bar = Bar::new(|_| {});
    bar.click("address-input");
    bar.type_text("example");
    bar.key(Key::Enter, CTRL);
    assert_eq!(bar.went_to(), ["https://www.example.com/"]);

    let tabs = bar.get(|s| s.browser.tabs.len());
    bar.click("address-input");
    bar.type_text("example.org");
    bar.key(Key::Enter, ALT);
    assert_eq!(bar.get(|s| s.browser.tabs.len()), tabs + 1);
    assert_eq!(
        bar.get(|s| s.browser.active_tab().unwrap().url.clone()),
        "https://example.org"
    );
}

#[test]
fn a_pressed_row_opens_and_the_field_lets_go() {
    let mut bar = Bar::new(known);
    bar.click("address-input");
    bar.type_text("sunset");
    let at = bar.get(|s| {
        let rows = &s.parts.toolbar.rows;
        rows.iter()
            .position(|row| row.kind == SuggestionKind::Bookmark)
            .unwrap()
    });
    bar.click(&format!("suggestions-{at}"));
    assert_eq!(bar.went_to(), ["https://times.example/"]);
    assert!(!bar.shows("suggestions-0"));
    assert!(!bar.get(|s| s.address_focused));
}

#[test]
fn an_open_page_is_switched_to_and_the_empty_tab_goes() {
    let mut bar = Bar::new(|s| s.new_tab());
    let first = bar.get(|s| s.browser.tabs[0].id);
    assert_eq!(bar.get(|s| s.browser.tabs.len()), 2);
    bar.click("address-input");
    bar.type_text("web brow");
    let at = bar.get(|s| {
        let rows = &s.parts.toolbar.rows;
        rows.iter()
            .position(|row| row.kind == SuggestionKind::Tab)
            .unwrap()
    });
    bar.click(&format!("suggestions-{at}"));
    let left: Vec<TabId> = bar.get(|s| s.browser.tabs.iter().map(|tab| tab.id).collect());
    assert_eq!(left, [first]);
}

#[test]
fn shift_delete_forgets_a_page_but_never_a_bookmark() {
    let mut bar = Bar::new(known);
    bar.click("address-input");
    bar.type_text("sunset");
    let kinds = |s: &State| -> Vec<SuggestionKind> {
        s.parts.toolbar.rows.iter().map(|row| row.kind).collect()
    };
    for wanted in [SuggestionKind::Bookmark, SuggestionKind::History] {
        while bar.get(|s| s.parts.toolbar.rows[s.selected_suggestion].kind) != wanted {
            bar.press(Key::Down);
        }
        bar.key(Key::Delete, SHIFT);
    }
    let left = bar.get(kinds);
    assert!(left.contains(&SuggestionKind::Bookmark));
    assert!(!left.contains(&SuggestionKind::History));
    assert!(bar.sent().iter().any(|command| matches!(
        command,
        EngineCommand::HistoryRemove { url, .. } if url.ends_with("/wiki/Sunset")
    )));
    assert!(bar.get(|s| s.store.history().search("sunset", 5).is_empty()));
}

#[test]
fn a_private_window_never_asks_the_search_engine() {
    let ask = |private: bool| {
        let mut bar = Bar::new(|s| {
            s.config.search.suggestions = true;
            s.private_window = private;
        });
        bar.click("address-input");
        bar.type_text("rust");
        bar.sent()
            .iter()
            .filter(|command| matches!(command, EngineCommand::AutocompleteQuery { .. }))
            .count()
    };
    assert_eq!(ask(true), 0);
    assert_eq!(ask(false), 4);
}

#[test]
fn what_looks_like_an_address_is_not_sent_for_suggestions() {
    let mut bar = Bar::new(|s| s.config.search.suggestions = true);
    bar.click("address-input");
    bar.type_text("intranet.example.com/secret");
    assert!(bar.sent().iter().all(|command| !matches!(
        command,
        EngineCommand::AutocompleteQuery { query, .. } if query.contains('/')
    )));
}

#[test]
fn paste_and_go_opens_what_was_copied() {
    let mut bar = Bar::new(|_| {});
    let (x, y) = bar.rt.find("address-input").unwrap();
    bar.rt.secondary_down(x, y);
    bar.rt.secondary_up(x, y);
    bar.frame();
    assert!(bar.shows("address-menu"));
    bar.click("menu-address.paste_go");
    let asked = bar.rt.take_clipboard_read_requests();
    assert_eq!(asked.len(), 1);
    bar.rt
        .complete_clipboard_read(asked[0].id, rune::ClipboardContent::new(" example.net "));
    bar.frame();
    assert_eq!(bar.went_to(), ["https://example.net"]);
}

#[test]
fn a_copied_link_loses_its_trackers() {
    let mut bar = Bar::new(|s| {
        s.browser.active_tab_mut().unwrap().url =
            "https://example.com/a?id=3&utm_source=mail".to_string();
    });
    bar.rt.update(|s, tx| {
        crate::state::run_action(s, "address.copy", None, tx);
    });
    let copied = bar.rt.take_copy_request().unwrap();
    assert_eq!(copied.content().text(), "https://example.com/a?id=3");
}

// ------------------------------------------------------------------- menus

#[test]
fn the_main_menu_works_from_the_keyboard() {
    let mut bar = Bar::new(|_| {});
    bar.rt.update(|_, tx| tx.focus("tb-main-menu", true));
    bar.press(Key::Enter);
    assert!(bar.shows("menu-main"));
    assert_eq!(bar.focus().as_deref(), Some("menu-tab.new"));
    bar.press(Key::Down);
    assert_eq!(bar.focus().as_deref(), Some("menu-window.new"));
    bar.press(Key::Escape);
    assert!(!bar.shows("menu-main"));
    assert_eq!(bar.focus().as_deref(), Some("tb-main-menu"));
}

#[test]
fn zooming_keeps_the_menu_open() {
    let mut bar = Bar::new(|_| {});
    bar.click("tb-main-menu");
    bar.click("menu-zoom-in");
    assert!(bar.shows("menu-main"));
    assert!(
        bar.sent()
            .iter()
            .any(|command| matches!(command, EngineCommand::ZoomIn { .. }))
    );
}

#[test]
fn a_press_beside_a_menu_only_closes_it() {
    let mut bar = Bar::new(|_| {});
    bar.click("tb-main-menu");
    let (x, y) = bar.rt.find("tb-reload").unwrap();
    bar.rt.pointer_down(x, y);
    bar.rt.pointer_up(x, y);
    bar.frame();
    assert!(!bar.shows("menu-main"));
    assert!(
        !bar.sent()
            .iter()
            .any(|command| matches!(command, EngineCommand::Reload { .. }))
    );
}

#[test]
fn items_nobody_handles_stay_away_until_they_are_ready() {
    let mut bar = Bar::new(|_| {});
    bar.click("tb-main-menu");
    for action in NOT_YET {
        assert!(!bar.shows(&format!("menu-{action}")), "{action}");
        // A name with a typo would hide nothing.
        assert_ne!(solene_core::action_label(action), *action, "{action}");
    }
    bar.click("menu-more");
    assert!(bar.shows("menu-diagnostics.open"));
    bar.click("menu-more-back");
    assert!(bar.shows("menu-tab.new"));
}

#[test]
fn back_lists_the_pages_behind_and_goes_to_the_chosen_one() {
    let mut bar = Bar::new(|s| {
        let tab = s.browser.active_tab_mut().unwrap();
        tab.trail = solene_core::Trail::internal("solene://newtab", "New Tab");
        for (at, url) in ["https://a.example/", "https://b.example/", PAGE]
            .iter()
            .enumerate()
        {
            tab.trail.open_web(url, "");
            tab.trail.moved(at as u32, at as u32 + 1);
        }
        tab.navigation.can_go_back = true;
    });
    let (x, y) = bar.rt.find("tb-back").unwrap();
    bar.rt.secondary_down(x, y);
    bar.rt.secondary_up(x, y);
    bar.frame();
    assert!(bar.shows("tb-back-places"));
    let sent = bar.sent();
    let request_id = sent
        .iter()
        .find_map(|command| match command {
            EngineCommand::GetViewHistory { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .expect("asks the engine");
    let step = |url: &str, title: &str| HistoryStep {
        url: url.to_string(),
        title: title.to_string(),
    };
    bar.rt.update(|s, _| {
        s.handle_engine_event(EngineEvent::ViewHistory {
            request_id,
            view_id: ViewId::new(7),
            entries: vec![
                step("https://a.example/", "First"),
                step("https://b.example/", "Second"),
                step(PAGE, "Web browser"),
            ],
            position: 2,
        });
    });
    bar.frame();
    assert_eq!(bar.node("place-0").0.as_deref(), Some("Second"));
    assert_eq!(bar.node("place-1").0.as_deref(), Some("First"));
    bar.click("place-1");
    assert!(!bar.shows("tb-back-places"));
    let went: Vec<_> = bar
        .sent()
        .into_iter()
        .filter(|command| matches!(command, EngineCommand::Traverse { delta: -2, .. }))
        .collect();
    assert_eq!(went.len(), 1);
}

#[test]
fn a_broken_settings_file_says_so_once_and_moves_nothing() {
    let mut bar = Bar::new(|_| {});
    let page = bar.rt.find("page-area").unwrap();
    let broken = |line| Some(solene_core::ConfigError::new(Some(line), "bad width"));
    bar.rt.update(move |s, _| s.config_error = broken(4));
    bar.frame();
    bar.frame();
    let told = |bar: &Bar| {
        let all = bar.rt.state.notices.iter();
        all.map(|one| one.text.clone()).collect::<Vec<_>>()
    };
    let [text] = &told(&bar)[..] else {
        panic!("one notice");
    };
    assert!(
        text.contains("line 4") && text.contains("last good"),
        "{text}"
    );
    let id = bar.rt.state.notices[0].id;
    assert!(bar.shows(&format!("notice-{id}-action")));
    assert_eq!(bar.rt.find("page-area").unwrap(), page);
    // Another mistake takes its place, and a closed one stays away.
    bar.rt.update(move |s, _| s.config_error = broken(9));
    bar.frame();
    bar.frame();
    assert!(told(&bar).len() == 1 && told(&bar)[0].contains("line 9"));
    let id = bar.rt.state.notices[0].id;
    bar.click(&format!("notice-{id}-close"));
    bar.frame();
    assert!(told(&bar).is_empty());
    // Solved while it shows.
    bar.rt.update(move |s, _| s.config_error = broken(4));
    bar.frame();
    bar.frame();
    bar.rt.update(|s, _| s.config_error = None);
    bar.frame();
    bar.frame();
    assert!(told(&bar).is_empty());
}

#[test]
fn a_shortcut_closes_an_open_panel_and_acts() {
    let mut bar = Bar::new(|_| {});
    bar.click("site-controls");
    assert!(bar.rt.state.popover.is_some());
    bar.key(Key::Text("l".into()), CTRL);
    assert!(bar.rt.state.popover.is_none());
    bar.type_text("sun");
    assert_eq!(bar.rt.state.address_edit.text, "sun");
}

#[test]
fn a_shortcut_does_nothing_behind_a_dialog() {
    let mut bar = Bar::new(|_| {});
    bar.rt
        .update(|s, tx| assert!(crate::state::run_action(s, "data.clear", None, tx)));
    bar.frame();
    let focus = bar.focus();
    bar.key(Key::Text("l".into()), CTRL);
    assert_eq!(bar.focus(), focus);
    bar.press(Key::Escape);
    bar.key(Key::Text("l".into()), CTRL);
    assert_ne!(bar.focus(), focus);
}
