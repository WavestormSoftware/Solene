use rune::{Env, Key, KeyEvent, Mods, PointerButton, Runtime};
use solene_core::{RequestId, TabId, ViewId};
use solene_engine::{EngineCommand, EngineEvent};
use solene_services::tabs::Pressure;

use super::*;
use crate::shell::{Ask, Hub, Open};
use crate::state::tests::{CommandLog, EventQueue, FakeEngine, queue, take_commands};

fn many(count: usize) -> State {
    let mut s = crate::state::tests::fake_state().0;
    s.browser.tabs.clear();
    for n in 1..=count {
        s.browser
            .new_tab(format!("https://site{n}.example/"), format!("Site {n}"));
    }
    let first = s.browser.tabs[0].id;
    s.browser.select_tab(first);
    s
}

fn runtime(state: State) -> Runtime<Shell> {
    let env = Env::new(true, 1.0);
    let mut rt = Runtime::new(Shell::from(state), crate::shell::view, (1280.0, 800.0), env);
    settle(&mut rt);
    rt
}

pub(super) fn settle(rt: &mut Runtime<Shell>) {
    for _ in 0..3 {
        rt.frame(0.5);
    }
}

/// The hosts by number, in order.
fn order(s: &State) -> Vec<usize> {
    let number = |url: &str| url.chars().filter(char::is_ascii_digit).collect::<String>();
    let tabs = s.browser.tabs.iter();
    tabs.map(|tab| number(&tab.url).parse().unwrap_or(0))
        .collect()
}

fn keys(s: &State) -> Vec<String> {
    s.browser.tabs.iter().map(|tab| row::key(tab.id)).collect()
}

fn ids(s: &State) -> Vec<TabId> {
    s.browser.tabs.iter().map(|tab| tab.id).collect()
}

