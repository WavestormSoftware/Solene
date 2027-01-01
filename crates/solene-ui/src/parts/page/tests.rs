mod loading;
mod pointer;

use crate::state::TOOLBAR_HEIGHT;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use solene_core::{LoadState, TabId, ViewId};
use solene_engine::{
    Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, MouseEventType,
    ViewportSize, WakeCallback,
};

use crate::shell::Shell;
use crate::state::State;

type Log = Arc<Mutex<Vec<EngineCommand>>>;

struct Fake {
    log: Log,
    events: Mutex<VecDeque<EngineEvent>>,
}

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
        self.log.lock().unwrap().push(command);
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

/// A window with a loaded tab per view, the first one active, and a clock.
struct Window {
    rt: Runtime<Shell>,
    log: Log,
    now: f64,
    tabs: Vec<TabId>,
}

impl Window {
    fn new(views: u64) -> Self {
        Self::with(views, |_| {})
    }

    fn with(views: u64, change: impl FnOnce(&mut State)) -> Self {
        let log = Log::default();
        let mut state = State::for_test(Box::new(Fake {
            log: Arc::clone(&log),
            events: Mutex::default(),
        }));
        let empty = state.browser.active_tab_id().unwrap();
        let mut tabs = Vec::new();
        for view in 1..=views {
            let id = state
                .browser
                .new_tab(format!("https://site-{view}.example/"), "Site");
            let tab = state.browser.tab_mut(id).unwrap();
            tab.navigation.load = LoadState::Loaded;
            state.browser.set_view(id, Some(ViewId::new(view)));
            tabs.push(id);
        }
        if let Some(first) = tabs.first() {
            state.browser.select_tab(*first);
            state.browser.close_tab(empty);
        }
        change(&mut state);
        let mut rt = Runtime::new(
            Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.on_key = Some(crate::shell::key);
        let mut window = Self {
            rt,
            log,
            now: 0.0,
            tabs,
        };
        window.run(0.5);
        window.sent();
        window
    }

    /// Let time pass at 60 frames a second.
    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0).ceil() as usize {
            self.now += 1.0 / 60.0;
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn resize(&mut self, size: (f32, f32)) {
        self.rt.viewport = size;
        self.rt.update(|_, _| {});
    }

    fn sent(&self) -> Vec<EngineCommand> {
        std::mem::take(&mut *self.log.lock().unwrap())
    }

    fn resizes(&self) -> Vec<(u64, u32, u32)> {
        resizes(&self.sent())
    }

    fn key(&mut self, key: Key) {
        self.rt.key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
        self.run(0.05);
    }

    fn act(&mut self, action: &'static str) {
        self.rt.update(move |s, tx| {
            assert!(crate::state::run_action(s, action, None, tx), "{action}");
        });
        self.run(0.6);
    }

    fn rect(&self, key: &str) -> [f32; 4] {
        self.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not on screen"))
            .rect
    }

    fn click(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.run(0.05);
    }

    fn event(&mut self, event: EngineEvent) {
        self.rt.update(move |s, _| {
            s.handle_engine_event(event);
        });
        self.run(0.05);
    }
}

fn resizes(sent: &[EngineCommand]) -> Vec<(u64, u32, u32)> {
    sent.iter()
        .filter_map(|command| match command {
            EngineCommand::Resize {
                view_id, viewport, ..
            } => Some((view_id.get(), viewport.width, viewport.height)),
            _ => None,
        })
        .collect()
}

fn mouse(sent: &[EngineCommand], kind: MouseEventType) -> Vec<u64> {
    sent.iter()
        .filter_map(|command| match command {
            EngineCommand::MouseInput { view_id, event, .. } if event.event_type == kind => {
                Some(view_id.get())
            }
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------- sizes

#[test]
fn toggling_the_sidebar_resizes_the_page_once() {
    let mut window = Window::new(2);
    window.act("sidebar.toggle");
    let closed = window.resizes();
    assert_eq!(closed.len(), 1, "{closed:?}");
    assert_eq!(closed[0].0, 1);
    // The sidebar goes from 200 to 44 points.
    assert_eq!(closed[0].1, 1074 + 156);
    window.act("sidebar.toggle");
    assert_eq!(window.resizes(), [(1, 1074, closed[0].2)]);
}

#[test]
fn an_animated_sidebar_still_resizes_the_page_once_at_the_end_size() {
    let mut window = Window::new(1);
    window.rt.update(|s, tx| {
        s.config.layout.collapsed = true;
        tx.motion(s.motion().gentle());
    });
    window.run(0.1);
    // Long before the spring is done, the engine works on the end size.
    let sent = window.resizes();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].1, 1230);
    window.run(1.0);
    assert!(window.resizes().is_empty());
}

#[test]
fn dragging_the_sidebar_resizes_the_page_once_when_let_go() {
    let mut window = Window::new(1);
    let [x, y, w, _] = window.rect("sidebar-grip");
    let (x, y) = (x + w / 2.0, y + 200.0);
    window.rt.pointer_move(x, y);
    window.rt.pointer_down(x, y);
    for step in 1..=40 {
        window.rt.pointer_move(x + step as f32 * 2.0, y);
        window.run(0.02);
    }
    assert!(
        window.resizes().is_empty(),
        "nothing while the button is down"
    );
    window.rt.pointer_up(x + 80.0, y);
    window.run(0.5);
    let sent = window.resizes();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].1, 1074 - 80);
}

