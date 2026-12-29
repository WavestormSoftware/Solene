//! A window with an engine that only listens, for the tests of this part.

use std::sync::{Arc, Mutex};

use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};
use solene_core::{LoadState, ViewId};
use solene_engine::{
    Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
};

use crate::shell::Shell;
use crate::state::State;

type Log = Arc<Mutex<Vec<EngineCommand>>>;

struct Listener(Log);

impl Engine for Listener {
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

pub(super) struct Rt {
    pub(super) rt: Runtime<Shell>,
    log: Log,
}

impl Rt {
    pub(super) fn new() -> Self {
        Self::of(1280.0, 800.0)
    }

    pub(super) fn of(width: f32, height: f32) -> Self {
        let log = Log::default();
        let state = State::for_test(Box::new(Listener(Arc::clone(&log))));
        let rt = Runtime::new(
            Shell::from(state),
            crate::shell::view,
            (width, height),
            Env::new(true, 1.0),
        );
        let mut rt = Self { rt, log };
        rt.settle();
        rt.take();
        rt
    }

    /// A loaded page in the first tab.
    pub(super) fn with_page(view: u64) -> Self {
        let mut rt = Self::new();
        rt.change(|s, _| {
            let id = s.browser.active_tab_id().unwrap();
            let tab = s.browser.tab_mut(id).unwrap();
            tab.trail.set_page("https://example.com/", "Example");
            tab.url = "https://example.com/".into();
            tab.title = "Example".into();
            tab.navigation.load = LoadState::Loaded;
            s.browser.set_view(id, Some(ViewId::new(view)));
            s.sync_view_state();
        });
        rt.take();
        rt
    }

    pub(super) fn settle(&mut self) {
        for _ in 0..40 {
            self.rt.frame(0.05);
        }
    }

    pub(super) fn change(&mut self, f: impl FnOnce(&mut State, &mut Tx)) {
        self.rt.update(|shell, tx| f(shell, tx));
        self.settle();
    }

    pub(super) fn act(&mut self, action: &str) {
        self.change(|s, tx| {
            assert!(super::action(s, action, tx), "{action} is not ours");
        });
    }

    pub(super) fn tell(&mut self, event: EngineEvent) {
        self.change(|s, _| {
            s.handle_engine_event(event);
        });
        // The app polls after every event.
        self.change(super::picker::poll);
    }

    /// Until the work on other threads is done and shown.
    pub(super) fn wait(&mut self) {
        for _ in 0..4000 {
            self.change(|s, tx| {
                super::jobs::poll(s, tx);
            });
            if !super::jobs::busy(&self.rt.state) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("still busy");
    }

    /// Let the engine turn down everything it was asked.
    pub(super) fn refuse(&mut self) {
        for command in self.take() {
            if let Some(request_id) = command.request_id() {
                self.tell(EngineEvent::Reply {
                    request_id,
                    reply: Err(EngineError::Closed),
                });
            }
        }
    }

    pub(super) fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.rt.pointer_move(from.0, from.1);
        self.rt.pointer_down(from.0, from.1);
        self.rt
            .pointer_move((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        self.rt.pointer_move(to.0, to.1);
        self.rt.pointer_up(to.0, to.1);
        self.settle();
    }

    pub(super) fn poll_at(&mut self, t: f64) {
        self.change(|s, tx| {
            super::poll(s, t, tx);
        });
    }

    /// What was sent since the last look, without the bookkeeping of views.
    pub(super) fn take(&mut self) -> Vec<EngineCommand> {
        std::mem::take(&mut *self.log.lock().unwrap())
            .into_iter()
            .filter(|command| {
                !matches!(
                    command,
                    EngineCommand::Resize { .. }
                        | EngineCommand::SetVisible { .. }
                        | EngineCommand::SetFocus { .. }
                        | EngineCommand::MouseInput { .. }
                        | EngineCommand::KeyInput { .. }
                        | EngineCommand::ExtensionWindowReport { .. }
                )
            })
            .collect()
    }

    pub(super) fn shows(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    pub(super) fn click(&mut self, key: &str) {
        let (x, y) = self
            .rt
            .find(key)
            .unwrap_or_else(|| panic!("{key} is missing"));
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    pub(super) fn move_to(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.settle();
    }

    pub(super) fn press(&mut self, key: Key) {
        self.press_with(key, Mods::NONE);
    }

    pub(super) fn press_shift(&mut self, key: Key) {
        let mods = Mods {
            shift: true,
            ..Mods::NONE
        };
        self.press_with(key, mods);
    }

    fn press_with(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    pub(super) fn typed(&mut self, words: &str) {
        for ch in words.chars() {
            self.press(Key::Text(ch.to_string()));
        }
    }

    pub(super) fn focused(&mut self) -> Option<String> {
        let mut key = None;
        self.rt
            .update(|_, tx| key = tx.focused().map(str::to_string));
        key
    }

    pub(super) fn copied(&mut self) -> String {
        self.rt
            .take_copy_request()
            .map(|copy| copy.content().text().to_string())
            .unwrap_or_default()
    }

    /// The accessible name of an element.
    pub(super) fn labels(&self, key: &str) -> String {
        self.rt
            .accessibility_tree()
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some(key))
            .and_then(|(_, node)| node.label().map(|label| label.to_string()))
            .unwrap_or_default()
    }

    /// The tick of a switch, tick box or radio button.
    pub(super) fn ticked(&self, key: &str) -> Option<bool> {
        let tree = self.rt.accessibility_tree();
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some(key))?;
        node.is_selected().or_else(|| {
            node.toggled()
                .map(|toggled| format!("{toggled:?}") == "True")
        })
    }

    pub(super) fn notices(&self) -> Vec<String> {
        self.rt
            .state
            .notices
            .iter()
            .map(|notice| notice.text.clone())
            .collect()
    }
}