fn press_key(rt: &mut Runtime<Shell>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

fn right_click(rt: &mut Runtime<Shell>, key: &str) {
    let (x, y) = rt.find(key).expect(key);
    rt.button_down(x, y, PointerButton::Secondary);
    rt.button_up(x, y, PointerButton::Secondary);
    settle(rt);
}

/// Pick up `key` and hold it `to` away, in steps like a hand does.
fn hold(rt: &mut Runtime<Shell>, key: &str, dx: f32, dy: f32) -> (f32, f32) {
    let (x, y) = rt.find(key).expect(key);
    rt.pointer_down(x, y);
    rt.frame(0.02);
    for step in 1..=5 {
        let part = step as f32 / 5.0;
        rt.pointer_move(x + dx * part, y + dy * part);
        rt.frame(0.02);
    }
    settle(rt);
    (x + dx, y + dy)
}

#[test]
fn dragging_a_tab_reorders_it() {
    let mut rt = runtime(many(5));
    let keys = keys(&rt.state);
    let at = hold(&mut rt, &keys[0], 0.0, 34.0 * 2.0);
    assert!(rt.find("tab-ghost").is_some(), "nothing under the pointer");
    assert_eq!(order(&rt.state), [1, 2, 3, 4, 5], "moved before release");
    rt.pointer_up(at.0, at.1);
    settle(&mut rt);
    assert_eq!(order(&rt.state), [2, 3, 1, 4, 5]);
    assert!(rt.state.parts.tabs.held.is_none());
    assert!(rt.find("tab-ghost").is_none());
}

#[test]
fn escape_puts_a_dragged_tab_back() {
    let mut rt = runtime(many(4));
    let keys = keys(&rt.state);
    let at = hold(&mut rt, &keys[0], 0.0, 70.0);
    press_key(&mut rt, Key::Escape, Mods::NONE);
    rt.pointer_up(at.0, at.1);
    settle(&mut rt);
    assert_eq!(order(&rt.state), [1, 2, 3, 4]);
    assert!(rt.state.parts.tabs.held.is_none());
    assert!(rt.state.asks.is_empty(), "opened a window");
}

#[test]
fn dragging_into_a_group_joins_it() {
    let mut s = many(5);
    let group = s.store.groups().add("Work", "blue");
    for index in [2, 3] {
        s.browser.tabs[index].group = Some(group);
    }
    let mut rt = runtime(s);
    let keys = keys(&rt.state);
    let (_, from) = rt.find(&keys[0]).unwrap();
    let (_, to) = rt.find(&keys[3]).unwrap();
    // The row below leaves room by moving up, so its old place is after it.
    let at = hold(&mut rt, &keys[0], 0.0, to - from - 34.0);
    rt.pointer_up(at.0, at.1);
    settle(&mut rt);
    assert_eq!(order(&rt.state), [2, 3, 1, 4, 5]);
    assert_eq!(rt.state.browser.tabs[2].group, Some(group));
}

#[test]
fn a_group_is_dragged_as_one() {
    let mut s = many(5);
    let group = s.store.groups().add("Work", "blue");
    for index in [0, 1] {
        s.browser.tabs[index].group = Some(group);
    }
    let mut rt = runtime(s);
    let at = hold(&mut rt, &format!("group-{group}"), 0.0, 34.0 * 2.0);
    rt.pointer_up(at.0, at.1);
    settle(&mut rt);
    assert_eq!(order(&rt.state), [3, 4, 1, 2, 5]);
    assert_eq!(rt.state.group_tabs(group).len(), 2);
}

#[test]
fn clicking_selects_and_middle_click_closes() {
    let mut rt = runtime(many(4));
    let ids = ids(&rt.state);
    rt.click(&row::key(ids[2]));
    settle(&mut rt);
    assert_eq!(rt.state.browser.active_tab_id(), Some(ids[2]));
    let (x, y) = rt.find(&row::key(ids[1])).unwrap();
    rt.button_down(x, y, PointerButton::Middle);
    rt.button_up(x, y, PointerButton::Middle);
    settle(&mut rt);
    assert_eq!(order(&rt.state), [1, 3, 4]);
    rt.click(&format!("close-tab-{}", ids[2].get()));
    settle(&mut rt);
    assert_eq!(order(&rt.state), [1, 4]);
    assert_eq!(rt.state.browser.active_tab_id(), Some(ids[0]), "recent tab");
}

#[test]
fn several_tabs_close_together_and_come_back() {
    let mut s = many(6);
    let ids = ids(&s);
    s.pick_toggle(ids[2]);
    s.pick_toggle(ids[4]);
    let mut rt = runtime(s);
    right_click(&mut rt, &row::key(ids[4]));
    rt.click("menu-tab.close");
    settle(&mut rt);
    assert_eq!(order(&rt.state), [2, 4, 6]);
    let undo = rt.accessibility_tree().nodes.iter().find_map(|(_, node)| {
        let key = node.author_id()?;
        (key.starts_with("notice-") && key.ends_with("-action")).then(|| key.to_string())
    });
    rt.click(&undo.expect("no Undo"));
    settle(&mut rt);
    assert_eq!(order(&rt.state), [1, 2, 3, 4, 5, 6]);
    assert_eq!(rt.state.browser.active_tab().unwrap().title, "Site 1");
}

#[test]
fn the_menu_unpins_and_closes_a_pinned_tab() {
    let mut s = many(3);
    s.browser.tabs[0].pinned = true;
    let id = s.browser.tabs[0].id;
    let mut rt = runtime(s);
    right_click(&mut rt, &row::key(id));
    assert!(rt.find("menu-tab.close").is_some());
    rt.click("menu-tab.pin");
    settle(&mut rt);
    assert!(!rt.state.browser.tab(id).unwrap().pinned);
    assert!(rt.state.parts.tabs.menu.is_none());
}

#[test]
fn a_new_group_is_named_in_place() {
    let s = many(3);
    let id = s.browser.tabs[1].id;
    let mut rt = runtime(s);
    right_click(&mut rt, &row::key(id));
    rt.click("menu-tab.group");
    settle(&mut rt);
    let group = rt.state.browser.tab(id).unwrap().group.expect("no group");
    rt.state.parts.tabs.name.text = "Trip".to_string();
    rt.click("group-name");
    press_key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.store.groups().get(group).unwrap().name, "Trip");
    rt.click(&format!("group-{group}"));
    settle(&mut rt);
    assert!(rt.state.store.groups().get(group).unwrap().collapsed);
    assert!(rt.find(&row::key(id)).is_none(), "still shown");
}

#[test]
fn moving_by_key_goes_through_group_borders() {
    let mut s = many(3);
    let group = s.store.groups().add("", "blue");
    s.browser.tabs[1].group = Some(group);
    let mut rt = runtime(s);
    let mut go = |action: &str| {
        rt.update(|shell, tx| assert!(super::action(shell, action, tx)));
        (
            order(&rt.state),
            rt.state.browser.active_tab().unwrap().group,
        )
    };
    assert_eq!(go("tab.move_down"), (vec![1, 2, 3], Some(group)));
    assert_eq!(go("tab.move_down"), (vec![2, 1, 3], Some(group)));
    assert_eq!(go("tab.move_down"), (vec![2, 1, 3], None));
    assert_eq!(go("tab.move_down"), (vec![2, 3, 1], None));
    assert_eq!(go("tab.move_down"), (vec![2, 3, 1], None));
    assert_eq!(go("tab.move_up"), (vec![2, 1, 3], None));
}