#[test]
fn a_window_that_changes_size_sends_a_bounded_number_of_sizes_and_the_last_one() {
    let mut window = Window::new(1);
    for step in 0..60 {
        window.resize((1280.0 - step as f32 * 5.0, 800.0));
        window.run(1.0 / 60.0);
    }
    window.run(0.5);
    let sent = window.resizes();
    assert!((5..=32).contains(&sent.len()), "{} sizes", sent.len());
    assert_eq!(sent.last().unwrap().1, 1074 - 59 * 5);
}

#[test]
fn only_pictures_of_an_unknown_size_are_scaled() {
    let mut window = Window::new(1);
    let view = ViewId::new(1);
    let state = &mut *window.rt.state;
    let old = state.told_size(view).unwrap();
    state.set_viewport(ViewportSize::new(900, 700, 1.25));
    state.page_picture(view, 1125, 875);
    assert!(state.picture_is_exact(view));
    // The last picture of the old size is on its way: hold it, don't stretch.
    state.page_picture(view, old.width, old.height);
    assert!(state.picture_is_exact(view));
    state.page_picture(view, 640, 400);
    assert!(!state.picture_is_exact(view));
}

// ---------------------------------------------------------------- split

fn split(window: &mut Window) {
    window.act("split.toggle");
    assert!(window.rt.state.split_shown().is_some());
}

#[test]
fn a_split_shows_two_pages_and_sizes_each_once() {
    let mut window = Window::new(2);
    split(&mut window);
    let sent = window.sent();
    let mut sizes = resizes(&sent);
    sizes.sort();
    assert_eq!(sizes.len(), 2, "{sizes:?}");
    assert_eq!((sizes[0].0, sizes[1].0), (1, 2));
    // Half of 1074 minus the gap of 6.
    assert_eq!((sizes[0].1, sizes[1].1), (534, 534));
    assert!(sent.iter().any(|command| matches!(command,
        EngineCommand::SetVisible { view_id, visible: true, .. } if view_id.get() == 2)));
    assert!(
        !sent
            .iter()
            .any(|command| matches!(command, EngineCommand::SetVisible { visible: false, .. }))
    );
    assert_eq!(window.rt.state.active_view(), Some(ViewId::new(1)));
    assert_eq!(window.rt.state.visible_views().len(), 2);

    // Back to one page.
    window.act("split.toggle");
    assert_eq!(window.resizes(), [(1, 1074, sizes[0].2)]);
    assert_eq!(window.rt.state.visible_views(), [ViewId::new(1)]);
}