#[test]
fn new_tabs_from_one_page_keep_their_order() {
    let mut s = many(3);
    let first = s.browser.tabs[0].id;
    for n in [11, 12] {
        let id = s
            .browser
            .new_tab(format!("https://site{n}.example/"), String::new());
        s.place_new_tab(id, Some(first));
    }
    assert_eq!(order(&s), [1, 11, 12, 2, 3]);
}

#[test]
fn only_unused_quiet_tabs_go_to_sleep() {
    let (mut s, commands, _) = crate::state::tests::fake_state();
    for n in 1..=4 {
        s.browser.new_tab(format!("https://site{n}.example/"), "");
    }
    let first = s.browser.tabs[0].id;
    s.browser.select_tab(first);
    s.config.set("tabs.sleep", true);
    for (index, tab) in s.browser.tabs.iter_mut().enumerate() {
        tab.view = Some(ViewId::new(index as u64 + 1));
        tab.last_active = 1;
    }
    // One plays, one is pinned, one was used just now.
    s.page_mut(ViewId::new(2)).indicators.playing_audio = true;
    s.browser.tabs[2].pinned = true;
    s.browser.tabs[3].last_active = 100_000;
    take_commands(&commands);
    s.rest_tabs(100_100, Pressure::None);
    let asleep: Vec<ViewId> = take_commands(&commands)
        .iter()
        .filter_map(|command| match command {
            EngineCommand::SnapshotView { view_id, .. } => Some(*view_id),
            _ => None,
        })
        .collect();
    assert_eq!(asleep, [ViewId::new(5)]);
}

#[test]
fn a_resize_drag_changes_the_page_size_once() {
    let mut rt = runtime(many(2));
    let before = rt.state.effective_sidebar_width();
    let at = hold(&mut rt, "sidebar-grip", 60.0, 0.0);
    assert_eq!(rt.state.effective_sidebar_width(), before);
    assert_eq!(rt.state.drawn_sidebar_width(), before + 60.0);
    rt.pointer_up(at.0, at.1);
    settle(&mut rt);
    assert_eq!(rt.state.effective_sidebar_width(), before + 60.0);
}

/// The whole app with a shared engine, like the real thing.
pub(super) fn app() -> (Runtime<Shell>, CommandLog, EventQueue) {
    let (engine, commands, events) = FakeEngine::new();
    let hub = Hub::new(Box::new(engine));
    let mut state = State::for_test(hub.port(0));
    state.hub = Some(hub);
    let app = crate::app::build_app(state, rune::ColorScheme::Light);
    let mut rt = app.headless_runtime((1280.0, 800.0), Env::new(true, 1.0));
    settle(&mut rt);
    (rt, commands, events)
}

pub(super) fn live_tab(s: &mut State, n: u64) -> TabId {
    let id = s
        .browser
        .new_tab(format!("https://site{n}.example/"), format!("Site {n}"));
    let view = ViewId::new(n);
    s.browser.set_view(id, Some(view));
    s.hub.as_ref().unwrap().move_view(view, 0);
    id
}

pub(super) fn title_event(n: u64, title: &str) -> EngineEvent {
    EngineEvent::TitleChanged {
        view_id: ViewId::new(n),
        title: title.to_string(),
    }
}

#[test]
fn one_window_answers_an_extension_and_each_has_its_own_number() {
    let (mut rt, commands, events) = app();
    rt.state.window_mut(Some("main")).start_extensions();
    let id = live_tab(&mut rt.state, 71);
    live_tab(&mut rt.state, 72);
    rt.state.ask(Ask::Window(Open::Tabs(vec![id])));
    settle(&mut rt);
    let key = rt.shared_window_keys()[0].to_string();
    rt.with_window(&key, settle);
    let second = rt.state.window_mut(Some(&key));
    second.start_extensions();
    second.force_extension_window_report();
    let ask = |request_id: u64, json: serde_json::Value| EngineEvent::ExtensionWindowRequest {
        request_id,
        json: json.to_string(),
    };
    let first_key = 1;
    let second_key = 1 + (1 << crate::shell::EXTENSION_WINDOW_SHIFT);
    let mut keys: Vec<u64> = take_commands(&commands)
        .iter()
        .filter_map(|command| match command {
            EngineCommand::ExtensionWindowReport { json, .. } => {
                let report: serde_json::Value = serde_json::from_str(json).unwrap();
                report["window_key"].as_u64()
            }
            _ => None,
        })
        .collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys, [first_key, second_key]);

    // Only the window with the tab pins it, and one window opens a new one.
    queue(
        &events,
        ask(
            5,
            serde_json::json!({"id": 5, "kind": "pin", "tab": 71, "pinned": true}),
        ),
    );
    queue(
        &events,
        ask(
            6,
            serde_json::json!({"id": 6, "kind": "create", "window": 0, "urls": []}),
        ),
    );
    settle(&mut rt);
    rt.with_window(&key, settle);
    let keys = rt.shared_window_keys();
    assert_eq!(keys.len(), 2, "one new window, whoever heard the request");
    let new = keys.iter().find(|new| new.to_string() != key).unwrap();
    let new = new.to_string();
    rt.with_window(&new, settle);
    let answers = |wanted: u64, all: &[EngineCommand]| {
        all.iter()
            .filter(|command| matches!(command, EngineCommand::ExtensionWindowRequestDone { window_request_id, error, .. }
                if *window_request_id == wanted && error.is_empty()))
            .count()
    };
    let all = take_commands(&commands);
    assert_eq!(answers(5, &all), 1);
    assert_eq!(answers(6, &all), 1);
    let failed = all.iter().any(|command| {
        matches!(command, EngineCommand::ExtensionWindowRequestDone { error, .. } if !error.is_empty())
    });
    assert!(!failed);
}

#[test]
fn a_tab_with_a_page_moves_to_a_new_window_and_stays_alive() {
    let (mut rt, commands, events) = app();
    let id = live_tab(&mut rt.state, 71);
    rt.state.ask(Ask::Window(Open::Tabs(vec![id])));
    settle(&mut rt);
    let windows: Vec<String> = rt
        .shared_window_keys()
        .iter()
        .map(|k| k.to_string())
        .collect();
    assert_eq!(windows.len(), 1, "no second window");
    let key = windows[0].clone();
    assert!(rt.state.window(Some("main")).browser.tab(id).is_none());
    queue(&events, title_event(71, "Heard there"));
    settle(&mut rt);
    rt.with_window(&key, settle);
    let there = rt.state.window(Some(&key));
    let titles: Vec<&str> = there
        .browser
        .tabs
        .iter()
        .map(|t| t.title.as_str())
        .collect();
    assert_eq!(titles, ["Heard there"]);
    let closed = take_commands(&commands)
        .iter()
        .any(|command| matches!(command, EngineCommand::CloseView { .. }));
    assert!(!closed, "the page was closed on the way");
}

#[test]
fn a_tab_moves_to_a_window_that_is_open() {
    let (mut rt, _, _) = app();
    let first = live_tab(&mut rt.state, 72);
    let second = live_tab(&mut rt.state, 73);
    rt.state.ask(Ask::Window(Open::Tabs(vec![first])));
    settle(&mut rt);
    let key = rt.shared_window_keys()[0].to_string();
    rt.with_window(&key, settle);
    let main = rt.state.window_mut(Some("main"));
    main.other_windows.clear();
    settle(&mut rt);
    let main = rt.state.window_mut(Some("main"));
    assert_eq!(main.other_windows.len(), 1);
    assert_eq!(main.other_windows[0].0, key);
    let window = main.other_windows[0].0.clone();
    main.ask(Ask::MoveTabs {
        tabs: vec![second],
        window,
    });
    settle(&mut rt);
    let urls: Vec<String> = rt
        .state
        .window(Some(&key))
        .browser
        .tabs
        .iter()
        .map(|tab| tab.url.clone())
        .collect();
    assert_eq!(urls, ["https://site72.example/", "https://site73.example/"]);
}

#[test]
fn the_session_holds_every_window() {
    let (mut rt, _, _) = app();
    let id = live_tab(&mut rt.state, 72);
    live_tab(&mut rt.state, 73);
    rt.state.ask(Ask::Window(Open::Tabs(vec![id])));
    settle(&mut rt);
    let key = rt.shared_window_keys()[0].to_string();
    rt.with_window(&key, settle);
    for (_, state) in rt.state.states() {
        state.save_session_on_exit();
    }
    let saved = rt.state.hub.as_ref().unwrap().session(99, None);
    let urls: Vec<Vec<String>> = saved
        .iter()
        .map(|w| w.tabs.iter().map(|tab| tab.url.clone()).collect())
        .collect();
    assert_eq!(saved.len(), 2, "{urls:?}");
    assert!(urls[0].contains(&"https://site73.example/".to_string()));
    assert_eq!(urls[1], ["https://site72.example/"]);
}