#[test]
fn a_press_focuses_its_half_and_reaches_that_page() {
    let mut window = Window::new(2);
    split(&mut window);
    window.sent();
    let [x, y, w, h] = window.rect("page-half-1");
    window.click(x + w / 2.0, y + h / 2.0);
    let sent = window.sent();
    assert_eq!(window.rt.state.active_view(), Some(ViewId::new(2)));
    assert_eq!(mouse(&sent, MouseEventType::Down), [2]);
    assert_eq!(mouse(&sent, MouseEventType::Up), [2]);
    assert!(sent.iter().any(|command| matches!(command,
        EngineCommand::SetFocus { view_id, focused: true, .. } if view_id.get() == 2)));
    window.key(Key::Text("a".into()));
    let sent = window.sent();
    assert!(sent.iter().any(|command| matches!(command,
        EngineCommand::KeyInput { view_id, .. } if view_id.get() == 2)));
    assert!(resizes(&sent).is_empty());

    // The wheel goes to the page under the pointer and leaves the focus.
    let [x, y, w, h] = window.rect("page-half-0");
    let wheel = rune::WheelEvent::new(0.0, 40.0).at(x + w / 2.0, y + h / 2.0);
    window.rt.pointer_move(x + w / 2.0, y + h / 2.0);
    window.rt.wheel_event(wheel);
    window.run(0.05);
    let wheel = mouse(&window.sent(), MouseEventType::Wheel);
    assert!(
        !wheel.is_empty() && wheel.iter().all(|view| *view == 1),
        "{wheel:?}"
    );
    assert_eq!(window.rt.state.active_view(), Some(ViewId::new(2)));
}

#[test]
fn the_divider_moves_by_hand_and_by_keyboard_within_limits() {
    let mut window = Window::new(2);
    split(&mut window);
    window.sent();
    let [x, y, w, h] = window.rect("split-divider");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    window.rt.pointer_move(x, y);
    window.rt.pointer_down(x, y);
    for step in 1..=20 {
        window.rt.pointer_move(x - step as f32 * 30.0, y);
        window.run(0.02);
    }
    assert!(window.resizes().is_empty());
    window.rt.pointer_up(x - 600.0, y);
    window.run(0.5);
    let mut sizes = window.resizes();
    sizes.sort();
    assert_eq!(sizes.len(), 2, "{sizes:?}");
    assert_eq!((sizes[0].1, sizes[1].1), (280, 788));

    window.rt.update(|_, tx| tx.focus("split-divider", true));
    window.run(0.05);
    window.key(Key::Right);
    assert!(window.rect("page-half-0")[2] > 285.0);
    window.key(Key::Enter);
    window.run(2.0);
    assert_eq!(window.rect("page-half-0")[2], 534.0);
}

#[test]
fn a_split_belongs_to_its_tabs() {
    let mut window = Window::new(3);
    split(&mut window);
    let tabs = window.tabs.clone();
    window.rt.state.select_tab(tabs[2]);
    window.run(0.5);
    assert!(window.rt.state.split_shown().is_none());
    assert_eq!(window.rt.state.visible_views(), [ViewId::new(3)]);
    window.rt.state.select_tab(tabs[1]);
    window.run(0.5);
    assert_eq!(window.rt.state.visible_views().len(), 2);

    window.act("split.swap");
    assert_eq!(window.rt.state.visible_tabs(), [tabs[1], tabs[0]]);

    // Closing one half leaves the other one in front.
    window.rt.state.close_tab(tabs[1]);
    window.run(0.5);
    assert_eq!(window.rt.state.browser.active_tab_id(), Some(tabs[0]));
    assert!(window.rt.state.split_shown().is_none());
}

#[test]
fn a_small_window_shows_one_page_of_a_split() {
    let mut window = Window::new(2);
    split(&mut window);
    window.resize((680.0, 500.0));
    window.run(0.6);
    assert_eq!(window.rt.state.visible_views(), [ViewId::new(1)]);
    window.resize((1280.0, 800.0));
    window.run(0.6);
    assert_eq!(window.rt.state.visible_views().len(), 2);
}

// ---------------------------------------------------------------- full screen

fn fullscreen(view: u64, fullscreen: bool) -> EngineEvent {
    EngineEvent::FullscreenChanged {
        view_id: ViewId::new(view),
        fullscreen,
    }
}

fn exits(sent: &[EngineCommand]) -> usize {
    sent.iter()
        .filter(|command| matches!(command, EngineCommand::ExitFullscreen { .. }))
        .count()
}

#[test]
fn escape_leaves_a_page_that_fills_the_screen() {
    let mut window = Window::new(1);
    let [x, y, w, h] = window.rect("page-half-0");
    window.click(x + w / 2.0, y + h / 2.0);
    window.sent();
    window.event(fullscreen(1, true));
    assert!(window.rt.find("toolbar").is_none());
    assert_eq!(window.rect("page-half-0"), [0.0, 0.0, 1280.0, 800.0]);
    assert!(window.rt.find("fullscreen-hint").is_some());
    window.run(4.0);
    assert!(window.rt.find("fullscreen-hint").is_none());
    window.sent();
    window.key(Key::Escape);
    let sent = window.sent();
    assert_eq!(exits(&sent), 1);
    assert!(
        !sent
            .iter()
            .any(|command| matches!(command, EngineCommand::KeyInput { .. }))
    );
    assert!(window.rt.find("toolbar").is_some());
}

#[test]
fn full_screen_ends_with_the_tab_and_never_starts_behind() {
    let mut window = Window::new(2);
    let tabs = window.tabs.clone();
    window.event(fullscreen(1, true));
    assert!(window.rt.state.is_page_fullscreen());
    window.sent();
    window.rt.state.select_tab(tabs[1]);
    window.run(0.1);
    assert_eq!(exits(&window.sent()), 1);
    assert!(!window.rt.state.is_page_fullscreen());
    // The tab in the back asks: refused.
    window.event(fullscreen(1, true));
    assert_eq!(exits(&window.sent()), 1);
    assert!(!window.rt.state.is_page_fullscreen());
}

#[test]
fn a_window_that_was_full_stays_full() {
    let mut window = Window::new(1);
    window.rt.state.window_is_full(true);
    window.event(fullscreen(1, true));
    window.event(fullscreen(1, false));
    assert!(window.rt.state.window_full_for_page(false));
    window.rt.state.window_is_full(false);
    window.event(fullscreen(1, true));
    window.event(fullscreen(1, false));
    assert!(!window.rt.state.window_full_for_page(false));
}

// ---------------------------------------------------------------- frameless

#[test]
fn bars_slide_over_a_frameless_page_without_resizing_it() {
    let mut window = Window::with(1, |s| {
        s.config.layout.frameless = true;
        s.frameless_revealed = false;
    });
    assert!(window.rt.find("toolbar").is_none());
    let before = window.rect("page-half-0");
    window.rt.pointer_move(400.0, 400.0);
    window.run(0.1);
    window.rt.pointer_move(400.0, 1.0);
    window.run(0.05);
    assert!(
        window.rt.find("toolbar").is_none(),
        "the pointer has to rest"
    );
    window.run(2.0);
    assert!(window.rt.find("toolbar").is_some() && window.rt.find("sidebar").is_some());

    assert_eq!(
        window.rect("frameless-top"),
        [0.0, 0.0, 1280.0, TOOLBAR_HEIGHT]
    );
    assert_eq!(window.rect("frameless-side")[..2], [0.0, TOOLBAR_HEIGHT]);
    assert_eq!(
        window.rect("sidebar")[1..],
        [TOOLBAR_HEIGHT, 200.0, 800.0 - TOOLBAR_HEIGHT]
    );

    // An open menu keeps them.
    window.rt.state.menu = Some(crate::state::MenuKind::Main);
    window.rt.pointer_move(700.0, 500.0);
    window.run(1.5);
    assert!(window.rt.find("toolbar").is_some());
    window.rt.state.menu = None;
    window.rt.pointer_move(701.0, 500.0);
    window.run(1.5);
    assert!(window.rt.find("toolbar").is_none());
    assert_eq!(window.rect("page-half-0"), before);
    assert!(window.resizes().is_empty());
}