#[test]
fn closing_one_window_leaves_the_other_working() {
    let (mut rt, commands, events) = app();
    let id = live_tab(&mut rt.state, 74);
    live_tab(&mut rt.state, 75);
    rt.state.ask(Ask::Window(Open::Tabs(vec![id])));
    settle(&mut rt);
    let key = rt.shared_window_keys()[0].to_string();
    rt.with_window(&key, settle);
    take_commands(&commands);
    rt.request_close_window(&key);
    settle(&mut rt);
    assert_eq!(rt.state.len(), 1);
    let closed: Vec<ViewId> = take_commands(&commands)
        .into_iter()
        .filter_map(|command| match command {
            EngineCommand::CloseView { view_id, .. } => Some(view_id),
            _ => None,
        })
        .collect();
    assert_eq!(closed, [ViewId::new(74)]);
    queue(&events, title_event(75, "Still here"));
    settle(&mut rt);
    let titles: Vec<&str> = rt
        .state
        .browser
        .tabs
        .iter()
        .map(|t| t.title.as_str())
        .collect();
    assert!(titles.contains(&"Still here"), "{titles:?}");
}

fn mods(ctrl: bool, shift: bool) -> Mods {
    Mods {
        ctrl,
        cmd: ctrl,
        shift,
        ..Mods::NONE
    }
}

/// Tabs 1 to 4, of which 3 and then 1 were used last.
fn used() -> (Runtime<Shell>, CommandLog, EventQueue) {
    let (mut rt, commands, events) = app();
    let ids: Vec<TabId> = (81..=84).map(|n| live_tab(&mut rt.state, n)).collect();
    for index in [1, 2, 0] {
        rt.state.select_tab(ids[index]);
    }
    // The view only looks at what changed in a handler.
    rt.update(|_, _| ());
    settle(&mut rt);
    (rt, commands, events)
}

#[test]
fn ctrl_tab_goes_by_use_and_waits_for_ctrl() {
    let (mut rt, _, _) = used();
    let active = |rt: &Runtime<Shell>| rt.state.browser.active_tab().unwrap().title.clone();
    assert_eq!(active(&rt), "Site 81");
    rt.physical_input(rune::PhysicalInput::Modifiers(mods(true, false)));
    press_key(&mut rt, Key::Tab, mods(true, false));
    assert_eq!(active(&rt), "Site 81", "switched while Ctrl is held");
    assert!(rt.find("switcher").is_some(), "no list");
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    settle(&mut rt);
    assert_eq!(active(&rt), "Site 83");
    assert!(rt.find("switcher").is_none());

    // Back and forth, then two further.
    rt.physical_input(rune::PhysicalInput::Modifiers(mods(true, false)));
    press_key(&mut rt, Key::Tab, mods(true, false));
    press_key(&mut rt, Key::Tab, mods(true, false));
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    settle(&mut rt);
    assert_eq!(active(&rt), "Site 82");

    rt.physical_input(rune::PhysicalInput::Modifiers(mods(true, false)));
    press_key(&mut rt, Key::Tab, mods(true, false));
    press_key(&mut rt, Key::Escape, mods(true, false));
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    settle(&mut rt);
    assert_eq!(active(&rt), "Site 82", "Escape must not switch");
}

#[test]
fn pointing_at_a_tab_shows_what_it_is() {
    let mut s = many(3);
    s.browser.tabs[1].muted = true;
    let id = s.browser.tabs[1].id;
    let mut rt = runtime(s);
    let (x, y) = rt.find(&row::key(id)).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.1);
    assert!(rt.find("tab-preview").is_none(), "too early");
    settle(&mut rt);
    assert!(rt.find("tab-preview").is_some());
    rt.pointer_move(700.0, 500.0);
    settle(&mut rt);
    assert!(rt.find("tab-preview").is_none());
}

#[test]
fn a_split_opens_from_the_menu_and_both_halves_stay_awake() {
    let (mut rt, commands, _) = used();
    let ids = ids(&rt.state);
    let (left, right) = (rt.state.browser.active_tab_id().unwrap(), ids[4]);
    right_click(&mut rt, &row::key(right));
    rt.click("menu-tab-split");
    settle(&mut rt);
    assert_eq!(rt.state.visible_tabs(), [left, right]);
    let at = |id| rt.state.browser.index_of(id).unwrap();
    assert_eq!(at(right), at(left) + 1, "not next to each other");
    rt.state.config.set("tabs.sleep", true);
    for tab in &mut rt.state.browser.tabs {
        tab.last_active = 1;
    }
    take_commands(&commands);
    rt.state.rest_tabs(100_000, Pressure::None);
    let asleep: Vec<u64> = take_commands(&commands)
        .iter()
        .filter_map(|command| match command {
            EngineCommand::SnapshotView { view_id, .. } => Some(view_id.get()),
            _ => None,
        })
        .collect();
    assert_eq!(asleep, [82, 83]);
}

#[test]
fn a_tab_dropped_outside_gets_its_own_window() {
    let (mut rt, _, _) = used();
    let ids = ids(&rt.state);
    let at = hold(&mut rt, &row::key(ids[3]), 1500.0, 100.0);
    rt.pointer_up(at.0, at.1);
    settle(&mut rt);
    let windows = rt.shared_window_keys();
    assert_eq!(windows.len(), 1, "no new window");
    let there = rt.state.window(Some(windows[0]));
    assert_eq!(there.browser.tabs.len(), 1);
    assert_eq!(there.browser.tabs[0].title, "Site 83");
    assert_eq!(rt.state.window(Some("main")).browser.tabs.len(), 4);
}

/// A page with its video in a window of its own, and the key of that window.
fn extension_popup(more: serde_json::Value) -> (Runtime<Shell>, CommandLog, EventQueue, String) {
    let (mut rt, commands, events) = app();
    live_tab(&mut rt.state, 71);
    rt.state.start_extensions();
    settle(&mut rt);
    take_commands(&commands);
    let mut json = serde_json::json!({
        "id": 9, "kind": "create", "window": 0, "extension": "Keys", "popup": true,
        "urls": ["https://keys.example/passkey"], "focused": true,
    });
    json.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    let event = EngineEvent::ExtensionWindowRequest {
        request_id: 9,
        json: json.to_string(),
    };
    queue(&events, event);
    settle(&mut rt);
    let keys = rt.shared_window_keys();
    assert_eq!(keys.len(), 1, "no window for the popup");
    let key = keys[0].to_string();
    rt.with_window(&key, settle);
    (rt, commands, events, key)
}

/// The engine made the page that a window asked for.
fn page_arrives(rt: &mut Runtime<Shell>, key: &str, all: &[EngineCommand], events: &EventQueue) {
    let request_id = all
        .iter()
        .find_map(|command| match command {
            EngineCommand::CreateView {
                request_id,
                options,
                ..
            } if options.url == "https://keys.example/passkey" => Some(*request_id),
            _ => None,
        })
        .expect("the page was not asked for");
    queue(
        events,
        EngineEvent::Reply {
            request_id,
            reply: Ok(solene_engine::EngineReply::ViewCreated {
                view_id: ViewId::new(90),
            }),
        },
    );
    settle(rt);
    rt.with_window(key, settle);
}

fn window_answers(all: &[EngineCommand]) -> Vec<(u64, String, u64)> {
    let answer = |command: &EngineCommand| match command {
        EngineCommand::ExtensionWindowRequestDone {
            window_request_id,
            error,
            window_key,
            ..
        } => Some((*window_request_id, error.clone(), *window_key)),
        _ => None,
    };
    all.iter().filter_map(answer).collect()
}

#[test]
fn an_extension_popup_is_a_small_window_with_only_the_page() {
    let size = serde_json::json!({"left": 40, "top": 60, "width": 380, "height": 630});
    let (mut rt, commands, events, key) = extension_popup(size);
    let all = take_commands(&commands);
    assert!(
        window_answers(&all).is_empty(),
        "answered before the page was there"
    );
    page_arrives(&mut rt, &key, &all, &events);
    let number = 1 + (1 << crate::shell::EXTENSION_WINDOW_SHIFT);
    let all = take_commands(&commands);
    assert_eq!(window_answers(&all), [(9, String::new(), number)]);
    let report = all
        .iter()
        .filter_map(|command| match command {
            EngineCommand::ExtensionWindowReport { json, .. } => {
                serde_json::from_str::<serde_json::Value>(json).ok()
            }
            _ => None,
        })
        .rfind(|report| report["window_key"] == number)
        .expect("the window was not reported");
    assert_eq!(report["is_popup"], true);
    assert_eq!(report["view_ids"], serde_json::json!([90]));
    assert_eq!(
        report["bounds"],
        serde_json::json!({"x": 40, "y": 60, "width": 380, "height": 630})
    );
    rt.with_window(&key, |rt| {
        assert!(rt.find("popup-bar").is_some());
        assert!(rt.find("page-surface").is_some());
        assert!(rt.find("address").is_none(), "an address field");
        assert!(rt.find("new-tab").is_none(), "a tab strip");
    });
    settle(&mut rt);
    assert!(rt.state.window(Some("main")).other_windows.is_empty());
    assert_eq!(rt.state.window(Some("main")).browser.tabs.len(), 2);
}