/// A window that isn't maximized has a strip over its edges that resizes it.
#[test]
fn hidden_bars_come_when_the_pointer_rests_on_the_edge_that_resizes() {
    let mut window = Window::with(1, |s| {
        s.config.layout.frameless = true;
        s.frameless_revealed = false;
    });
    // Rune has no public name for the type, but the first call tells it.
    let mut sides = Default::default();
    let core = window.rt.core_mut();
    core.set_server_resize_edges(Some(sides));
    (sides.top, sides.right, sides.bottom, sides.left) = (true, true, true, true);
    core.set_server_resize_edges(Some(sides));
    window.run(0.1);
    for edge in [(600.0, 1.0), (1.0, 400.0), (1.0, 1.0), (600.0, 9.0)] {
        window.rt.pointer_move(600.0, 400.0);
        window.run(1.5);
        assert!(window.rt.find("toolbar").is_none(), "{edge:?}");
        // One jump, as a quick hand makes.
        window.rt.pointer_move(edge.0, edge.1);
        window.run(1.0);
        assert!(window.rt.find("toolbar").is_some(), "{edge:?}");
        window.run(2.0);
        assert!(window.rt.find("toolbar").is_some(), "{edge:?} let go");
    }
    // The other edges have no bars.
    for edge in [(1279.0, 400.0), (600.0, 799.0)] {
        window.rt.pointer_move(600.0, 400.0);
        window.run(1.5);
        window.rt.pointer_move(edge.0, edge.1);
        window.run(1.0);
        assert!(window.rt.find("toolbar").is_none(), "{edge:?}");
    }
    // A pointer that leaves the window takes the bars with it.
    window.rt.pointer_move(600.0, 1.0);
    window.run(1.0);
    assert!(window.rt.find("toolbar").is_some());
    window.rt.pointer_leave();
    window.run(1.5);
    assert!(window.rt.find("toolbar").is_none());
}

/// How far everything that scrolls is from its start.
fn offsets(rt: &Runtime<Shell>) -> Vec<(String, f64)> {
    let view = rt.core().semantic_view();
    rt.tree
        .iter_nodes()
        .filter_map(|node| {
            let key = node.key.as_deref()?.to_string();
            Some((key, view.scroll_state(node.id)?.offset))
        })
        .collect()
}

#[test]
fn the_wheel_scrolls_every_page_of_solene() {
    for name in [
        "settings-appearance",
        "history",
        "bookmarks",
        "downloads",
        "passwords",
        "extensions-manager",
        "tasks",
        "diagnostics",
        "source",
    ] {
        let scenes = crate::state::scenes();
        let (_, scene) = scenes.iter().find(|(one, _)| *one == name).expect(name);
        let mut window = Window::new(1);
        window.rt.update(|shell, _| scene(shell));
        window.resize((1000.0, 260.0));
        window.run(0.5);
        let before = offsets(&window.rt);
        for y in [150.0, 220.0] {
            window.rt.pointer_move(700.0, y);
            window
                .rt
                .wheel_event(rune::WheelEvent::new(0.0, -120.0).at(700.0, y));
            window.run(0.5);
        }
        assert_ne!(before, offsets(&window.rt), "{name}");
    }
}

#[test]
fn the_wheel_scrolls_an_error_and_not_the_page_that_failed() {
    let mut window = Window::with(1, |s| {
        let tab = s.browser.active_tab_id().unwrap();
        s.browser.tab_mut(tab).unwrap().navigation.load = LoadState::Failed {
            message: "no such host".into(),
        };
    });
    window.resize((1000.0, 200.0));
    window.run(0.5);
    let before = offsets(&window.rt);
    window.sent();
    window.rt.pointer_move(700.0, 130.0);
    window
        .rt
        .wheel_event(rune::WheelEvent::new(0.0, -120.0).at(700.0, 130.0));
    window.run(0.5);
    assert_ne!(before, offsets(&window.rt));
    let sent = window.sent();
    let mouse = |one: &EngineCommand| matches!(one, EngineCommand::MouseInput { .. });
    assert!(!sent.iter().any(mouse));
}