#[test]
fn an_extension_popup_closes_when_asked_and_says_so_then() {
    let (mut rt, commands, events, key) = extension_popup(serde_json::json!({}));
    let all = take_commands(&commands);
    page_arrives(&mut rt, &key, &all, &events);
    take_commands(&commands);
    let number: u64 = 1 + (1 << crate::shell::EXTENSION_WINDOW_SHIFT);
    queue(
        &events,
        EngineEvent::ExtensionWindowRequest {
            request_id: 10,
            json: serde_json::json!({"id": 10, "kind": "close", "window": number}).to_string(),
        },
    );
    settle(&mut rt);
    rt.with_window(&key, settle);
    settle(&mut rt);
    assert!(rt.shared_window_keys().is_empty(), "the window stayed");
    assert_eq!(
        window_answers(&take_commands(&commands)),
        [(10, String::new(), 0)]
    );
}

#[test]
fn an_extension_popup_goes_with_its_page() {
    let (mut rt, commands, events, key) = extension_popup(serde_json::json!({}));
    let all = take_commands(&commands);
    page_arrives(&mut rt, &key, &all, &events);
    queue(
        &events,
        EngineEvent::ViewClosed {
            view_id: ViewId::new(90),
        },
    );
    settle(&mut rt);
    rt.with_window(&key, settle);
    settle(&mut rt);
    assert!(rt.shared_window_keys().is_empty(), "the window stayed");
}

#[test]
fn a_page_that_a_popup_opens_goes_to_a_window_with_tabs() {
    let (mut rt, commands, events, key) = extension_popup(serde_json::json!({}));
    let all = take_commands(&commands);
    page_arrives(&mut rt, &key, &all, &events);
    let tab = {
        let popup = rt.state.window_mut(Some(&key));
        let tab = popup.browser.new_tab("https://help.example/", "Help");
        popup.browser.set_view(tab, Some(ViewId::new(91)));
        tab
    };
    rt.with_window(&key, settle);
    settle(&mut rt);
    assert_eq!(rt.state.window(Some(&key)).browser.tabs.len(), 1);
    assert!(
        rt.state
            .window(Some("main"))
            .browser
            .tabs
            .iter()
            .any(|tab| tab.view == Some(ViewId::new(91))),
        "{tab:?} is nowhere"
    );
}

fn video_window() -> (Runtime<Shell>, CommandLog, EventQueue, TabId, String) {
    let (mut rt, commands, events) = app();
    let id = live_tab(&mut rt.state, 71);
    queue(
        &events,
        EngineEvent::VideoWindowOpened {
            view_id: ViewId::new(71),
            video: ViewId::new(72),
            width: 480,
            height: 270,
        },
    );
    settle(&mut rt);
    let keys = rt.shared_window_keys();
    assert_eq!(keys.len(), 1, "no window for the video");
    let key = keys[0].to_string();
    rt.with_window(&key, settle);
    (rt, commands, events, id, key)
}

fn closed_video(commands: &CommandLog) -> Option<bool> {
    take_commands(commands)
        .iter()
        .find_map(|command| match command {
            EngineCommand::CloseVideoWindow {
                view_id,
                keep_playing,
                ..
            } if view_id.get() == 72 => Some(*keep_playing),
            _ => None,
        })
}

#[test]
fn a_video_window_shows_no_tabs_and_is_nobodys_target() {
    let (mut rt, _commands, _events, id, key) = video_window();
    rt.with_window(&key, |rt| {
        assert!(rt.find("video-page").is_some() && rt.find("tab-list").is_none());
    });
    settle(&mut rt);
    let main = rt.state.window(Some("main"));
    assert!(main.browser.tab(id).is_some(), "the page left its tab");
    assert!(main.other_windows.is_empty(), "tabs could move to a video");
    // A link from another app lands in a window with tabs.
    rt.state.focus(Some(&key));
    assert!(!rt.state.is_video_window());
    assert!(rt.state.window(Some(&key)).is_video_window());
}

#[test]
fn the_buttons_and_keys_of_a_video_stop_it_or_send_it_back() {
    let (mut rt, commands, _events, id, key) = video_window();
    take_commands(&commands);
    let escape = KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    };
    let video = rt.state.window_mut(Some(&key));
    assert!(crate::state::on_app_key(video, &escape, &mut Tx::default()));
    assert_eq!(closed_video(&commands), Some(false));
    rt.with_window(&key, |rt| rt.click("video-back"));
    assert_eq!(closed_video(&commands), Some(true));
    rt.with_window(&key, settle);
    let front = rt.state.window(Some("main")).browser.active_tab_id();
    assert_eq!(front, Some(id), "its tab isn't in front");

    rt.with_window(&key, |rt| rt.click("video-close"));
    assert_eq!(closed_video(&commands), Some(false));
}

#[test]
fn a_video_window_goes_with_its_video_and_is_never_restored() {
    let (mut rt, _commands, events, _id, key) = video_window();
    let saved = rt.state.window(Some(&key)).session_window();
    assert!(saved.tabs.iter().all(|tab| tab.url == "about:blank"));
    queue(
        &events,
        EngineEvent::ViewClosed {
            view_id: ViewId::new(72),
        },
    );
    settle(&mut rt);
    rt.with_window(&key, settle);
    settle(&mut rt);
    assert!(rt.shared_window_keys().is_empty(), "an empty window stayed");
    assert_eq!(rt.state.len(), 1);
    assert!(
        rt.state
            .window(Some("main"))
            .store
            .closed()
            .list()
            .is_empty()
    );
}

#[test]
fn a_page_on_the_gpu_gets_its_picture_from_the_engine() {
    let (mut rt, commands, events) = app();
    let id = live_tab(&mut rt.state, 71);
    rt.state.browser.select_tab(id);
    settle(&mut rt);
    let asked = |commands: &CommandLog| -> Vec<RequestId> {
        let taken = take_commands(commands);
        let ids = taken.iter().filter_map(|command| match command {
            EngineCommand::Thumbnail { request_id, .. } => Some(*request_id),
            _ => None,
        });
        ids.collect()
    };
    assert!(asked(&commands).is_empty());
    rt.state.picture_changed(ViewId::new(71));
    for _ in 0..4 {
        settle(&mut rt);
    }
    let requests = asked(&commands);
    assert_eq!(requests.len(), 1, "once, when the page is quiet");
    let (width, height) = (4, 2);
    queue(
        &events,
        EngineEvent::ThumbnailReady {
            request_id: requests[0],
            view_id: ViewId::new(71),
            width,
            height,
            rgba: vec![255; 32],
        },
    );
    settle(&mut rt);
    assert!(rt.state.parts.tabs.pictures.contains_key(&id));
}

#[test]
fn extensions_wait_until_every_restored_window_told_of_itself() {
    use solene_store::{SessionTab, SessionWindow, Store};
    let dir = std::env::temp_dir().join(format!("solene-two-windows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let window = |n: u64| SessionWindow {
        id: n,
        tabs: vec![SessionTab {
            id: n,
            url: format!("https://site{n}.example/"),
            ..SessionTab::default()
        }],
        ..SessionWindow::default()
    };
    let store = Store::open(&dir);
    store.session().save(vec![window(1), window(2)]);
    store.flush();
    drop(store);

    let (engine, commands, _events) = FakeEngine::new();
    let hub = Hub::new(Box::new(engine));
    let mut state = State::with_store(
        hub.port(0),
        solene_core::ConfigStore::new(dir.join("config.toml")),
        Store::open(&dir),
        true,
    );
    state.hub = Some(hub);
    let app = crate::app::build_app(state, rune::ColorScheme::Light);
    let mut rt = app.headless_runtime((1280.0, 800.0), Env::new(true, 1.0));
    // The start waits for the filter lists, on another thread.
    for _ in 0..500 {
        settle(&mut rt);
        if !rt.shared_window_keys().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let key = rt.shared_window_keys()[0].to_string();
    rt.with_window(&key, settle);
    settle(&mut rt);

    let reports: Vec<(u64, bool)> = take_commands(&commands)
        .iter()
        .filter_map(|command| match command {
            EngineCommand::ExtensionWindowReport { json, .. } => {
                let report: serde_json::Value = serde_json::from_str(json).unwrap();
                let key = report["window_key"].as_u64().unwrap();
                Some((key, report["is_starting"].as_bool().unwrap()))
            }
            _ => None,
        })
        .collect();
    let second = 1 + (1 << crate::shell::EXTENSION_WINDOW_SHIFT);
    let over = reports.iter().position(|(_, starting)| !starting);
    let over = over.expect("extensions would wait forever");
    assert!(over > 0, "{reports:?}");
    let told = |key| reports[..=over].iter().any(|(window, _)| *window == key);
    assert!(told(1) && told(second), "{reports:?}");
    let _ = std::fs::remove_dir_all(dir);
}
